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
#[cfg(feature = "frame-lease")]
type RowReader = dyn FnMut(u64, Rows<'_>) -> io::Result<()> + Send;

/// Private destinations for one packed slot payload. Gaps are not writable
/// through this view and do not count towards the negotiated byte length.
#[cfg(feature = "frame-lease")]
pub struct Rows<'a> {
    lines: std::slice::ChunksExactMut<'a, u8>,
    columns: std::ops::Range<usize>,
}

#[cfg(feature = "frame-lease")]
impl<'a> Rows<'a> {
    pub fn payload_len(&self) -> usize {
        self.lines.len() * self.columns.len()
    }

    pub fn into_rows(self) -> impl ExactSizeIterator<Item = &'a mut [u8]> {
        self.lines.map(move |line| &mut line[self.columns.clone()])
    }
}

enum Access {
    Publish(Box<Writer>),
    Snapshot(Box<Reader>),
    #[cfg(feature = "frame-lease")]
    Rows(Box<RowReader>),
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

    /// Only for a locally bound managed slot. Check the mapping serial once
    /// before and once after copying all rows; packed reads use a single row.
    #[cfg(feature = "frame-lease")]
    pub fn row_reader(
        id: NonZeroU64,
        read: impl FnMut(u64, Rows<'_>) -> io::Result<()> + Send + 'static,
    ) -> Self {
        Self {
            id,
            capacity: Capacity::Managed,
            access: Access::Rows(Box::new(read)),
        }
    }

    #[cfg(feature = "frame-lease")]
    pub(super) fn can_read_rows(&self, len: usize) -> bool {
        matches!(self.access, Access::Rows(_)) && self.eligible(len)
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
        match &mut self.access {
            Access::Snapshot(read) => read(serial, data),
            #[cfg(feature = "frame-lease")]
            Access::Rows(read) => {
                let width = data.len();
                let rows = Rows {
                    lines: data.chunks_exact_mut(width),
                    columns: 0..width,
                };
                read(serial, rows)
            }
            Access::Publish(_) => Err(io::ErrorKind::PermissionDenied.into()),
        }
    }

    #[cfg(feature = "frame-lease")]
    pub(super) fn snapshot_rows(
        &mut self,
        serial: u64,
        data: &mut [u8],
        stride: usize,
        columns: std::ops::Range<usize>,
        notice: [u8; NOTICE],
    ) -> io::Result<()> {
        if columns.is_empty() || columns.end > stride || !data.len().is_multiple_of(stride) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let rows = Rows {
            lines: data.chunks_exact_mut(stride),
            columns,
        };
        if notice != self.notice(serial, rows.payload_len())? {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let Access::Rows(read) = &mut self.access else {
            return Err(io::ErrorKind::PermissionDenied.into());
        };
        read(serial, rows)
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
