use crate::{
    Buffer, Damage, Error, Key, MAX_BUFFERS, MAX_DEPTH, MAX_LAYERS, MAX_SLOTS, Result, Role,
    Source, State,
};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    vec,
    vec::Vec,
};

const MAX_CALLBACKS: usize = 256;
const MAX_FLIGHTS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket {
    pub session: u64,
    pub serial: u64,
    pub display: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Presented { host_ns: u64 },
    Copied,
    Discarded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feedback {
    pub ticket: Ticket,
    pub outcome: Outcome,
    pub callbacks: Vec<(Key, u64)>,
}

#[derive(Debug)]
pub struct Layer {
    pub key: Key,
    pub source: Source,
    pub role: Role,
    pub parent: Option<Key>,
    pub state: Arc<State>,
    pub damage: Damage,
}

#[derive(Debug)]
pub struct Frame {
    pub ticket: Ticket,
    /// Includes clean layers for compositors that need to restore exposed areas.
    pub layers: Vec<Layer>,
}

struct Resource {
    lease: Arc<Buffer>,
    retired: bool,
}
struct Update {
    state: Arc<State>,
    lease: Option<Arc<Buffer>>,
    damage: Damage,
    callbacks: Vec<u64>,
}

impl Update {
    fn merge(&mut self, mut newer: Self) {
        self.damage.merge(&newer.damage);
        self.callbacks.append(&mut newer.callbacks);
        self.lease = newer.lease;
        self.state = newer.state;
    }
}

fn replace(slot: &mut Option<Update>, next: Update) {
    if let Some(old) = slot {
        old.merge(next)
    } else {
        *slot = Some(next)
    }
}

struct Node {
    source: Source,
    role: Role,
    parent: Option<Key>,
    children: Vec<Key>,
    pending: Option<Update>,
    cached: Option<Update>,
    current: Option<Update>,
}

struct Flight {
    ticket: Ticket,
    callbacks: Vec<(Key, u64)>,
    // A destroyed surface may still have readers on a GPU / remote endpoint.
    leases: Vec<Arc<Buffer>>,
}

#[derive(Default)]
struct Registry {
    latest: BTreeMap<u64, u32>,
}

impl Registry {
    fn accept(&mut self, key: Key) -> Result<()> {
        Key::new(key.id, key.generation)?;
        if let Some(last) = self.latest.get(&key.id) {
            if *last >= key.generation {
                return Err(Error::Stale);
            }
        } else if self.latest.len() >= MAX_SLOTS {
            return Err(Error::Capacity);
        }
        self.latest.insert(key.id, key.generation);
        Ok(())
    }
}

/// Only the owner of the scene may mutate it. Platform handles live in adapters.
/// Release a resource to its producer only after collect_releases returns it.
pub struct Scene {
    session: u64,
    serial: u64,
    surfaces: Registry,
    buffers: Registry,
    nodes: BTreeMap<Key, Node>,
    resources: BTreeMap<Key, Resource>,
    stack: Vec<Key>,
    dirty: BTreeSet<u64>,
    flights: BTreeMap<u64, Flight>,
    max_flights: usize,
}

impl Scene {
    pub fn new(session: u64, per_display: usize) -> Result<Self> {
        if session == 0 || !(1..=3).contains(&per_display) {
            return Err(Error::Invalid);
        }
        Ok(Self {
            session,
            serial: 0,
            surfaces: Registry::default(),
            buffers: Registry::default(),
            nodes: BTreeMap::new(),
            resources: BTreeMap::new(),
            stack: Vec::new(),
            dirty: BTreeSet::new(),
            flights: BTreeMap::new(),
            max_flights: per_display,
        })
    }

    pub fn session(&self) -> u64 {
        self.session
    }
    pub fn surface_count(&self) -> usize {
        self.nodes.len()
    }
    pub fn contains(&self, key: Key) -> bool {
        self.nodes.contains_key(&key)
    }
    pub fn resource_count(&self) -> usize {
        self.resources.len()
    }
    pub fn queued_frames(&self) -> usize {
        self.flights.len()
    }

    /// A reconnect must either drain every consumer or retain this whole scene
    /// until its device completes. Never invalidate a GPU lease on socket EOF.
    pub fn reset(&mut self, next: u64) -> Result<Vec<Key>> {
        if next <= self.session {
            return Err(Error::Stale);
        }
        if !self.flights.is_empty() {
            return Err(Error::Busy);
        }
        let released = self.resources.keys().copied().collect();
        *self = Self::new(next, self.max_flights)?;
        Ok(released)
    }

    pub fn register(&mut self, key: Key, desc: Buffer) -> Result<()> {
        desc.byte_len()?;
        if self.resources.len() >= MAX_BUFFERS {
            return Err(Error::Capacity);
        }
        if let Some(&last) = self.buffers.latest.get(&key.id)
            && self
                .resources
                .get(&Key {
                    id: key.id,
                    generation: last,
                })
                .is_some_and(|b| !b.retired)
        {
            return Err(Error::Busy);
        }
        self.buffers.accept(key)?;
        self.resources.insert(
            key,
            Resource {
                lease: Arc::new(desc),
                retired: false,
            },
        );
        Ok(())
    }

    pub fn retire(&mut self, key: Key) -> Result<()> {
        let resource = self.resources.get_mut(&key).ok_or(Error::Stale)?;
        if resource.retired {
            return Err(Error::Stale);
        }
        resource.retired = true;
        Ok(())
    }

    pub fn collect_releases(&mut self) -> Vec<Key> {
        let mut released = vec![];
        self.resources.retain(|&key, r| {
            if r.retired && Arc::strong_count(&r.lease) == 1 {
                released.push(key);
                false
            } else {
                true
            }
        });
        released
    }

    pub fn create(
        &mut self,
        key: Key,
        source: Source,
        role: Role,
        parent: Option<Key>,
    ) -> Result<()> {
        let requires_parent = matches!(role, Role::Popup | Role::Modal | Role::Subsurface { .. });
        if requires_parent != parent.is_some() {
            return Err(Error::Invalid);
        }
        if self.nodes.len() >= MAX_LAYERS {
            return Err(Error::Capacity);
        }
        if self.stack.iter().any(|k| k.id == key.id) {
            return Err(Error::Busy);
        }
        let mut ancestor = parent;
        let mut depth = 1;
        while let Some(p) = ancestor {
            depth += 1;
            if depth > MAX_DEPTH {
                return Err(Error::Capacity);
            }
            ancestor = self.nodes.get(&p).ok_or(Error::Stale)?.parent;
        }
        self.surfaces.accept(key)?;
        if let Some(p) = parent {
            self.nodes.get_mut(&p).unwrap().children.push(key)
        }
        self.nodes.insert(
            key,
            Node {
                source,
                role,
                parent,
                children: vec![],
                pending: None,
                cached: None,
                current: None,
            },
        );
        if role == Role::Background {
            self.stack.insert(0, key)
        } else {
            self.stack.push(key)
        }
        Ok(())
    }

    pub fn current(&self, key: Key) -> Option<&State> {
        Some(&self.nodes.get(&key)?.current.as_ref()?.state)
    }

    pub fn stage(
        &mut self,
        key: Key,
        state: State,
        damage: Damage,
        callback: Option<u64>,
    ) -> Result<()> {
        state.validate()?;
        let node = self.nodes.get_mut(&key).ok_or(Error::Stale)?;
        if let Some(value) = callback {
            let mut count = 0;
            for cb in [&node.current, &node.cached, &node.pending]
                .into_iter()
                .flatten()
                .flat_map(|slot| slot.callbacks.iter())
            {
                count += 1;
                if *cb == value {
                    return Err(Error::Invalid);
                }
            }
            if count >= MAX_CALLBACKS {
                return Err(Error::Capacity);
            }
        }
        let lease = if let Some(k) = state.buffer {
            let r = self
                .resources
                .get(&k)
                .filter(|r| !r.retired)
                .ok_or(Error::Stale)?;
            if r.lease.pixels != state.pixels {
                return Err(Error::Invalid);
            }
            Some(r.lease.clone())
        } else {
            None
        };
        let damage = match damage {
            Damage::Full => Damage::Full,
            Damage::Pixels(rects) => Damage::clipped(&rects, state.pixels),
        };
        replace(
            &mut node.pending,
            Update {
                state: Arc::new(state),
                lease,
                damage,
                callbacks: callback.into_iter().collect(),
            },
        );
        Ok(())
    }

    fn synchronized(&self, key: Key) -> bool {
        let mut node = &self.nodes[&key];
        while let Role::Subsurface { synchronized } = node.role {
            if synchronized {
                return true;
            }
            node = &self.nodes[&node.parent.unwrap()];
        }
        false
    }

    /// Validate the whole group before mutating any latch. A child's pending
    /// state is invisible to its parent until the child itself commits.
    pub fn commit(&mut self, keys: &[Key]) -> Result<()> {
        if keys.is_empty() || keys.len() > MAX_LAYERS {
            return Err(Error::Invalid);
        }
        let mut seen = BTreeSet::new();
        for key in keys {
            if !self.nodes.contains_key(key) {
                return Err(Error::Stale);
            }
            if !seen.insert(key) {
                return Err(Error::Invalid);
            }
        }
        for k in keys {
            let node = self.nodes.get_mut(k).unwrap();
            if let Some(frame) = node.pending.take() {
                replace(&mut node.cached, frame)
            }
        }
        for &k in keys {
            if !self.synchronized(k) {
                self.latch(k, false)
            }
        }
        Ok(())
    }

    fn latch(&mut self, key: Key, inherited: bool) {
        let node = self.nodes.get_mut(&key).unwrap();
        if let Some(mut applied) = node.cached.take() {
            if let Some(previous) = node.current.as_ref() {
                let old = &previous.state;
                let next = &applied.state;
                if old.display != next.display
                    || old.origin != next.origin
                    || old.visibility != next.visibility
                    || old.transform != next.transform
                    || old.logical != next.logical
                    || old.pixels != next.pixels
                    || old.color != next.color
                    || old.scale_120 != next.scale_120
                    || old.fullscreen != next.fullscreen
                    || old.buffer.is_some() != next.buffer.is_some()
                {
                    applied.damage = Damage::Full;
                }
                if old.visible() {
                    self.dirty.insert(old.display);
                }
            } else {
                applied.damage = Damage::Full
            }
            if applied.state.visible() {
                self.dirty.insert(applied.state.display);
            }
            replace(&mut node.current, applied);
        }
        let children = node.children.clone();
        for child in children {
            if let Role::Subsurface { synchronized } = self.nodes[&child].role
                && (synchronized || inherited)
            {
                self.latch(child, true);
            }
        }
    }

    pub fn destroy(&mut self, key: Key) -> Result<Vec<Key>> {
        let parent = self.nodes.get(&key).ok_or(Error::Stale)?.parent;
        if let Some(p) = parent {
            self.nodes
                .get_mut(&p)
                .unwrap()
                .children
                .retain(|&k| k != key);
        }
        let mut removed = vec![key];
        let mut i = 0;
        while i < removed.len() {
            let node = self.nodes.remove(&removed[i]).unwrap();
            if let Some(update) = node.current {
                self.dirty.insert(update.state.display);
            }
            removed.extend(node.children);
            i += 1;
        }
        self.stack.retain(|k| self.nodes.contains_key(k));
        Ok(removed)
    }

    fn visible_on(&self, key: Key, display: u64) -> bool {
        let mut current = Some(key);
        while let Some(k) = current {
            let node = &self.nodes[&k];
            let Some(s) = &node.current else { return false };
            if !s.state.visible() || s.state.display != display {
                return false;
            }
            current = node.parent;
        }
        true
    }

    pub fn hit_test(&self, display: u64, x: i32, y: i32) -> Option<Key> {
        for &k in self.stack.iter().rev() {
            let n = &self.nodes[&k];
            if n.role == Role::Cursor || !self.visible_on(k, display) {
                continue;
            }
            if self.current(k)?.accepts(x, y) {
                return Some(k);
            }
            if n.role == Role::Modal {
                return None;
            }
        }
        None
    }

    pub fn pending_displays(&self) -> impl Iterator<Item = u64> + '_ {
        self.dirty.iter().copied()
    }

    /// One outstanding snapshot per ticket. Backpressure retains only the latest
    /// committed state, never an unbounded FIFO of drawables.
    pub fn begin(&mut self, display: u64) -> Result<Option<Frame>> {
        if !self.dirty.contains(&display) {
            return Ok(None);
        }
        if self.flights.len() >= MAX_FLIGHTS
            || self
                .flights
                .values()
                .filter(|f| f.ticket.display == display)
                .count()
                >= self.max_flights
        {
            return Err(Error::Busy);
        }
        self.serial = self.serial.checked_add(1).ok_or(Error::Capacity)?;
        let ticket = Ticket {
            session: self.session,
            serial: self.serial,
            display,
        };
        self.dirty.remove(&display);
        let mut frame = Frame {
            ticket,
            layers: vec![],
        };
        let mut flight = Flight {
            ticket,
            callbacks: vec![],
            leases: vec![],
        };
        for &key in &self.stack {
            if !self.visible_on(key, display) {
                continue;
            }
            let n = self.nodes.get_mut(&key).unwrap();
            let u = n.current.as_mut().unwrap();
            flight.leases.push(u.lease.as_ref().unwrap().clone());
            flight
                .callbacks
                .extend(u.callbacks.drain(..).map(|cb| (key, cb)));
            frame.layers.push(Layer {
                key,
                source: n.source,
                role: n.role,
                parent: n.parent,
                state: u.state.clone(),
                damage: core::mem::replace(&mut u.damage, Damage::Pixels(Vec::new())),
            });
        }
        self.flights.insert(ticket.serial, flight);
        Ok(Some(frame))
    }

    /// A transport copy completing is not proof of a presentation timestamp.
    pub fn finish(&mut self, ticket: Ticket, outcome: Outcome) -> Result<Feedback> {
        let flight = self.flights.get(&ticket.serial).ok_or(Error::Stale)?;
        if ticket != flight.ticket {
            return Err(Error::Stale);
        }
        if matches!(outcome, Outcome::Presented { host_ns: 0 }) {
            return Err(Error::Invalid);
        }
        let mut flight = self.flights.remove(&ticket.serial).unwrap();
        if outcome == Outcome::Discarded {
            self.dirty.insert(ticket.display);
            for n in self.nodes.values_mut() {
                if let Some(u) = n.current.as_mut()
                    && u.state.display == ticket.display
                {
                    u.damage = Damage::Full;
                }
            }
        }
        flight
            .callbacks
            .retain(|(key, _)| self.nodes.contains_key(key));
        Ok(Feedback {
            ticket,
            outcome,
            callbacks: flight.callbacks,
        })
    }
}
