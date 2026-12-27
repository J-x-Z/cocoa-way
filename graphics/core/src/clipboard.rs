//! One user-initiated exchange at a time on a dedicated, private CWT1 port.
//! Not a paste command. Images require explicit support from both ends.
use crate::{
    Key,
    transport::{Lane, Link, Stream},
};
use std::io::{self, Read, Write};

pub const LIMIT: usize = 64 * 1024;
pub const PNG_LIMIT: usize = 4 << 20;
pub const PNG_AXIS: u32 = 4096;
pub const PNG_PIXELS: u32 = 4_194_304;

/// Cheap wire and selection bounds only. Never publish untrusted encoded
/// bytes on the host: its image worker must decode and re-encode the raster.
pub fn valid_png(bytes: &[u8]) -> bool {
    if !(33..=PNG_LIMIT).contains(&bytes.len())
        || !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
    {
        return false;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    (1..=PNG_AXIS).contains(&w) && (1..=PNG_AXIS).contains(&h) && w * h <= PNG_PIXELS
}
const HEADER: usize = 20;
const MAX: usize = HEADER + LIMIT;
const IMAGE_OFFER: u8 = 6;
const IMAGE_FETCH: u8 = 7;
const IMAGE_REPLY: u8 = 8;
const PIECE: u8 = 9;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Focus {
    pub target: Key,
    /// Serial of the last successful enter, not the latest motion.
    pub entered: u64,
}

// Do not derive Debug: event or error diagnostics must never contain clipboard data.
pub enum Request {
    Offer(String),
    Fetch,
    OfferPng(Vec<u8>),
    FetchPng,
}

pub enum Reply {
    Accepted,
    Text(String),
    Png(Vec<u8>),
    Unavailable,
}

pub fn valid(text: &str) -> bool {
    (1..=LIMIT).contains(&text.len()) && !text.contains('\0')
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid clipboard exchange")
}

pub struct Channel<T> {
    port: T,
    stream: Stream,
    png: bool,
}

struct Head {
    serial: u64,
    focus: Focus,
    kind: u8,
    body: Vec<u8>,
}

fn text(bytes: Vec<u8>) -> io::Result<String> {
    String::from_utf8(bytes)
        .ok()
        .filter(|s| valid(s))
        .ok_or_else(invalid)
}

impl<T: Read + Write> Channel<T> {
    pub fn new(link: Link, port: T) -> io::Result<Self> {
        let png = link.clipboard_png();
        if !link.window_actions() || link.max_chunk() < MAX + if png { 8 } else { 0 } {
            return Err(invalid());
        }
        let stream = link.bind(Lane::Clipboard).map_err(|_| invalid())?;
        Ok(Self { port, stream, png })
    }

    // Only negotiated PNG peers use asymmetric chunk counts. They echo the
    // first request frame's serial explicitly. Text-only wire bytes are frozen.
    fn send(
        &mut self,
        focus: Focus,
        reply_to: Option<u64>,
        kind: u8,
        body: &[u8],
    ) -> io::Result<u64> {
        let key = focus.target;
        if Key::new(key.id, key.generation).is_err() || focus.entered == 0 {
            return Err(invalid());
        }
        let image = matches!(kind, IMAGE_OFFER | IMAGE_REPLY);
        if (image && (!self.png || !valid_png(body))) || (kind == IMAGE_FETCH && !self.png) {
            return Err(invalid());
        }
        let mut bytes = Vec::with_capacity(HEADER + 8 + if image { 4 } else { body.len() });
        bytes.extend_from_slice(&key.id.to_le_bytes());
        bytes.extend_from_slice(&key.generation.to_le_bytes());
        bytes.extend_from_slice(&focus.entered.to_le_bytes());
        if self.png
            && let Some(serial) = reply_to
        {
            bytes.extend_from_slice(&serial.to_le_bytes());
        }
        if image {
            bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
        } else {
            bytes.extend_from_slice(body);
        }
        let serial = self.stream.send(&mut self.port, kind, &bytes)?;
        if image {
            for chunk in body.chunks(LIMIT) {
                self.stream.send(&mut self.port, PIECE, chunk)?;
            }
        }
        Ok(serial)
    }

    fn receive(&mut self, expected: Option<(Focus, u64)>) -> io::Result<Head> {
        let mut data = vec![0; MAX + if self.png { 8 } else { 0 }];
        let msg = self.stream.receive(&mut self.port, &mut data)?;
        data.truncate(msg.length);
        if data.len() < HEADER {
            return Err(invalid());
        }
        let target = Key::new(
            u64::from_le_bytes(data[..8].try_into().unwrap()),
            u32::from_le_bytes(data[8..12].try_into().unwrap()),
        )
        .map_err(|_| invalid())?;
        let entered = u64::from_le_bytes(data[12..HEADER].try_into().unwrap());
        if entered == 0 {
            return Err(invalid());
        }
        let focus = Focus { target, entered };
        let mut at = HEADER;
        if let Some((want, serial)) = expected {
            let id = if self.png {
                let bytes = data.get(at..at + 8).ok_or_else(invalid)?;
                at += 8;
                u64::from_le_bytes(bytes.try_into().unwrap())
            } else {
                msg.serial
            };
            if id != serial || want != focus {
                return Err(invalid());
            }
        }
        data.drain(..at);
        Ok(Head {
            serial: msg.serial,
            focus,
            kind: msg.kind,
            body: data,
        })
    }

    fn image(&mut self, length: &[u8]) -> io::Result<Vec<u8>> {
        let n = u32::from_le_bytes(length.try_into().map_err(|_| invalid())?) as usize;
        if !self.png || !(33..=PNG_LIMIT).contains(&n) {
            return Err(invalid());
        }
        let mut png = vec![0; n];
        for chunk in png.chunks_mut(LIMIT) {
            let part = self.stream.receive(&mut self.port, chunk)?;
            if part.kind != PIECE || part.length != chunk.len() {
                return Err(invalid());
            }
        }
        if !valid_png(&png) {
            return Err(invalid());
        }
        Ok(png)
    }

    /// No unsolicited guest offers; a response must match both the request and
    /// its original window incarnation. Retire this lane on any I/O error.
    pub fn request(&mut self, focus: Focus, action: Request) -> io::Result<Reply> {
        let (kind, data) = match &action {
            Request::Offer(s) if valid(s) => (1, s.as_bytes()),
            Request::Offer(_) => return Err(invalid()),
            Request::Fetch => (2, &[][..]),
            Request::OfferPng(bytes) => (IMAGE_OFFER, bytes.as_slice()),
            Request::FetchPng => (IMAGE_FETCH, &[][..]),
        };
        let sent = self.send(focus, None, kind, data)?;
        let reply = self.receive(Some((focus, sent)))?;
        match (kind, reply.kind) {
            (1 | IMAGE_OFFER, 3) if reply.body.is_empty() => Ok(Reply::Accepted),
            (2, 4) => text(reply.body).map(Reply::Text),
            (IMAGE_FETCH, IMAGE_REPLY) => self.image(&reply.body).map(Reply::Png),
            (_, 5) if reply.body.is_empty() => Ok(Reply::Unavailable),
            _ => Err(invalid()),
        }
    }

    pub fn respond(&mut self, handle: impl FnOnce(Focus, Request) -> Reply) -> io::Result<()> {
        let Head {
            serial,
            focus,
            kind,
            body,
        } = self.receive(None)?;
        let request = match kind {
            1 => Request::Offer(text(body)?),
            2 if body.is_empty() => Request::Fetch,
            IMAGE_OFFER => Request::OfferPng(self.image(&body)?),
            IMAGE_FETCH if self.png && body.is_empty() => Request::FetchPng,
            _ => return Err(invalid()),
        };
        let reply = handle(focus, request);
        let (tag, data) = match (kind, &reply) {
            (1 | IMAGE_OFFER, Reply::Accepted) => (3, &[][..]),
            (2, Reply::Text(t)) if valid(t) => (4, t.as_bytes()),
            (IMAGE_FETCH, Reply::Png(bytes)) if valid_png(bytes) => (IMAGE_REPLY, bytes.as_slice()),
            _ => (5, &[][..]),
        };
        let sent = self.send(focus, Some(serial), tag, data)?;
        if !self.png && sent != serial {
            return Err(invalid());
        }
        Ok(())
    }
}
