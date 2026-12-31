//! Ordered SHM fallback for the private surface bridge. The blocking sender is
//! independent from the Wayland dispatch thread. No DMA or file handles cross.
mod fused;
mod queue;
mod regions;
mod stats;
use crate::{Event, Frame, Key, MAX_FRAME_BYTES, PixelFormat, Transform};
use cocoa_way_core::{
    Format, Rect, Size,
    raster::Channel,
    wire::{Commit, MAX_LEN},
};
pub use fused::Compared;
pub(crate) use fused::Reader;
pub use queue::{Inbox, Outbox, profiled_queue, queue};
use regions::{changed_columns, changed_rows};
pub use stats::CaptureStats;
use stats::{Stage, elapsed};
use std::{
    collections::BTreeMap,
    io::{self, Read, Write},
    time::Instant,
};

#[derive(Clone, Copy)]
struct Mapping {
    last: Commit,
    format: Format,
    repeated: bool,
}

pub(crate) const REUSABLE: std::ops::RangeInclusive<usize> = (128 << 10)..=(8 << 20);

// A decorated 1080p game can exceed the diff budget. Recycle that storage
// after ACK without retaining another reference frame or scanning it.
pub(crate) const SPARE_BYTES: std::ops::RangeInclusive<usize> = if cfg!(feature = "game-session") {
    (128 << 10)..=(9 << 20)
} else {
    REUSABLE
};

impl crate::Capture {
    pub(crate) fn snapshot(
        &mut self,
        key: Key,
        buffer: &crate::shm::Buffer,
        crop: Option<crate::Damage>,
        full: bool,
    ) -> io::Result<(Vec<u8>, Option<fused::Plan>)> {
        if full
            && crop.is_none()
            && let Some(reader) = &mut self.fused
            && let Some((pixels, plan)) = reader.read(key, buffer, self.stats.as_ref())?
        {
            return Ok((pixels, Some(plan)));
        }
        let started = self.stats.as_ref().map(|_| Instant::now());
        let pixels = buffer.snapshot(crop, self)?;
        if let (Some(stats), Some(t)) = (&self.stats, started)
            && REUSABLE.contains(&pixels.len())
            && crop.is_none()
        {
            stats.record(Stage::Read, elapsed(t));
        }
        Ok((pixels, None))
    }
}

#[derive(PartialEq)]
enum Diff {
    Off,
    Rows,
    Rect,
    Regions,
}

pub struct Sender<M, P> {
    channel: Channel<M, P>,
    mapped: BTreeMap<Key, Mapping>,
    serial: u64,
    generation: u32,
    dirty: bool,
    diff: Diff,
    // One ACKed snapshot: None is the whole image, Some is only that rectangle.
    snapshot: Option<(Key, Option<Rect>, crate::FramePixels)>,
    spare: Option<std::sync::mpsc::SyncSender<Vec<u8>>>,
    loan: Option<fused::Loan>,
    packed: Vec<u8>,
    stats: Option<CaptureStats>,
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "inconsistent Wayland copy state",
    )
}

fn geometry(c: &mut Commit, scale: u32, transform: Transform) -> io::Result<()> {
    let Size { mut w, mut h } = c.pixels;
    if !(1..=16).contains(&scale)
        || !w.is_multiple_of(scale)
        || !h.is_multiple_of(scale)
        || transform.quarter_turns > 3
    {
        return Err(invalid());
    }
    if !transform.quarter_turns.is_multiple_of(2) {
        std::mem::swap(&mut w, &mut h);
    }
    c.logical = Size {
        w: w / scale,
        h: h / scale,
    };
    c.scale_120 = scale * 120;
    c.transform = u32::from(transform.quarter_turns) | (u32::from(transform.flipped) << 2);
    Ok(())
}

impl<M: Read + Write, P: Write> Sender<M, P> {
    pub fn new(channel: Channel<M, P>, dirty: bool) -> Self {
        Self {
            channel,
            mapped: BTreeMap::new(),
            serial: 0,
            generation: 0,
            dirty,
            diff: Diff::Off,
            snapshot: None,
            spare: None,
            loan: None,
            packed: Vec::new(),
            stats: None,
        }
    }

    /// Trim unchanged rows from full damage using one acknowledged, owned
    /// snapshot. Small surfaces (e.g. cursors) do not evict the active window.
    pub fn with_row_diff(mut self) -> Self {
        if self.diff == Diff::Off {
            self.diff = Diff::Rows;
        }
        self
    }

