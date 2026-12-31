//! Ordered metadata and resource lanes. One outstanding update is the credit
//! limit. Never drive this blocking channel on the input or UI thread. Any
//! framing or I/O error terminates the session, including both physical lanes.
use super::{Change, MAX_IMAGE, Popup, Receiver};
use crate::{
    Format, Key, Source,
    transport::{Lane, Link, Stats, Stream},
    wire::{Commit, MAX_LEN},
};
use std::io::{self, Read, Write};

const CREATE: u8 = 1;
const DESTROY: u8 = 2;
const UPDATE: u8 = 3;
const DATA: u8 = 4;
const ACK: u8 = 5;
const TOPLEVEL: u8 = 6;
const POPUP: u8 = 7;
const PREFIX: usize = 16;

/// Private receive storage. A backend can also offer a second, unpublished
/// snapshot for a delta without waiting for an in-flight reader.
pub trait ReceiveStorage<B> {
    fn allocate(&mut self, bytes: usize, replaces: bool) -> B;

    /// Return independent, unpublished storage or None. A large band may
    /// also be an inset rectangle when the slot supports direct row reads.
    #[cfg(feature = "frame-lease")]
    fn spare(&mut self, _base: &B, _busy: bool, _large_band: bool) -> Option<B> {
        None
    }
}

impl<B, F: FnMut(usize, bool) -> B> ReceiveStorage<B> for F {
    fn allocate(&mut self, bytes: usize, replaces: bool) -> B {
        self(bytes, replaces)
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid surface transfer")
}

fn put_key(bytes: &mut [u8], key: Key) -> io::Result<()> {
    Key::new(key.id, key.generation).map_err(|_| invalid())?;
    bytes[..8].copy_from_slice(&key.id.to_le_bytes());
    bytes[8..12].copy_from_slice(&key.generation.to_le_bytes());
    Ok(())
}

fn get_key(bytes: &[u8]) -> io::Result<Key> {
    Key::new(
        u64::from_le_bytes(bytes[..8].try_into().unwrap()),
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
    )
    .map_err(|_| invalid())
}

pub struct Channel<M, P> {
    session: u64,
    meta: M,
    pixels: P,
    control: Stream,
    resources: Stream,
    toplevels: bool,
    popups: bool,
    chunk: usize,
    #[cfg(feature = "app-slot")]
    slot: Option<super::slot::Slot>,
    #[cfg(all(feature = "app-slot", feature = "frame-lease"))]
    managed: bool,
    failed: bool,
}

impl<M, P> Channel<M, P> {
    pub fn new(link: Link, meta: M, pixels: P) -> crate::Result<Self> {
        Ok(Self {
            session: link.session(),
            meta,
            pixels,
            control: link.bind(Lane::Surface)?,
            resources: link.bind(Lane::Resource)?,
            toplevels: link.toplevels(),
            popups: link.popups(),
            chunk: link.max_chunk(),
            #[cfg(feature = "app-slot")]
            slot: None,
            #[cfg(all(feature = "app-slot", feature = "frame-lease"))]
            managed: link.managed_game(),
            failed: false,
        })
    }

    #[cfg(feature = "app-slot")]
    pub fn with_slot(mut self, slot: super::slot::Slot) -> Self {
        self.slot = Some(slot);
        self
    }

    pub fn session(&self) -> u64 {
        self.session
    }

    /// (sent, received) including CWT1 headers, metadata then pixel lane.
    pub fn counts(&self) -> [(Stats, Stats); 2] {
        [self.control.counts(), self.resources.counts()]
    }

    fn start(&mut self) -> io::Result<()> {
        if self.failed {
            return Err(invalid());
        }
        self.failed = true;
        Ok(())
    }
}

impl<M: Read + Write, P: Write> Channel<M, P> {
    fn send_key(&mut self, kind: u8, key: Key) -> io::Result<()> {
        let mut payload = [0; 12];
        put_key(&mut payload, key)?;
        self.start()?;
        self.control.send(&mut self.meta, kind, &payload)?;
        self.failed = false;
        Ok(())
    }

    pub fn create(&mut self, surface: Key) -> io::Result<()> {
        self.send_key(CREATE, surface)
    }

