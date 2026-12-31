use crate::{Damage, Event, Frame, MAX_FRAME_BYTES};
use std::{
    collections::VecDeque,
    io,
    sync::{Arc, Condvar, Mutex},
    time::Instant,
};

#[derive(Default)]
struct State {
    pending: VecDeque<(Event, Option<Instant>)>,
    bytes: usize,
    replaced: u64,
    closed: bool,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    available: Condvar,
    stats: Option<super::CaptureStats>,
}

pub struct Outbox(Arc<Shared>);
pub struct Inbox(Arc<Shared>);

/// At most 128 queued events and 64 MiB of pixel allocations, in addition to
/// the snapshot being sent. A capacity error is terminal, never ignore it.
pub fn queue() -> (Outbox, Inbox) {
    make_queue(None)
}

pub fn profiled_queue(stats: super::CaptureStats) -> (Outbox, Inbox) {
    make_queue(Some(stats))
}

fn make_queue(stats: Option<super::CaptureStats>) -> (Outbox, Inbox) {
    let shared = Arc::new(Shared {
        stats,
        ..Default::default()
    });
    (Outbox(shared.clone()), Inbox(shared))
}

fn image(event: &Event) -> Option<&Frame> {
    match event {
        Event::Attached(f) => Some(f),
        Event::Compared(f) => Some(&f.frame),
        _ => None,
    }
}

fn size(event: &Event) -> usize {
    image(event).map_or(0, |f| f.pixels.capacity())
}

// A run of adjacent rows (or a repeated row) can replace its predecessor
// without another full SHM read. Never join rectangles across a missing row.
fn span(prev: &Frame, next: Damage) -> Option<(Damage, usize)> {
    let a = prev.damage?;
    if !prev.packed_damage
        || prev.offset != (0, 0)
        || a.x != next.x
        || a.width != next.width
        || a.width == 0
        || next.height == 0
        || a.height == 0
        || a.x.checked_add(a.width)? > prev.width
    {
        return None;
    }
    let y = next.y.checked_sub(a.y)?;
    if y > a.height {
        return None;
    }
    let height = a.height.max(y.checked_add(next.height)?);
    if a.y.checked_add(height)? > prev.height {
        return None;
    }
    let stride = (a.width as usize).checked_mul(4)?;
    if stride.checked_mul(a.height as usize)? != prev.pixels.len()
        || stride.checked_mul(height as usize)? > MAX_FRAME_BYTES
    {
        return None;
    }
    Some((Damage { height, ..a }, y as usize * stride))
}

fn append_rows(prev: &mut Frame, next: &Frame, room: usize) -> io::Result<bool> {
    if !next.packed_damage
        || next.offset != (0, 0)
        || prev.key != next.key
        || prev.width != next.width
        || prev.height != next.height
        || prev.format != next.format
    {
        return Ok(false);
    }
    let Some(src) = next.damage else {
        return Ok(false);
    };
    let Some((damage, offset)) = span(prev, src) else {
        return Ok(false);
    };
    if next.pixels.len() != src.width as usize * src.height as usize * 4 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // A repeated, already leased rectangle can replace the previous patch
    // without making its backing unique. Keep queue capacity accounting exact.
    #[cfg(feature = "layer-lease")]
    if prev.damage == Some(src)
        && next.pixels.shared()
        && prev.pixels.capacity() == next.pixels.capacity()
        && prev.scale == next.scale
        && prev.transform == next.transform
        && prev.viewport == next.viewport
    {
        prev.pixels = next.pixels.clone();
        return Ok(true);
    }
    let end = offset + next.pixels.len();
    let extra = end.saturating_sub(prev.pixels.len());
    if end > room {
        return Err(io::Error::other("surface mailbox capacity"));
    }
    if prev.pixels.capacity().saturating_mul(2) > room {
        prev.pixels.try_reserve_exact(extra)
    } else {
        prev.pixels.try_reserve(extra)
    }
    .map_err(io::Error::other)?;
    if prev.pixels.capacity() > room {
        return Err(io::Error::other("surface mailbox capacity"));
    }
    let overlap = next.pixels.len() - extra;
    prev.pixels[offset..offset + overlap].copy_from_slice(&next.pixels[..overlap]);
    prev.pixels.extend_from_slice(&next.pixels[overlap..]);
    prev.scale = next.scale;
    prev.transform = next.transform;
    prev.packed_damage = damage.width != prev.width || damage.height != prev.height;
    prev.damage = prev.packed_damage.then_some(damage);
    Ok(true)
}

