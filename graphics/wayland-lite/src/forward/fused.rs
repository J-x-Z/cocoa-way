//! Lend one acknowledged image to the dispatch thread. Rebuild it while
//! reading SHM in cache-sized bands. The result remains a complete image,
//! so a stale serial can always be sent in full, without rereading client SHM.
use super::{
    CaptureStats, REUSABLE,
    regions::{Sweep, changed_rows},
    stats::{Stage, elapsed},
};
use crate::{Event, Frame, Key, shm::Buffer};
use cocoa_way_core::Rect;
use std::{
    io,
    sync::{Arc, Mutex},
    time::Instant,
};

const SCRATCH: usize = 256 << 10;

#[cfg(test)]
mod tests;

#[derive(Default, Clone, Debug)]
pub(super) struct Loan(Arc<Mutex<Option<(u64, Frame)>>>);

impl Loan {
    pub(super) fn give(&self, serial: u64, image: Frame) {
        let old = self.0.lock().unwrap().replace((serial, image));
        drop(old);
    }

    fn take(&self, key: Key, buffer: &Buffer) -> Option<(u64, Vec<u8>)> {
        let mut slot = self.0.lock().unwrap();
        let (_, last) = slot.as_ref()?;
        if last.key != key
            || (last.width, last.height, last.format)
                != (buffer.width, buffer.height, buffer.format)
        {
            return None;
        }
        let (serial, last) = slot.take()?;
        Some((serial, crate::pixels::reclaim(last.pixels)?))
    }
}

#[derive(Debug)]
pub struct Compared {
    pub(super) frame: Frame,
    pub(super) plan: Plan,
}

impl Compared {
    pub fn key(&self) -> Key {
        self.frame.key
    }

    pub(crate) fn into_frame(self) -> Frame {
        self.frame
    }
}

#[derive(Debug)]
pub(crate) struct Plan {
    pub(super) base: u64,
    pub(super) origin: Loan,
    pub(super) bands: Vec<Rect>,
}

impl Plan {
    pub(super) fn belongs_to(&self, loan: &Loan) -> bool {
        Arc::ptr_eq(&self.origin.0, &loan.0)
    }

    pub(crate) fn event(self, frame: Frame) -> Event {
        Event::Compared(Box::new(Compared { frame, plan: self }))
    }
}

fn update(sweep: &mut Sweep, pixels: &mut [u8], y: usize, stride: usize, band: &[u8]) {
    let start = y * stride;
    let old = &mut pixels[start..start + band.len()];
    let rows = changed_rows(old, band, stride);
    if !rows.is_empty() {
        let range = rows.start * stride..rows.end * stride;
        let new = &band[range.clone()];
        sweep.add(&old[range.clone()], new, stride, y + rows.start);
        old[range].copy_from_slice(new);
    }
}

pub(crate) struct Reader {
    pub(super) loan: Loan,
    pub(super) idle: Box<dyn Fn(Key) -> bool>,
    pub(super) scratch: Vec<u8>,
}

impl Reader {
    pub(crate) fn read(
        &mut self,
        key: Key,
        buffer: &Buffer,
        stats: Option<&CaptureStats>,
    ) -> io::Result<Option<(Vec<u8>, Plan)>> {
        let stride = buffer.width as usize * 4;
        let size = stride * buffer.height as usize;
        if !REUSABLE.contains(&size) || stride > SCRATCH || !(self.idle)(key) {
            return Ok(None);
        }
        let Some((base, mut pixels)) = self.loan.take(key, buffer) else {
            return Ok(None);
        };
        if self.scratch.is_empty() {
            self.scratch
                .try_reserve_exact(SCRATCH)
                .map_err(io::Error::other)?;
            self.scratch.resize(SCRATCH, 0);
        }
        let mut sweep = Sweep::new(buffer.height as usize);
        let mut compare_ns = 0;
        let start = stats.map(|_| Instant::now());
        buffer.read_bands(&mut self.scratch, |y, part| {
            let t = stats.map(|_| Instant::now());
            update(&mut sweep, &mut pixels, y, stride, part);
            if let Some(t) = t {
                compare_ns += elapsed(t);
            }
        })?;
        let finish = stats.map(|_| Instant::now());
        let plan = Plan {
            base,
            origin: self.loan.clone(),
            bands: sweep.finish(0).0.rects().to_vec(),
        };
        if let (Some(stats), Some(t), Some(end)) = (stats, start, finish) {
            let diff_ns = compare_ns + elapsed(end);
            stats.record(Stage::Read, elapsed(t).saturating_sub(diff_ns));
            stats.record(Stage::Compare, diff_ns);
        }
        Ok(Some((pixels, plan)))
    }
}
