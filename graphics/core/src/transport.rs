//! CWT1 private point-to-point streams. No network listener or credential handling.
//! Bind a separate ordered transport for input and graphics; never share a write lock.
use crate::{Error, Result};
#[cfg(feature = "std")]
use std::io::{self, Read, Write};

mod output;
pub use output::OutputMode;

const MAGIC: [u8; 4] = *b"CWT1";
#[cfg(feature = "std")]
const HEADER: usize = 32;
const VERSION: u16 = 1;
pub const MAX_CHUNK: u32 = 8 << 20;
/// Only for a named-port launch. Do not send a Hello to an unopened device.
pub const DEVICE_READY: &[u8; 11] = b"CWT1_READY\n";
/// Optional gate consumed by the VM worker, never a valid viewer greeting.
pub const START_OFFER: &[u8; 11] = b"CWT1_OFFER\n";
pub const START_UNSUPPORTED: u8 = 2;
/// Private, matched game binaries only. Same lanes as PanelWindow (paired),
/// with an explicit session-owner cancellation on the sequenced input lane.
/// A generic PanelWindow greeting never enables these opcodes.
pub const MANAGED_GAME: &[u8; 11] = b"CWT1_GAPP1\n";
pub const GAME_STOP: u8 = 8; // a WindowRequest::Close payload for the live root
pub const GAME_STOPPED: u8 = 9; // final graphics event count, not app success
/// A named guest opting into versioned cursor bitmaps can receive this
/// extension in its Hello. Old guests must never see the new bit.
pub const DEVICE_ICONS: &[u8; 11] = b"CWT1_ICONS\n";
/// Five named ports; both endpoints explicitly requested clipboard transfers.
pub const DEVICE_TEXT: &[u8; 11] = b"CWT1_TEXT1\n";
/// Order popup roles with the raster stream. The device count is unchanged.
pub const DEVICE_MENUS: &[u8; 11] = b"CWT1_MENUS\n";
pub const DEVICE_MENU_TEXT: &[u8; 11] = b"CWT1_MTEXT\n";
const DEVICE_PNG: &[u8; 11] = b"CWT1_TPNG1\n";
const DEVICE_MENU_PNG: &[u8; 11] = b"CWT1_MPNG1\n";
const DEVICE_PANEL: &[u8; 11] = b"CWT1_PANEL\n";
const DEVICE_PANEL_CLIPBOARD: &[u8; 11] = b"CWT1_CLIP1\n";
const DEVICE_MOTION: &[u8; 11] = b"CWT1_MPAIR\n";
#[cfg(feature = "app-slot")]
pub const CWT1_GAME_SLOT1: &[u8; 11] = b"CWT1_GSLT1\n";

/// The readiness preamble precedes Hello. Keep the same eleven bytes for
/// every dialect so legacy devices never need to parse unknown Hello bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Basic,
    Icons,
    Text,
    Menus,
    MenusText,
    TextPng,
    MenusTextPng,
    Panel,
    /// Panel with a separate, explicitly opted-in text/PNG clipboard lane.
    PanelClipboard,
    PanelMotion,
    ManagedGame,
    /// Same private session controls, with a locally bound staging slot.
    #[cfg(feature = "app-slot")]
    ManagedSlot,
    PanelWindow {
        paired: bool,
    },
    #[cfg(feature = "app-slot")]
    PanelSlot,
    #[cfg(feature = "app-slot")]
    GameSlot,
}