    pub fn destroy(&mut self, surface: Key) -> io::Result<()> {
        self.send_key(DESTROY, surface)
    }

    /// Call exactly once, between creation and the first xdg_toplevel buffer.
    pub fn toplevel(&mut self, surface: Key) -> io::Result<()> {
        if !self.toplevels {
            return Err(io::ErrorKind::Unsupported.into());
        }
        self.send_key(TOPLEVEL, surface)
    }

    /// Send before the corresponding buffer update. Does not consume a
    /// SurfaceCommitV1 serial or require an extra graphics credit.
    pub fn popup(&mut self, key: Key, popup: Popup) -> io::Result<()> {
        if !self.popups {
            return Err(io::ErrorKind::Unsupported.into());
        }
        if !popup.valid(key) {
            return Err(invalid());
        }
        let mut payload = [0; 36];
        put_key(&mut payload, key)?;
        put_key(&mut payload[12..], popup.parent)?;
        payload[24..28].copy_from_slice(&popup.x.to_le_bytes());
        payload[28..32].copy_from_slice(&popup.y.to_le_bytes());
        payload[32..].copy_from_slice(&u32::from(popup.grab).to_le_bytes());
        self.start()?;
        self.control.send(&mut self.meta, POPUP, &payload)?;
        self.failed = false;
        Ok(())
    }

    /// The commit payload stays byte-for-byte compatible with SurfaceCommitV1.
    /// Base and format describe the copy, never an imported host handle.
    pub fn transfer(
        &mut self,
        wire: &[u8],
        base: u64,
        format: Option<Format>,
        bytes: &[u8],
    ) -> io::Result<()> {
        let decoded = Commit::decode(wire).map_err(|_| invalid())?;
        let c = decoded.commit;
        let code: u32 = match format {
            None => 0,
            Some(Format::Xrgb8888) => 1,
            Some(Format::Argb8888) => 2,
            _ => return Err(invalid()),
        };
        if c.session != self.session
            || c.buffer.is_some() != format.is_some()
            || (base == 0) != (c.full || c.buffer.is_none())
            || !c.pixels.valid() && c.buffer.is_some()
            || bytes.len() > MAX_IMAGE
        {
            return Err(invalid());
        }
        let area = u64::from(c.pixels.w) * u64::from(c.pixels.h);
        let sent = if c.full {
            area
        } else {
            decoded
                .damage()
                .map(|r| u64::from(r.w) * u64::from(r.h))
                .sum()
        };
        if sent > area || area * 4 > MAX_IMAGE as u64 || bytes.len() as u64 != sent * 4 {
            return Err(invalid());
        }
        let mut payload = [0; PREFIX + MAX_LEN];
        payload[..8].copy_from_slice(&base.to_le_bytes());
        payload[8..12].copy_from_slice(&code.to_le_bytes());
        payload[12..16].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
        payload[PREFIX..PREFIX + wire.len()].copy_from_slice(wire);
        self.start()?;
        self.control
            .send(&mut self.meta, UPDATE, &payload[..PREFIX + wire.len()])?;
        self.send_pixels(c.serial, bytes)?;
        let mut ack = [0; 8];
        let msg = self.control.receive(&mut self.meta, &mut ack)?;
        if msg.kind != ACK || msg.length != 8 || u64::from_le_bytes(ack) != c.serial {
            return Err(invalid());
        }
        self.failed = false;
        Ok(())
    }

    fn send_pixels(&mut self, _serial: u64, bytes: &[u8]) -> io::Result<()> {
        #[cfg(feature = "app-slot")]
        if let Some(slot) = &mut self.slot
            && slot.eligible(bytes.len())
        {
            let notice = slot.publish(_serial, bytes)?;
            self.resources
                .send(&mut self.pixels, super::slot::READY, &notice)?;
            return Ok(());
        }
        for chunk in bytes.chunks(self.chunk) {
            self.resources.send(&mut self.pixels, DATA, chunk)?;
        }
        Ok(())
    }
}

impl<B: std::ops::DerefMut<Target = [u8]> + Clone> super::Offer<'_, B> {
    #[cfg(feature = "frame-lease")]
    fn accept_snapshot(self, fresh: B, len: usize) -> io::Result<()> {
        let ready = Self {
            expected: len,
            replaces: true,
            ..self
        };
        ready.accept_pixels(fresh, None).map_err(|_| invalid())
    }

