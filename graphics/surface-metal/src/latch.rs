//! One replaceable root per window; deltas remain relative to the last
//! upload, not the last network packet. A waiting lease owns no pixels.
use super::*;
use cocoa_way_core::raster::ImageLease;

struct Pending<P> {
    lease: ImageLease<P>,
    damage: Damage,
    retry: UploadRetry,
}

#[derive(Default)]
pub struct FrameLatch<P = Vec<u8>> {
    latest: Option<Pending<P>>,
    pub offered: u64,
    pub incoming_bytes: u64,
    pub coalesced: u64,
    pub uploaded: u64,
    pub staged_bytes: u64,
    pub shared_bytes: u64,
    pub shared_frames: u64,
    pub expired: u64,
    pub rebased: u64,
    pub abandoned: u64,
}

#[derive(Debug, Eq, PartialEq)]
pub enum LatchPoll {
    Ready,
    GpuBusy,
    AwaitUpdate,
}

impl<P: UploadSource> FrameLatch<P> {
    /// Return true to release transport credit without staging. Otherwise
    /// the caller must submit this image immediately with the returned damage.
    pub fn offer(
        &mut self,
        gpu: &MetalReceiver,
        image: &Image<P>,
        damage: &mut Damage,
        eligible: bool,
    ) -> Result<bool> {
        let last = self.latest.as_ref().map_or(gpu.serial, |p| p.lease.serial);
        if image.serial <= last {
            return Err(Error::new(ErrorKind::InvalidInput, "stale deferred image"));
        }
        validate(&image.into(), damage)?;
        // Preserve immediate first paint and resize. If a live transition
        // interrupts a deferred sequence, the CPU image includes its patches.
        if !eligible || gpu.frame.as_ref().is_none_or(|f| f.desc != image.desc) {
            if self.latest.take().is_some() {
                *damage = Damage::Full;
                self.rebased += 1;
            }
            return Ok(false);
        }

        self.offered += 1;
        self.incoming_bytes += match &*damage {
            Damage::Full => image.bytes().len() as u64,
            Damage::Pixels(rs) => rs.iter().map(|r| r.w as u64 * r.h as u64 * 4).sum(),
        };
        let mut merged = std::mem::replace(damage, Damage::Full);
        if let Some(old) = self.latest.take() {
            self.coalesced += 1;
            if old.lease.key != image.key || old.lease.desc != image.desc {
                merged = Damage::Full;
            } else {
                // Rectangles all refer to the new retained image, so overlap
                // is harmless. The normal Aether upload pass compacts them.
                merged.merge(&old.damage);
            }
        }
        self.latest = Some(Pending {
            lease: image.lease(),
            damage: merged,
            retry: UploadRetry::default(),
        });
        Ok(true)
    }

    /// Never acquire a pixel lease until both a drawable and render credit
    /// are available. No command or drawable is held by a waiting ticket.
    pub fn poll(&mut self, gpu: &mut MetalReceiver) -> Result<LatchPoll> {
        if !gpu.has_present_credit() {
            return Ok(LatchPoll::GpuBusy);
        }
        let Some(pending) = self.latest.as_mut() else {
            return Ok(LatchPoll::Ready);
        };
        let Some(image) = pending.lease.acquire() else {
            self.expired += 1;
            return Ok(LatchPoll::AwaitUpdate);
        };
        let Some(submission) = gpu.poll_ordered(&image, &pending.damage, &mut pending.retry)?
        else {
            return Ok(LatchPoll::GpuBusy);
        };
        self.uploaded += 1;
        self.staged_bytes += submission.uploaded_bytes as u64;
        self.shared_bytes += submission.shared_bytes as u64;
        self.shared_frames += u64::from(submission.shared_bytes != 0);
        self.latest = None;
        Ok(LatchPoll::Ready)
    }

    pub fn clear(&mut self) {
        if self.latest.take().is_some() {
            self.abandoned += 1;
        }
    }
}
