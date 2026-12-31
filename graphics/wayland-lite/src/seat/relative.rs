//! Optional seat extensions. A client request is never host authorization.
use std::collections::HashMap;

use wayland_backend::server::ObjectId;
use wayland_protocols::wp::{
    pointer_constraints::zv1::server::{
        zwp_confined_pointer_v1::ZwpConfinedPointerV1 as Confined,
        zwp_locked_pointer_v1::{Request as LockRequest, ZwpLockedPointerV1 as Locked},
        zwp_pointer_constraints_v1::{
            Error, Lifetime, Request as Constrain, ZwpPointerConstraintsV1 as Manager,
        },
    },
    relative_pointer::zv1::server::{
        zwp_relative_pointer_manager_v1::{
            Request, ZwpRelativePointerManagerV1 as RelativeManager,
        },
        zwp_relative_pointer_v1::ZwpRelativePointerV1 as Relative,
    },
};
use wayland_server::{Client, DataInit, Dispatch, GlobalDispatch, New, WEnum};

use super::{
    ClientId, DisplayHandle, Key, Provider, Resource, Seat, State, WlPointer, invalid, io,
};

impl Provider {
    /// Advertise relative-pointer v1 on an interactive seat once, before dispatch.
    /// Send focused Relative samples independently of absolute motion or locking.
    /// There is only one delta in a sample, so both wire deltas are identical.
    pub fn enable_relative_pointer(&mut self) -> io::Result<()> {
        let (seat, _) = self.input_seat()?;
        if seat.dispatched || seat.relative.is_some() {
            return Err(invalid("enable relative pointer once before dispatch"));
        }
        seat.relative = Some(Pointers::default());
        self.display
            .handle()
            .create_global::<State, RelativeManager, _>(1, ());
        Ok(())
    }

    /// Advertise pointer-constraints v1 independently of relative-pointer v1.
    /// Only approve a focused [Self::pointer_lock_requested] via Lock(true)
    /// after the host has authorized capture. Lock(false) revokes it. While
    /// locked, valid absolute samples consume their serial without moving.
    /// Confinement and explicit regions never activate; cursor hints never warp.
    pub fn enable_pointer_constraints(&mut self) -> io::Result<()> {
        let (seat, _) = self.input_seat()?;
        if seat.dispatched || seat.constraints.is_some() {
            return Err(invalid("enable pointer constraints once before dispatch"));
        }
        seat.constraints = Some(Constraints::default());
        self.display
            .handle()
            .create_global::<State, Manager, _>(1, ());
        Ok(())
    }

    /// Focused, inactive lock eligible for host approval. Persistent locks
    /// need a fresh approval after every unlock, including loss of focus.
    pub fn pointer_lock_requested(&self) -> Option<Key> {
        let seat = self.connected_seat()?;
        let focus = seat.focus.as_ref()?;
        if focus.pointer.as_ref()?.0 != focus.surface {
            return None;
        }
        let key = focus.key;
        let constraints = seat.constraints.as_ref()?;
        (constraints.active.is_none() && constraints.lock(key).is_some()).then_some(key)
    }

    /// Current capture target. Recheck after dispatch: destruction, unmap or
    /// disconnection can revoke capture without an input sample from the host.
    pub fn locked_pointer(&self) -> Option<Key> {
        self.connected_seat()?.locked_pointer()
    }
}

#[derive(Default)]
pub(super) struct Pointers(Vec<(WlPointer, Relative)>);

impl Pointers {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn motion(&self, micros: u64, delta: [i32; 2], unaccelerated: [i32; 2]) {
        // Opposing samples can cancel in InputQueue. Still consume the serial.
        if delta == [0; 2] && unaccelerated == [0; 2] {
            return;
        }
        let logical = |v| f64::from(v) / 256.0;
        let [x, y] = delta.map(logical);
        let [ux, uy] = unaccelerated.map(logical);
        for (_, device) in &self.0 {
            device.relative_motion((micros >> 32) as u32, micros as u32, x, y, ux, uy);
        }
        // SDL3 consumes relative deltas on wl_pointer.frame. Close each
        // subscribed parent once, after all of its children have received them.
        for (i, (pointer, _)) in self.0.iter().enumerate() {
            if !self.0[..i].iter().any(|(parent, _)| parent == pointer) {
                super::frame(pointer);
            }
        }
    }
}

struct Constraint {
    pointer: WlPointer,
    id: ObjectId,
    // Even inactive confinement and unsupported regions reserve the surface.
    lock: Option<(Locked, Lifetime)>,
}

#[derive(Default)]
pub(super) struct Constraints {
    // The single seat has at most one constraint per live surface.
    requests: HashMap<Key, Constraint>,
    pub(super) active: Option<Key>,
}

impl Constraints {
    fn lock(&self, key: Key) -> Option<&(Locked, Lifetime)> {
        self.requests.get(&key)?.lock.as_ref()
    }

