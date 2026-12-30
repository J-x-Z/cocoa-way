//! One local staging allocation per CWT1_SLOT1 connection. The notification
//! only identifies a previously bound slot. It never grants an import right.
//! Channel::transfer waits for the exact serial's ACK before any slot reuse.
use std::{io, num::NonZeroU64};

pub const OFFSET: usize = 16;
pub(super) const READY: u8 = 8;
pub(super) const NOTICE: usize = 24;

/// Both endpoints choose this from the local allocation, not the notification.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Capacity {
    Small,
    Hd,
    /// Private Proton frame, including client decorations at 1080p.
    Managed,
}

impl Capacity {
    pub const fn bytes(self) -> usize {
        match self {
            Self::Small => 1 << 20,
            Self::Hd => 8 << 20,
            Self::Managed => 9 << 20,
        }
    }

    pub fn eligible(self, len: usize) -> bool {
        (16384..=self.bytes() - OFFSET).contains(&len)
    }
}

type Writer = dyn FnMut(u64, &[u8]) -> io::Result<()> + Send;
type Reader = dyn FnMut(u64, &mut [u8]) -> io::Result<()> + Send;

enum Access {
    Publish(Box<Writer>),
    Snapshot(Box<Reader>),
}

pub struct Slot {
    id: NonZeroU64,
    capacity: Capacity,
    access: Access,
}

impl Slot {
    pub fn writer(
        id: NonZeroU64,
        capacity: Capacity,
        write: impl FnMut(u64, &[u8]) -> io::Result<()> + Send + 'static,
    ) -> Self {
        Self {
            id,
            capacity,
            access: Access::Publish(Box::new(write)),
        }
    }

    pub fn reader(
        id: NonZeroU64,
        capacity: Capacity,
        read: impl FnMut(u64, &mut [u8]) -> io::Result<()> + Send + 'static,
    ) -> Self {
        Self {
            id,
            capacity,
            access: Access::Snapshot(Box::new(read)),
        }
    }

    pub(super) fn eligible(&self, len: usize) -> bool {
        self.capacity.eligible(len)
    }

    fn notice(&self, serial: u64, len: usize) -> io::Result<[u8; NOTICE]> {
        if !self.eligible(len) || serial == 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut bytes = [0; NOTICE];
        bytes[..8].copy_from_slice(&self.id.get().to_le_bytes());
        bytes[8..16].copy_from_slice(&serial.to_le_bytes());
        bytes[16..].copy_from_slice(&(len as u64).to_le_bytes());
        Ok(bytes)
    }

    pub(super) fn publish(&mut self, serial: u64, data: &[u8]) -> io::Result<[u8; NOTICE]> {
        let notice = self.notice(serial, data.len())?;
        let Access::Publish(write) = &mut self.access else {
            return Err(io::ErrorKind::PermissionDenied.into());
        };
        write(serial, data)?;
        Ok(notice)
    }

    pub(super) fn snapshot(
        &mut self,
        serial: u64,
        data: &mut [u8],
        notice: [u8; NOTICE],
    ) -> io::Result<()> {
        if notice != self.notice(serial, data.len())? {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let Access::Snapshot(read) = &mut self.access else {
            return Err(io::ErrorKind::PermissionDenied.into());
        };
        read(serial, data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_unbound_or_stale_notices_before_memory_access() {
        let mut output = vec![0; 16384];
        let id = NonZeroU64::new(9).unwrap();
        let mut reader = Slot::reader(id, Capacity::Small, |_, _| {
            panic!("invalid notice reached the slot")
        });
        let mut writer = Slot::writer(id, Capacity::Small, |_, _| Ok(()));
        let receipt = writer.publish(2, &output).unwrap();
        for i in 0..NOTICE {
            let mut altered = receipt;
            altered[i] ^= 1;
            assert!(reader.snapshot(2, &mut output, altered).is_err());
        }
        assert!(reader.snapshot(3, &mut output, receipt).is_err());
        assert!(writer.snapshot(2, &mut output, receipt).is_err());
        assert!(reader.publish(2, &output).is_err());
        assert!(writer.publish(0, &output).is_err());
        for cap in [Capacity::Small, Capacity::Hd, Capacity::Managed] {
            assert!(!cap.eligible(16383));
            assert!(cap.eligible(cap.bytes() - OFFSET));
            assert!(!cap.eligible(cap.bytes() - OFFSET + 1));
        }
        assert!(Capacity::Hd.eligible(1920 * 1080 * 4));
        let framed_1080p = 1928 * 1092 * 4;
        assert!(!Capacity::Hd.eligible(framed_1080p));
        assert!(Capacity::Managed.eligible(framed_1080p));
        assert!(!Capacity::Small.eligible(1920 * 1080 * 4));
    }
}
