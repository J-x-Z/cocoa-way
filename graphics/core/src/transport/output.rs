use super::{Error, Link, Result};

/// One virtual display at session start. Width and height are backing
/// pixels. The rate is nominal, not a presentation timestamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputMode {
    pub width: u32,
    pub height: u32,
    pub scale: u32,
    pub refresh_millihz: u32,
}

impl OutputMode {
    pub const LEN: usize = 28;

    fn validate(self, link: Link) -> Result<()> {
        if !link.output_mode() {
            return Err(Error::Unsupported);
        }
        if !(1..=4).contains(&self.scale)
            || !(1_000..=1_000_000).contains(&self.refresh_millihz)
            || [self.width, self.height].iter().any(|v| {
                !(self.scale..=crate::MAX_EDGE).contains(v) || !v.is_multiple_of(self.scale)
            })
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }

    pub fn encode(self, link: Link) -> Result<[u8; Self::LEN]> {
        self.validate(link)?;
        let mut bytes = [0; Self::LEN];
        bytes[..4].copy_from_slice(b"OUT1");
        bytes[4..12].copy_from_slice(&link.session().to_le_bytes());
        let fields = [self.width, self.height, self.scale, self.refresh_millihz];
        for (dst, field) in bytes[12..].as_chunks_mut::<4>().0.iter_mut().zip(fields) {
            dst.copy_from_slice(&field.to_le_bytes());
        }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8; Self::LEN], link: Link) -> Result<Self> {
        if &bytes[..4] != b"OUT1" {
            return Err(Error::Invalid);
        }
        if bytes[4..12] != link.session().to_le_bytes() {
            return Err(Error::Stale);
        }
        let field = |i| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        let mode = Self {
            width: field(12),
            height: field(16),
            scale: field(20),
            refresh_millihz: field(24),
        };
        mode.validate(link)?;
        Ok(mode)
    }
}