impl Outbox {
    /// Only the dispatch thread produces. The consumer can remove pending
    /// frames between this check and push, but never add one.
    pub fn can_patch(&self, key: crate::Key) -> bool {
        let state = self.0.state.lock().unwrap();
        !state.closed
            && !state
                .pending
                .back()
                .and_then(|p| image(&p.0))
                .is_some_and(|f| f.key == key)
    }

    pub fn can_merge(&self, key: crate::Key, damage: Damage) -> bool {
        let state = self.0.state.lock().unwrap();
        !state.closed
            && match state.pending.back().and_then(|p| image(&p.0)) {
                Some(f) if f.key == key => span(f, damage).is_some(),
                _ => true,
            }
    }

    pub fn replaced(&self) -> u64 {
        self.0.state.lock().unwrap().replaced
    }

    pub fn push(&self, event: Event) -> io::Result<()> {
        self.enqueue(event).map(|_| ())
    }

    /// True for a new slot, false for an in-place replacement. The producer
    /// must not reserve a second frame credit for an already queued image.
    pub fn enqueue(&self, event: Event) -> io::Result<bool> {
        self.insert(event, true)
    }

    /// Another lane can already hold a reference to this exact frame.
    /// Never overwrite a referenced cursor slot with a different bitmap.
    pub fn enqueue_distinct(&self, event: Event) -> io::Result<bool> {
        self.insert(event, false)
    }

    fn insert(&self, mut event: Event, merge: bool) -> io::Result<bool> {
        let mut state = self.0.state.lock().unwrap();
        if state.closed {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let remaining = MAX_FRAME_BYTES - state.bytes;
        if merge
            && let (Some((Event::Attached(prev), _)), Event::Attached(next)) =
                (state.pending.back_mut(), &event)
        {
            let before = prev.pixels.capacity();
            match append_rows(prev, next, remaining + before) {
                Ok(true) => {
                    // An aliased Vec can shed unused capacity when made unique.
                    let after = prev.pixels.capacity();
                    state.bytes = state.bytes - before + after;
                    state.replaced += 1;
                    return Ok(false);
                }
                Ok(false) => {}
                Err(e) => {
                    state.closed = true;
                    self.0.available.notify_one();
                    return Err(e);
                }
            }
        }
        // Only adjacent images of the same surface can supersede one another.
        // A skipped patch invalidates the delta base. No state transitions
        // (including relative offsets) may be coalesced across that gap.
        let old = match (state.pending.back().and_then(|p| image(&p.0)), &mut event) {
            (Some(prev), Event::Attached(next))
                if merge
                    && !next.packed_damage
                    && prev.key == next.key
                    && prev.offset == (0, 0)
                    && next.offset == (0, 0) =>
            {
                next.damage = None;
                state.replaced += 1;
                let old = state.pending.pop_back().unwrap();
                state.bytes -= size(&old.0);
                Some(old)
            }
            _ => None,
        };
        if state.pending.len() >= 128 || size(&event) > MAX_FRAME_BYTES - state.bytes {
            state.closed = true;
            self.0.available.notify_one();
            return Err(io::Error::other("surface mailbox capacity"));
        }
        state.bytes += size(&event);
        let wake = state.pending.is_empty();
        let t = self
            .0
            .stats
            .as_ref()
            .filter(|_| super::REUSABLE.contains(&size(&event)))
            .map(|_| Instant::now());
        state.pending.push_back((event, t));
        drop(state);
        if wake {
            self.0.available.notify_one();
        }
        Ok(old.is_none())
    }
}

impl Drop for Outbox {
    fn drop(&mut self) {
        self.0.state.lock().unwrap().closed = true;
        self.0.available.notify_one();
    }
}

impl Iterator for Inbox {
    type Item = Event;
    fn next(&mut self) -> Option<Event> {
        let mut state = self.0.state.lock().unwrap();
        while !state.closed && state.pending.is_empty() {
            state = self.0.available.wait(state).unwrap();
        }
        let (event, start) = state.pending.pop_front()?;
        state.bytes -= size(&event);
        drop(state);
        if let Some(t) = start {
            self.0
                .stats
                .as_ref()
                .unwrap()
                .record(super::Stage::Queue, super::elapsed(t));
        }
        Some(event)
    }
}

impl Drop for Inbox {
    fn drop(&mut self) {
        self.0.state.lock().unwrap().closed = true;
    }
}