    fn read_into<M: Read + Write, P: Read>(
        self,
        storage: &mut impl ReceiveStorage<B>,
        channel: &mut Channel<M, P>,
    ) -> io::Result<()> {
        let c = self.decoded.commit;
        #[cfg(feature = "frame-lease")]
        let spare = if !self.replaces && self.expected != 0 {
            let old = self.receiver.image(c.surface).ok_or_else(invalid)?;
            let single = {
                let mut damage = self.decoded.damage();
                if damage.len() == 1 {
                    damage.next()
                } else {
                    None
                }
            };
            let base = old.bytes();
            let len = base.len();
            let large = self.expected >= len / 2;
            let band = single.filter(|r| r.w == c.pixels.w);
            let large_band = band.is_some() && large;
            #[cfg(feature = "app-slot")]
            let strided = if let Some(r) = single
                && r.w < c.pixels.w
                && large
                && channel.managed
                && let Some(slot) = &mut channel.slot
                && slot.can_read_rows(self.expected)
            {
                Some((r, slot))
            } else {
                None
            };
            #[cfg(feature = "app-slot")]
            let large_band = large_band || strided.is_some();
            // Strong count is only a hint. Arc::make_mut still protects against
            // a waiting consumer upgrading its lease during the receive.
            let busy = std::sync::Arc::strong_count(old.backing()) > 1;
            if let Some(mut fresh) = storage.spare(old.backing(), busy, large_band) {
                let dst = &mut fresh[..];
                if dst.len() != len {
                    return Err(invalid());
                }
                let stride = old.desc.stride as usize;
                #[cfg(feature = "app-slot")]
                if let Some((r, slot)) = strided {
                    // The offer bounds this single rectangle against the exact
                    // retained base. Its packed notice excludes all four edges.
                    let start = r.y as usize * stride;
                    let end = start + r.h as usize * stride;
                    let left = r.x as usize * 4;
                    let right = left + r.w as usize * 4;
                    let notice = receive_notice(&mut channel.resources, &mut channel.pixels)?;
                    let rows = &mut dst[start..end];
                    slot.snapshot_rows(c.serial, rows, stride, left..right, notice)?;
                    for (to, from) in rows
                        .chunks_exact_mut(stride)
                        .zip(base[start..end].chunks_exact(stride))
                    {
                        to[..left].copy_from_slice(&from[..left]);
                        to[right..].copy_from_slice(&from[right..]);
                    }
                    dst[..start].copy_from_slice(&base[..start]);
                    dst[end..].copy_from_slice(&base[end..]);
                    return self.accept_snapshot(fresh, len);
                }
                if let Some(r) = band {
                    let start = r.y as usize * stride;
                    let end = start + self.expected;
                    dst[..start].copy_from_slice(&base[..start]);
                    dst[end..].copy_from_slice(&base[end..]);
                    channel.receive_pixels(c.serial, &mut dst[start..end])?;
                    return self.accept_snapshot(fresh, len);
                }
                dst.copy_from_slice(base);
                Some(fresh)
            } else {
                None
            }
        } else {
            None
        };
        #[cfg(not(feature = "frame-lease"))]
        let spare = None;
        let mut data = storage.allocate(self.expected, self.replaces);
        if data.len() != self.expected {
            return Err(invalid());
        }
        channel.receive_pixels(c.serial, &mut data)?;
        self.accept_pixels(data, spare).map_err(|_| invalid())
    }
}

#[cfg(feature = "app-slot")]
fn receive_notice(
    resources: &mut Stream,
    pixels: &mut impl Read,
) -> io::Result<[u8; super::slot::NOTICE]> {
    let mut notice = [0; super::slot::NOTICE];
    let part = resources.receive(pixels, &mut notice)?;
    if part.kind != super::slot::READY || part.length != notice.len() {
        return Err(invalid());
    }
    Ok(notice)
}

