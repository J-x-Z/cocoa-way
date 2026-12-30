//! S16LE stereo framing for one connection. The driver supplies the output
//! buffer and the next input fragment; no device, clock or allocator is needed.

#![forbid(unsafe_code)]

pub const SAMPLE_RATE: f64 = 48_000.0;
pub const CHANNELS: u32 = 2;
pub const BITS_PER_CHANNEL: u32 = 16;
pub const FRAMES_PER_BUFFER: usize = 480;
pub const BUFFER_COUNT: usize = 8;
pub const BYTES_PER_FRAME: usize = CHANNELS as usize * (BITS_PER_CHANNEL as usize / 8);
pub const BUFFER_BYTES: usize = FRAMES_PER_BUFFER * BYTES_PER_FRAME;
pub const STABLE_BYTES: u64 = SAMPLE_RATE as u64 * BYTES_PER_FRAME as u64;

pub struct PcmBlock {
    pub len: usize,
    pub eof: bool,
}

impl PcmBlock {
    /// Prime the normal queue, but don't strand short sounds at a gap or EOF.
    pub fn can_start(&self, pending: usize) -> bool {
        pending != 0 && (pending == BUFFER_COUNT || self.len < BUFFER_BYTES)
    }
}

#[derive(Default)]
pub struct PcmReader {
    tail: [u8; BYTES_PER_FRAME - 1],
    used: usize,
}

impl PcmReader {
    /// Read directly into the unused part of the caller's buffer. Some(n)
    /// supplies n bytes, Some(0) ends the stream, and None marks a gap.
    pub fn fill_with<E>(
        &mut self,
        target: &mut [u8; BUFFER_BYTES],
        mut read: impl FnMut(&mut [u8]) -> Result<Option<usize>, E>,
    ) -> Result<PcmBlock, E> {
        target[..self.used].copy_from_slice(&self.tail[..self.used]);
        let mut remaining = &mut target[self.used..];
        let mut eof = false;
        while !remaining.is_empty() {
            match read(remaining)? {
                Some(0) => {
                    eof = true;
                    break;
                }
                Some(n) => remaining = &mut remaining[n..],
                None => break,
            }
        }
        // Only the incomplete stereo frame survives a gap, never a disconnect.
        let offset = BUFFER_BYTES - remaining.len();
        let len = offset - offset % BYTES_PER_FRAME;
        self.used = if eof { 0 } else { offset - len };
        self.tail[..self.used].copy_from_slice(&target[len..len + self.used]);
        Ok(PcmBlock { len, eof })
    }

    #[cfg(test)]
    pub(crate) fn buffered_bytes(&self) -> usize {
        self.used
    }
}