    pub(super) fn set_lock(&mut self, key: Key, active: bool) -> io::Result<()> {
        if active && self.active.is_none() {
            let (object, _) = self
                .lock(key)
                .ok_or_else(|| invalid("no eligible pointer lock"))?;
            object.locked();
            self.active = Some(key);
        } else if !active && self.active == Some(key) {
            self.unlock();
        } else {
            return Err(invalid("invalid pointer lock transition"));
        }
        Ok(())
    }

    pub(super) fn unlock(&mut self) {
        if let Some(key) = self.active.take() {
            let (object, lifetime) = self.lock(key).unwrap();
            object.unlocked();
            if *lifetime == Lifetime::Oneshot {
                self.requests.remove(&key);
            }
        }
    }

    pub(super) fn remove_surface(&mut self, key: Key) {
        self.requests.remove(&key);
    }

    fn destroyed(&mut self, key: Key, id: ObjectId) {
        // A defunct oneshot can outlive a replacement on the same surface.
        if self.requests.get(&key).is_some_and(|c| c.id == id) {
            if self.active == Some(key) {
                self.active = None; // Client destroyed the object: no unlocked event.
            }
            self.requests.remove(&key);
        }
    }
}

impl Seat {
    pub(super) fn locked_pointer(&self) -> Option<Key> {
        self.constraints.as_ref()?.active
    }

    pub(super) fn remove_pointer_extensions(&mut self, pointer: &WlPointer) {
        if let Some(relative) = &mut self.relative {
            relative.0.retain(|(p, _)| p != pointer);
        }
        if let Some(c) = &mut self.constraints {
            if c.active
                .is_some_and(|key| c.requests[&key].pointer == *pointer)
            {
                c.unlock();
            }
            c.requests.retain(|_, request| request.pointer != *pointer);
        }
    }
}

impl GlobalDispatch<RelativeManager, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<RelativeManager>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(new, ());
    }
}

impl Dispatch<RelativeManager, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &RelativeManager,
        request: Request,
        _: &(),
        dh: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let Request::GetRelativePointer { id, pointer } = request {
            let device = init.init(id, ());
            let devices = &mut state.seat.as_mut().unwrap().relative.as_mut().unwrap().0;
            if devices.len() >= super::protocol::MAX_PER_DEVICE {
                return state.limit(dh, c"relative pointer limit");
            }
            devices.push((pointer, device));
        }
    }
}

impl Dispatch<Relative, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &Relative,
        _: <Relative as Resource>::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(state: &mut Self, _: ClientId, device: &Relative, _: &()) {
        let seat = state.seat.as_mut().unwrap();
        seat.relative
            .as_mut()
            .unwrap()
            .0
            .retain(|(_, d)| d != device);
    }
}

impl GlobalDispatch<Manager, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<Manager>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(new, ());
    }
}

impl State {
    fn constraints(&mut self) -> &mut Constraints {
        self.seat.as_mut().unwrap().constraints.as_mut().unwrap()
    }
}

impl Dispatch<Manager, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        manager: &Manager,
        request: Constrain,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let (key, constraint) = match request {
            Constrain::LockPointer {
                id,
                surface,
                pointer,
                region,
                lifetime,
            } => {
                let key = state.surfaces[&surface.id()].key;
                let object = init.init(id, key);
                let id = object.id();
                let lock = match (region, lifetime) {
                    (None, WEnum::Value(lifetime)) => Some((object, lifetime)),
                    _ => None,
                };
                (key, Constraint { pointer, id, lock })
            }
            Constrain::ConfinePointer {
                id,
                surface,
                pointer,
                ..
            } => {
                let key = state.surfaces[&surface.id()].key;
                let id = init.init(id, key).id();
                (
                    key,
                    Constraint {
                        pointer,
                        id,
                        lock: None,
                    },
                )
            }
            _ => return,
        };
        if let std::collections::hash_map::Entry::Vacant(slot) =
            state.constraints().requests.entry(key)
        {
            slot.insert(constraint);
        } else {
            manager.post_error(Error::AlreadyConstrained, "surface already constrained");
        }
    }
}

impl Dispatch<Locked, Key> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        object: &Locked,
        request: LockRequest,
        key: &Key,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        // No region geometry or commit tracking in this provider. Withdraw
        // approval rather than treating a region as the entire surface.
        let c = state.constraints();
        if let LockRequest::SetRegion { region: Some(_) } = request
            && c.requests.get(key).is_some_and(|r| r.id == object.id())
        {
            if c.active == Some(*key) {
                c.unlock();
            }
            if let Some(request) = c.requests.get_mut(key) {
                request.lock = None;
            }
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, object: &Locked, key: &Key) {
        state.constraints().destroyed(*key, object.id());
    }
}

impl Dispatch<Confined, Key> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &Confined,
        _: <Confined as Resource>::Request,
        _: &Key,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }

    fn destroyed(state: &mut Self, _: ClientId, object: &Confined, key: &Key) {
        state.constraints().destroyed(*key, object.id());
    }
}