impl<M: Read + Write, P: Read> Channel<M, P> {
    fn receive_pixels(&mut self, _serial: u64, data: &mut [u8]) -> io::Result<()> {
        #[cfg(feature = "app-slot")]
        if let Some(slot) = &mut self.slot
            && slot.eligible(data.len())
        {
            let notice = receive_notice(&mut self.resources, &mut self.pixels)?;
            return slot.snapshot(_serial, data, notice);
        }
        for row in data.chunks_mut(self.chunk) {
            let part = self.resources.receive(&mut self.pixels, row)?;
            if part.kind != DATA || part.length != row.len() {
                return Err(invalid());
            }
        }
        Ok(())
    }

    /// Source is chosen locally, never by a remote declaration. The consumer
    /// runs after admission and before returning the next credit.
    pub fn receive<T>(
        &mut self,
        rx: &mut Receiver,
        source: Source,
        consume: impl FnOnce(Change, &mut Receiver) -> io::Result<T>,
    ) -> io::Result<T> {
        self.receive_into(rx, source, |len, _| vec![0; len], consume)
    }

    /// Supply private writable storage after checking format, serial, base,
    /// resident budget and payload size. Only a complete image can replace
    /// the retained pixels. A short read drops the uncommitted storage.
    pub fn receive_into<T, B: std::ops::DerefMut<Target = [u8]> + Clone>(
        &mut self,
        rx: &mut super::FrameReceiver<B>,
        source: Source,
        mut storage: impl ReceiveStorage<B>,
        consume: impl FnOnce(Change, &mut super::FrameReceiver<B>) -> io::Result<T>,
    ) -> io::Result<T> {
        self.start()?;
        if self.session != rx.scene.session() {
            return Err(invalid());
        }
        let mut payload = [0; PREFIX + MAX_LEN];
        let msg = self.control.receive(&mut self.meta, &mut payload)?;
        let change = match msg.kind {
            CREATE | DESTROY | TOPLEVEL if msg.length == 12 => {
                let key = get_key(&payload)?;
                if msg.kind == CREATE {
                    rx.create(key, source).map_err(|_| invalid())?;
                    Change::Created(key)
                } else if msg.kind == TOPLEVEL {
                    if !self.toplevels
                        || !rx.scene.contains(key)
                        || rx.images.contains_key(&key)
                        || rx.popup(key).is_some()
                        || !rx.toplevels.insert(key)
                    {
                        return Err(invalid());
                    }
                    Change::Toplevel(key)
                } else {
                    rx.destroy(key).map_err(|_| invalid())?;
                    Change::Destroyed(key)
                }
            }
            POPUP if self.popups && msg.length == 36 => {
                let key = get_key(&payload)?;
                let popup = Popup {
                    parent: get_key(&payload[12..])?,
                    x: i32::from_le_bytes(payload[24..28].try_into().unwrap()),
                    y: i32::from_le_bytes(payload[28..32].try_into().unwrap()),
                    grab: match u32::from_le_bytes(payload[32..36].try_into().unwrap()) {
                        0 => false,
                        1 => true,
                        _ => return Err(invalid()),
                    },
                };
                rx.place(key, popup).map_err(|_| invalid())?;
                Change::Popup(key, popup)
            }
            UPDATE if msg.length >= PREFIX => {
                let base = u64::from_le_bytes(payload[..8].try_into().unwrap());
                let format = match u32::from_le_bytes(payload[8..12].try_into().unwrap()) {
                    0 => None,
                    1 => Some(Format::Xrgb8888),
                    2 => Some(Format::Argb8888),
                    _ => return Err(invalid()),
                };
                let len = u32::from_le_bytes(payload[12..16].try_into().unwrap()) as usize;
                let offer = rx
                    .offer(&payload[PREFIX..msg.length], base, format)
                    .map_err(|_| invalid())?;
                if offer.payload_len() != len {
                    return Err(invalid());
                }
                let commit = offer.decoded.commit;
                offer.read_into(&mut storage, self)?;
                Change::Updated(commit)
            }
            _ => return Err(invalid()),
        };
        let output = consume(change, rx)?;
        if let Change::Updated(c) = change {
            self.control
                .send(&mut self.meta, ACK, &c.serial.to_le_bytes())?;
        }
        self.failed = false;
        Ok(output)
    }
}