    /// As with row diff, but return one obsolete full allocation to the
    /// associated Wayland reader. Neither side waits on this optional spare.
    pub fn with_row_reuse(mut self, provider: &mut crate::Provider) -> Self {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        provider.state.capture.spare = Some(receive);
        self.spare = Some(send);
        self.with_row_diff()
    }

    /// Also crop the horizontal margins of small updates. No extra buffer:
    /// the obsolete acknowledged snapshot becomes the send scratch space.
    pub fn with_rect_diff(mut self) -> Self {
        self.diff = Diff::Rect;
        self
    }

    /// Crop small updates and split sparse tall updates into bounded bands.
    /// Like row diff, only complete, acknowledged snapshots are eligible.
    pub fn with_regions(mut self) -> Self {
        self.diff = Diff::Regions;
        self
    }

    /// Only lend back an acknowledged snapshot. The producer checks frame
    /// credits, the consumer rechecks the serial before sending any delta.
    pub fn with_fused(
        mut self,
        provider: &mut crate::Provider,
        idle: impl Fn(Key) -> bool + 'static,
    ) -> Self {
        let loan = fused::Loan::default();
        provider.state.capture.fused = Some(Reader {
            loan: loan.clone(),
            idle: Box::new(idle),
            scratch: Vec::new(),
        });
        self.loan = Some(loan);
        self
    }

    pub fn with_stats(mut self, provider: &mut crate::Provider, stats: CaptureStats) -> Self {
        provider.state.capture.stats = Some(stats.clone());
        self.stats = Some(stats);
        self
    }

    fn forget_snapshot(&mut self, key: Key) {
        if self.snapshot.as_ref().is_some_and(|(k, ..)| *k == key) {
            self.snapshot = None;
        }
    }

    /// One worker consumes events in order. A failed transfer ends the session.
    pub fn forward(&mut self, event: Event) -> io::Result<()> {
        self.forward_for_credit(event).map(drop)
    }

    /// Returns true after consecutive, acknowledged identical attachments.
    /// Give the first repeat an immediate callback; a single unchanged
    /// buffer often precedes an interactive update.
    pub fn forward_for_credit(&mut self, event: Event) -> io::Result<bool> {
        self.serial = self.serial.checked_add(1).ok_or_else(invalid)?;
        match event {
            Event::Created(key) => self.channel.create(key),
            Event::Toplevel(key) => self.channel.toplevel(key),
            Event::Popup {
                key,
                parent,
                x,
                y,
                grab,
            } => self
                .channel
                .popup(key, cocoa_way_core::raster::Popup { parent, x, y, grab }),
            Event::Destroyed(key) => {
                self.channel.destroy(key)?;
                self.mapped.remove(&key);
                self.forget_snapshot(key);
                Ok(())
            }
            Event::Attached(frame) => return self.attach(frame, None),
            Event::Compared(image) => return self.attach(image.frame, Some(image.plan)),
            Event::Detached(key) => {
                let commit = Commit::detach(self.channel.session(), self.serial, key);
                self.send(commit, None, &[], &[], 0)?;
                self.mapped.remove(&key);
                self.forget_snapshot(key);
                Ok(())
            }
            Event::Geometry {
                key,
                scale,
                transform,
            } => {
                let mut mapping = *self.mapped.get(&key).ok_or_else(invalid)?;
                let base = mapping.last.serial;
                mapping.last.serial = self.serial;
                mapping.last.full = false;
                mapping.repeated = false;
                geometry(&mut mapping.last, scale, transform)?;
                self.send(mapping.last, Some(mapping.format), &[], &[], base)?;
                self.mapped.insert(key, mapping);
                Ok(())
            }
        }?;
        Ok(false)
    }