impl Device {
    pub fn greeting(self) -> &'static [u8; 11] {
        match self {
            Self::Basic => DEVICE_READY,
            Self::Icons => DEVICE_ICONS,
            Self::Text => DEVICE_TEXT,
            Self::Menus => DEVICE_MENUS,
            Self::MenusText => DEVICE_MENU_TEXT,
            Self::TextPng => DEVICE_PNG,
            Self::MenusTextPng => DEVICE_MENU_PNG,
            Self::Panel => DEVICE_PANEL,
            Self::PanelClipboard => DEVICE_PANEL_CLIPBOARD,
            Self::PanelMotion => DEVICE_MOTION,
            Self::ManagedGame => MANAGED_GAME,
            #[cfg(feature = "app-slot")]
            Self::ManagedSlot => b"CWT1_GSHM1\n",
            Self::PanelWindow { paired: false } => b"CWT1_WINS1\n",
            Self::PanelWindow { paired: true } => b"CWT1_WMOT1\n",
            #[cfg(feature = "app-slot")]
            Self::PanelSlot => b"CWT1_SLOT1\n",
            #[cfg(feature = "app-slot")]
            Self::GameSlot => CWT1_GAME_SLOT1,
        }
    }

    pub fn parse(bytes: &[u8; 11]) -> Result<Self> {
        [
            Self::Basic,
            Self::Icons,
            Self::Text,
            Self::Menus,
            Self::MenusText,
            Self::TextPng,
            Self::MenusTextPng,
            Self::Panel,
            Self::PanelClipboard,
            Self::PanelMotion,
            Self::ManagedGame,
            #[cfg(feature = "app-slot")]
            Self::ManagedSlot,
            Self::PanelWindow { paired: false },
            Self::PanelWindow { paired: true },
            #[cfg(feature = "app-slot")]
            Self::PanelSlot,
            #[cfg(feature = "app-slot")]
            Self::GameSlot,
        ]
        .into_iter()
        .find(|mode| mode.greeting() == bytes)
        .ok_or(Error::Unsupported)
    }

    pub fn managed_game(self) -> bool {
        match self {
            Self::ManagedGame => true,
            #[cfg(feature = "app-slot")]
            Self::ManagedSlot => true,
            _ => false,
        }
    }

    pub fn text(self) -> bool {
        matches!(self, Self::Text | Self::MenusText) || self.png()
    }

    pub fn png(self) -> bool {
        matches!(
            self,
            Self::TextPng | Self::MenusTextPng | Self::PanelClipboard
        )
    }

    pub fn required(self) -> u16 {
        let icons = Lane::Cursor.bit() | CURSOR_IMAGES;
        let text = Lane::Clipboard.bit() | WINDOW_ACTIONS;
        let menus = POPUPS | WINDOW_ACTIONS;
        match self {
            Self::Basic => 0,
            Self::Icons => icons,
            Self::Text => icons | text,
            Self::Menus => icons | menus,
            Self::MenusText => icons | menus | text,
            Self::TextPng => icons | text | CLIPBOARD_PNG,
            Self::MenusTextPng => icons | menus | text | CLIPBOARD_PNG,
            Self::Panel => icons | menus | OUTPUT_MODE,
            Self::PanelClipboard => Self::Panel.required() | Self::TextPng.required(),
            Self::PanelMotion | Self::PanelWindow { paired: true } | Self::ManagedGame => {
                Self::Panel.required() | RELATIVE_PAIR
            }
            Self::PanelWindow { paired: false } => Self::Panel.required(),
            #[cfg(feature = "app-slot")]
            Self::PanelSlot => Self::Panel.required(),
            #[cfg(feature = "app-slot")]
            Self::GameSlot | Self::ManagedSlot => Self::PanelWindow { paired: true }.required(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Lane {
    Control = 0,
    Input = 1,
    Surface = 2,
    Cursor = 3,
    Resource = 4,
    Audio = 5,
    Clipboard = 6,
    File = 7,
    Diagnostics = 8,
}

impl Lane {
    pub const fn bit(self) -> u16 {
        1 << (self as u8)
    }
    pub const fn cap(self) -> u32 {
        match self {
            Self::Control | Self::Diagnostics => 64 << 10,
            Self::Input => 4096,
            Self::Surface => 4096,
            Self::Cursor => 1 << 20,
            Self::Audio => 256 << 10,
            Self::Clipboard | Self::File | Self::Resource => MAX_CHUNK,
        }
    }
}

pub const LIVE: u16 =
    Lane::Control.bit() | Lane::Input.bit() | Lane::Surface.bit() | Lane::Resource.bit();
/// Negotiated XDG toplevel markers on the ordered Surface lane, not a new FD.
/// Only send this feature bit to matching endpoints: old hellos reject it.
pub const TOPLEVELS: u16 = 1 << 9;
/// Ordered close, resize and negative input replies on the existing input FD.
/// TOPLEVELS alone only promises lifecycle records, not interactive requests.
pub const WINDOW_ACTIONS: u16 = 1 << 10;
pub const CURSOR_IMAGES: u16 = 1 << 11;
pub const POPUPS: u16 = 1 << 12;
pub const CLIPBOARD_PNG: u16 = 1 << 13;
/// A single host-to-guest OUT1 mode after both hellos, before surface traffic.
pub const OUTPUT_MODE: u16 = 1 << 14;
/// Input kind 7 pairs accelerated and unaccelerated deltas during a lock.
pub const RELATIVE_PAIR: u16 = 1 << 15;
pub const SUPPORTED: u16 = ((1 << 9) - 1)
    | TOPLEVELS
    | WINDOW_ACTIONS
    | CURSOR_IMAGES
    | POPUPS
    | CLIPBOARD_PNG
    | OUTPUT_MODE
    | RELATIVE_PAIR;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hello {
    pub session: u64,
    pub lanes: u16,
    pub required: u16,
    pub max_chunk: u32,
}

impl Hello {
    fn validate(self) -> Result<()> {
        let icon_lanes =
            TOPLEVELS | Lane::Cursor.bit() | Lane::Resource.bit() | Lane::Surface.bit();
        let selection = Lane::Clipboard.bit() | WINDOW_ACTIONS;
        let motion = Lane::Cursor.bit() | Lane::Input.bit();
        if self.session == 0
            || (self.lanes & RELATIVE_PAIR != 0 && self.lanes & motion != motion)
            || (self.lanes & OUTPUT_MODE != 0 && self.lanes & TOPLEVELS == 0)
            || (self.lanes & CLIPBOARD_PNG != 0 && self.lanes & selection != selection)
            || (self.lanes & POPUPS != 0 && self.lanes & WINDOW_ACTIONS == 0)
            || (self.lanes & CURSOR_IMAGES != 0 && self.lanes & icon_lanes != icon_lanes)
            || (self.lanes & TOPLEVELS != 0 && self.lanes & Lane::Surface.bit() == 0)
            || (self.lanes & WINDOW_ACTIONS != 0
                && self.lanes & (TOPLEVELS | Lane::Input.bit()) != (TOPLEVELS | Lane::Input.bit()))
            || self.required & !self.lanes != 0
            || self.required & Lane::Control.bit() == 0
            || !(4096..=MAX_CHUNK).contains(&self.max_chunk)
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
    pub fn encode(self) -> Result<[u8; 24]> {
        self.validate()?;
        let mut dst = [0; 24];
        dst[..4].copy_from_slice(&MAGIC);
        dst[4..6].copy_from_slice(&VERSION.to_le_bytes());
        dst[8..16].copy_from_slice(&self.session.to_le_bytes());
        dst[16..18].copy_from_slice(&self.lanes.to_le_bytes());
        dst[18..20].copy_from_slice(&self.required.to_le_bytes());
        dst[20..].copy_from_slice(&self.max_chunk.to_le_bytes());
        Ok(dst)
    }

    pub fn decode(src: &[u8; 24]) -> Result<Self> {
        if src[..4] != MAGIC || src[4..6] != VERSION.to_le_bytes() || src[6..8] != [0, 0] {
            return Err(Error::Unsupported);
        }
        let hello = Self {
            session: u64::from_le_bytes(src[8..16].try_into().unwrap()),
            lanes: u16::from_le_bytes(src[16..18].try_into().unwrap()),
            required: u16::from_le_bytes(src[18..20].try_into().unwrap()),
            max_chunk: u32::from_le_bytes(src[20..24].try_into().unwrap()),
        };
        hello.validate()?;
        Ok(hello)
    }

    pub fn agree(self, peer: Self) -> Result<Link> {
        self.agree_device(peer, Device::Basic)
    }

    /// The named-port greeting selects input opcodes; a bare Hello cannot.
    pub fn agree_device(self, peer: Self, device: Device) -> Result<Link> {
        self.validate()?;
        peer.validate()?;
        if self.session != peer.session {
            return Err(Error::Stale);
        }
        let lanes = self.lanes & peer.lanes;
        if (self.required | peer.required | device.required()) & !lanes != 0 {
            return Err(Error::Unsupported);
        }
        Ok(Link {
            managed_game: device.managed_game(),
            window_state: match device {
                Device::PanelWindow { .. } | Device::ManagedGame => true,
                #[cfg(feature = "app-slot")]
                Device::GameSlot | Device::ManagedSlot => true,
                _ => false,
            },
            session: self.session,
            lanes,
            max_chunk: self.max_chunk.min(peer.max_chunk),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    window_state: bool,
    managed_game: bool,
    session: u64,
    lanes: u16,
    max_chunk: u32,
}

impl Link {
    pub fn managed_game(&self) -> bool {
        self.managed_game
    }
    pub fn window_state(&self) -> bool {
        self.window_state
    }
    pub fn session(&self) -> u64 {
        self.session
    }
    pub fn max_chunk(&self) -> usize {
        self.max_chunk as usize
    }
    pub fn supports(&self, lane: Lane) -> bool {
        self.lanes & lane.bit() != 0
    }
    pub fn toplevels(&self) -> bool {
        self.lanes & TOPLEVELS != 0
    }
    pub fn window_actions(&self) -> bool {
        self.lanes & WINDOW_ACTIONS != 0
    }
    pub fn cursor_images(&self) -> bool {
        self.lanes & CURSOR_IMAGES != 0
    }
    pub fn popups(&self) -> bool {
        self.lanes & POPUPS != 0
    }
    pub fn clipboard_png(&self) -> bool {
        self.lanes & CLIPBOARD_PNG != 0
    }
    pub fn output_mode(&self) -> bool {
        self.lanes & OUTPUT_MODE != 0
    }
    pub fn relative_pair(&self) -> bool {
        self.lanes & RELATIVE_PAIR != 0
    }
    #[cfg(feature = "std")]
    pub fn bind(&self, lane: Lane) -> Result<Stream> {
        if !self.supports(lane) {
            return Err(Error::Unsupported);
        }
        Ok(Stream {
            session: self.session,
            lane,
            limit: lane.cap().min(self.max_chunk),
            failed: false,
            sent: Stats::default(),
            received: Stats::default(),
        })
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub messages: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Message {
    pub serial: u64,
    pub kind: u8,
    pub length: usize,
}

#[cfg(feature = "std")]
pub struct Stream {
    session: u64,
    lane: Lane,
    limit: u32,
    failed: bool,
    sent: Stats,
    received: Stats,
}

#[cfg(feature = "std")]
fn malformed() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid CWT1 packet; reconnect this stream",
    )
}

#[cfg(feature = "std")]
impl Stream {
    pub fn counts(&self) -> (Stats, Stats) {
        (self.sent, self.received)
    }
    pub fn failed(&self) -> bool {
        self.failed
    }
    pub fn send(&mut self, w: &mut impl Write, kind: u8, payload: &[u8]) -> io::Result<u64> {
        if self.failed {
            return Err(malformed());
        }
        if payload.len() > self.limit as usize || kind == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "bad size or message type",
            ));
        }
        let serial = self.sent.messages.checked_add(1).ok_or_else(malformed)?;
        let mut header = [0; HEADER];
        header[..4].copy_from_slice(&MAGIC);
        header[4] = self.lane as u8;
        header[5] = kind;
        header[6..8].copy_from_slice(&VERSION.to_le_bytes());
        header[8..16].copy_from_slice(&self.session.to_le_bytes());
        header[16..24].copy_from_slice(&serial.to_le_bytes());
        header[24..28].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        // Any ambiguous partial I/O retires the connection, never replay input.
        self.failed = true;
        if payload.len() <= 256 {
            let mut contiguous = [0; HEADER + 256];
            contiguous[..HEADER].copy_from_slice(&header);
            contiguous[HEADER..HEADER + payload.len()].copy_from_slice(payload);
            w.write_all(&contiguous[..HEADER + payload.len()])?;
        } else {
            w.write_all(&header)?;
            w.write_all(payload)?;
        }
        w.flush()?;
        self.failed = false;
        self.sent.messages = serial;
        self.sent.bytes = self
            .sent
            .bytes
            .saturating_add((payload.len() + HEADER) as u64);
        Ok(serial)
    }

    /// Read into caller-owned storage. Allocation is independent of untrusted lengths.
    pub fn receive(&mut self, r: &mut impl Read, dst: &mut [u8]) -> io::Result<Message> {
        if self.failed {
            return Err(malformed());
        }
        self.failed = true;
        let mut h = [0; HEADER];
        r.read_exact(&mut h)?;
        let serial = u64::from_le_bytes(h[16..24].try_into().unwrap());
        let length = u32::from_le_bytes(h[24..28].try_into().unwrap());
        if h[..4] != MAGIC
            || h[4] != self.lane as u8
            || h[5] == 0
            || h[6..8] != VERSION.to_le_bytes()
            || h[8..16] != self.session.to_le_bytes()
            || self.received.messages.checked_add(1) != Some(serial)
            || h[28..32] != [0; 4]
            || length > self.limit
            || length as usize > dst.len()
        {
            return Err(malformed());
        }
        let length = length as usize;
        r.read_exact(&mut dst[..length])?;
        self.failed = false;
        self.received.messages = serial;
        self.received.bytes = self.received.bytes.saturating_add((length + HEADER) as u64);
        Ok(Message {
            serial,
            kind: h[5],
            length,
        })
    }
}