    fn attach(&mut self, mut frame: Frame, plan: Option<fused::Plan>) -> io::Result<bool> {
        let mut repeated = false;
        let key = frame.key;
        let size = Size {
            w: frame.width,
            h: frame.height,
        };
        if !size.valid()
            || frame.offset != (0, 0)
            || frame.pixels.len() > MAX_FRAME_BYTES
            || (!frame.packed_damage
                && frame.pixels.len() as u64 != u64::from(size.w) * u64::from(size.h) * 4)
        {
            return Err(invalid());
        }
        let format = match frame.format {
            PixelFormat::Xrgb8888 => Format::Xrgb8888,
            PixelFormat::Argb8888 => Format::Argb8888,
        };
        let previous = self.mapped.get(&key).copied();
        let retained = previous.filter(|m| m.format == format && m.last.pixels == size);
        let mut c = Commit::detach(self.channel.session(), self.serial, key);
        c.pixels = size;
        if let Some(view) = frame.viewport {
            if !view.logical.valid()
                || !(1..=1920).contains(&view.scale_120)
                || frame.transform != Transform::default()
                || frame.packed_damage
            {
                return Err(invalid());
            }
            c.logical = view.logical;
            c.scale_120 = view.scale_120;
        } else {
            geometry(&mut c, frame.scale, frame.transform)?;
        }
        c.buffer = if let Some(mapping) = retained {
            mapping.last.buffer
        } else {
            // Two resource slots per protocol id: the old slot can remain live
            // until the resize is committed. Never recycle a generation.
            self.generation = self.generation.checked_add(1).ok_or_else(invalid)?;
            let first = key.id.checked_mul(2).ok_or_else(invalid)?;
            let use_second = previous
                .and_then(|m| m.last.buffer)
                .is_some_and(|k| k.id == first);
            Some(Key {
                id: first + u64::from(use_second),
                generation: self.generation,
            })
        };
        let delta = if self.dirty && retained.is_some() {
            frame
                .damage
                .map(|d| Rect {
                    x: d.x as i32,
                    y: d.y as i32,
                    w: d.width,
                    h: d.height,
                })
                .filter(|r| *r != size.rect())
        } else {
            None
        };
        c.full = delta.is_none();
        // Only full input is authoritative. A caller-supplied patch can even
        // compact an unpacked snapshot in place below.
        let fits =
            REUSABLE.contains(&frame.pixels.len()) && frame.pixels.capacity() <= *REUSABLE.end();
        let reusable = (self.diff != Diff::Off || self.loan.is_some())
            && c.full
            && !frame.packed_damage
            && fits;
        // A decorated image can exceed the snapshot budget even when the
        // client rectangle fits. Never retain both or diff across their shapes.
        let patch = cfg!(feature = "layer-lease") && frame.packed_damage && delta.is_some() && fits;
        let cacheable = self.diff != Diff::Off && self.loan.is_none() && (reusable || patch);
        let profile = self.stats.is_some() && reusable;
        let mut previous = if cacheable {
            self.snapshot.take()
        } else {
            None
        };
        if let (Some(r), Some(base)) = (delta, retained) {
            if r.clip(size) != Some(r) {
                return Err(invalid());
            }
            let row = r.w as usize * 4;
            let stride = size.w as usize * 4;
            let offset = r.y as usize * stride + r.x as usize * 4;
            let data = if frame.packed_damage {
                if frame.pixels.len() != row * r.h as usize {
                    return Err(invalid());
                }
                &frame.pixels[..]
            } else if row == stride {
                &frame.pixels[offset..offset + row * r.h as usize]
            } else {
                for y in 0..r.h as usize {
                    let src = offset + y * stride;
                    frame.pixels.copy_within(src..src + row, y * row);
                }
                &frame.pixels[..row * r.h as usize]
            };
            repeated = patch
                && c.reuses_image(base.last)
                && previous.as_ref().is_some_and(|(owner, area, old)| {
                    *owner == key && *area == Some(r) && old.as_slice() == data
                });
            if repeated {
                self.send(c, Some(format), &[], &[], base.last.serial)?;
            } else {
                self.send(c, Some(format), &[r], data, base.last.serial)?;
            }
        } else if frame.packed_damage {
            return Err(invalid());
        } else if reusable
            && let Some(plan) = plan
            && self.loan.as_ref().is_some_and(|loan| plan.belongs_to(loan))
            && let Some(base) = retained.filter(|m| m.last.serial == plan.base)
        {
            let stride = size.w as usize * 4;
            let t = profile.then(Instant::now);
            let mut packed = std::mem::take(&mut self.packed);
            packed.clear();
            let total: usize = plan
                .bands
                .iter()
                .map(|r| r.w as usize * 4 * r.h as usize)
                .sum();
            if total > frame.pixels.len() {
                return Err(invalid());
            }
            c.full = total + 16 * plan.bands.len() >= frame.pixels.len();
            repeated = plan.bands.is_empty() && c.reuses_image(base.last);
            let damage = if c.full {
                &[][..]
            } else {
                plan.bands.as_slice()
            };
            let data = if c.full {
                &frame.pixels[..]
            } else if let [r] = damage
                && r.w == size.w
            {
                let start = r.y as usize * stride;
                &frame.pixels[start..start + total]
            } else {
                packed.try_reserve_exact(total).map_err(io::Error::other)?;
                regions::pack(damage, &frame.pixels, stride, |row| {
                    packed.extend_from_slice(row)
                });
                &packed[..]
            };
            if let Some(start) = t {
                self.stats
                    .as_ref()
                    .unwrap()
                    .record(Stage::Pack, elapsed(start));
            }
            self.send(
                c,
                Some(format),
                damage,
                data,
                if c.full { 0 } else { plan.base },
            )?;
            self.packed = packed;
        } else if cacheable
            && let Some(base) = retained
            && let Some((owner, None, old)) = &mut previous
            && *owner == key
        {
            let stride = size.w as usize * 4;
            let plan;
            let rect;
            let t = profile.then(Instant::now);
            let damage = if self.diff == Diff::Regions {
                (plan, _) = regions::scan(old, &frame.pixels, stride);
                plan.rects()
            } else {
                let rows = changed_rows(old, &frame.pixels, stride);
                let range = rows.start * stride..rows.end * stride;
                let band = &frame.pixels[range.clone()];
                let x = if self.diff == Diff::Rect
                    && !rows.is_empty()
                    && band.len() < frame.pixels.len()
                    && band.len() <= 512 << 10
                {
                    changed_columns(&old[range], band, stride).0
                } else {
                    0..stride
                };
                rect = (!rows.is_empty()).then_some(Rect {
                    x: (x.start / 4) as i32,
                    y: rows.start as i32,
                    w: (x.len() / 4) as u32,
                    h: rows.len() as u32,
                });
                rect.as_slice()
            };
            if let Some(start) = t {
                self.stats
                    .as_ref()
                    .unwrap()
                    .record(Stage::Compare, elapsed(start));
            }
            let t = profile.then(Instant::now);
            let mut used = 0;
            let direct = regions::pack(damage, &frame.pixels, stride, |line| {
                old[used..used + line.len()].copy_from_slice(line);
                used += line.len();
            });
            let data = direct.map_or(&old[..used], |r| &frame.pixels[r]);
            c.full = data.len() == frame.pixels.len();
            repeated = damage.is_empty() && c.reuses_image(base.last);
            let damage = if c.full { &[] } else { damage };
            let base_serial = if c.full { 0 } else { base.last.serial };
            if let Some(start) = t {
                self.stats
                    .as_ref()
                    .unwrap()
                    .record(Stage::Pack, elapsed(start));
            }
            self.send(c, Some(format), damage, data, base_serial)?;
        } else {
            self.send(c, Some(format), &[], &frame.pixels, 0)?;
        }
        if let Some(loan) = &self.loan
            && reusable
        {
            loan.give(self.serial, frame);
        } else if cacheable {
            self.snapshot = Some((key, delta, frame.pixels));
            if let Some((_, _, old)) = previous
                && let Some(tx) = &self.spare
                && let Some(old) = crate::pixels::reclaim(old)
            {
                let _ = tx.try_send(old);
            }
        } else {
            self.forget_snapshot(key);
            if c.full
                && !frame.packed_damage
                && frame.pixels.len() > *REUSABLE.end()
                && frame.pixels.capacity() <= *SPARE_BYTES.end()
                && let Some(tx) = &self.spare
                && let Some(old) = crate::pixels::reclaim(frame.pixels)
            {
                let _ = tx.try_send(old);
            }
        }
        let prior = self.mapped.insert(
            key,
            Mapping {
                last: c,
                format,
                repeated,
            },
        );
        Ok(repeated && prior.is_some_and(|m| m.repeated))
    }

    fn send(
        &mut self,
        c: Commit,
        format: Option<Format>,
        damage: &[Rect],
        data: &[u8],
        base: u64,
    ) -> io::Result<()> {
        let mut wire = [0; MAX_LEN];
        let len = c.encode(damage, &mut wire).map_err(|_| invalid())?;
        let start = self
            .stats
            .as_ref()
            .filter(|_| {
                format.is_some()
                    && REUSABLE.contains(&(c.pixels.w as usize * c.pixels.h as usize * 4))
            })
            .map(|s| (s, Instant::now()));
        self.channel.transfer(&wire[..len], base, format, data)?;
        if let Some((stats, start)) = start {
            stats.record(Stage::Transfer, elapsed(start));
            #[cfg(feature = "app-slot")]
            stats.transferred(data.len());
        }
        Ok(())
    }
}
