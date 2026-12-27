//! Optional CWT1 cursor lane, kind 1. The host owns position and authorization.
//! A surface reference is not a native image handle. It can only select pixels
//! admitted for the current session and the indicated incarnation.
use crate::{Error, Key, Result};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    #[default]
    Default,
    Hidden,
    Named(u32),
    Surface {
        surface: Key,
        hotspot: (i32, i32),
    },
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Lock {
    #[default]
    Free,
    Requested,
    Active,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct State {
    pub target: Option<Key>,
    pub selection: Selection,
    pub lock: Lock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Update {
    pub state: State,
    /// Most recent input serial applied in the guest, not a time stamp.
    pub applied: u64,
}

fn put(key: Key, bytes: &mut [u8]) -> Result<()> {
    Key::new(key.id, key.generation)?;
    bytes[..8].copy_from_slice(&key.id.to_le_bytes());
    bytes[8..12].copy_from_slice(&key.generation.to_le_bytes());
    Ok(())
}

fn get(bytes: &[u8]) -> Key {
    Key {
        id: u64::from_le_bytes(bytes[..8].try_into().unwrap()),
        generation: u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
    }
}

impl Update {
    pub fn encode(&self) -> Result<[u8; 48]> {
        let mut b = [0; 48];
        b[40..].copy_from_slice(&self.applied.to_le_bytes());
        let Some(key) = self.state.target else {
            if self.state != State::default() {
                return Err(Error::Invalid);
            }
            return Ok(b);
        };
        if self.applied == 0 {
            return Err(Error::Invalid);
        }
        put(key, &mut b)?;
        b[13] = self.state.lock as u8;
        b[12] = match self.state.selection {
            Selection::Default => 0,
            Selection::Hidden => 1,
            Selection::Named(n @ 1..=34) => {
                b[28..32].copy_from_slice(&n.to_le_bytes());
                2
            }
            Selection::Surface {
                surface,
                hotspot: (x, y),
            } if key.id != surface.id => {
                put(surface, &mut b[16..28])?;
                b[32..36].copy_from_slice(&x.to_le_bytes());
                b[36..40].copy_from_slice(&y.to_le_bytes());
                3
            }
            _ => return Err(Error::Invalid),
        };
        Ok(b)
    }

    pub fn decode(b: &[u8; 48]) -> Result<Self> {
        let target = (b[..12] != [0; 12]).then(|| get(b));
        let lock = match b[13] {
            0 => Lock::Free,
            1 => Lock::Requested,
            2 => Lock::Active,
            _ => return Err(Error::Invalid),
        };
        let selection = match b[12] {
            0 => Selection::Default,
            1 => Selection::Hidden,
            2 => Selection::Named(u32::from_le_bytes(b[28..32].try_into().unwrap())),
            3 => Selection::Surface {
                surface: get(&b[16..28]),
                hotspot: (
                    i32::from_le_bytes(b[32..36].try_into().unwrap()),
                    i32::from_le_bytes(b[36..40].try_into().unwrap()),
                ),
            },
            _ => return Err(Error::Invalid),
        };
        let update = Self {
            state: State {
                target,
                selection,
                lock,
            },
            applied: u64::from_le_bytes(b[40..].try_into().unwrap()),
        };
        // Also reject nonzero reserved and unused fields.
        if update.encode()? != *b {
            return Err(Error::Invalid);
        }
        Ok(update)
    }
}

/// Cursor lane kind 2, only with CURSOR_IMAGES. A surface key alone is
/// insufficient: toolkits reuse the same wl_surface for different pointers.
/// The suffix is the exact SurfaceCommitV1 serial, never an input serial.
/// Zero means no committed bitmap, or no surface selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub update: Update,
    pub image: u64,
}

impl From<Update> for Binding {
    fn from(update: Update) -> Self {
        Self { update, image: 0 }
    }
}

impl Binding {
    pub fn encode(&self) -> Result<[u8; 56]> {
        if self.image != 0 && !matches!(self.update.state.selection, Selection::Surface { .. }) {
            return Err(Error::Invalid);
        }
        let mut bytes = [0; 56];
        bytes[..48].copy_from_slice(&self.update.encode()?);
        bytes[48..].copy_from_slice(&self.image.to_le_bytes());
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8; 56]) -> Result<Self> {
        let binding = Self {
            update: Update::decode(bytes[..48].try_into().unwrap())?,
            image: u64::from_le_bytes(bytes[48..].try_into().unwrap()),
        };
        if binding.image != 0
            && !matches!(binding.update.state.selection, Selection::Surface { .. })
        {
            return Err(Error::Invalid);
        }
        Ok(binding)
    }
}

/// One per session. A focus change or host-side unlock always wins over a
/// delayed report, including when the same surface immediately regains focus.
#[derive(Default)]
pub struct Gate {
    current: State,
    focus: Option<Key>,
    floor: u64,
    approved: Option<u64>,
}

impl Gate {
    pub fn state(&self) -> State {
        self.current
    }

    /// Local focus transition, after submitting the matching input sample.
    pub fn focus(&mut self, target: Option<Key>, serial: u64) -> Result<()> {
        if serial <= self.floor {
            return Err(Error::Stale);
        }
        if let Some(key) = target {
            Key::new(key.id, key.generation)?;
        }
        self.focus = target;
        self.floor = serial;
        self.approved = None;
        self.current = State::default();
        Ok(())
    }

    /// Only call for a host-approved lock edge, never on receipt of a request.
    pub fn authorize(&mut self, key: Key, serial: u64, active: bool) -> Result<()> {
        if self.focus != Some(key) || self.current.target != Some(key) || serial <= self.floor {
            return Err(Error::Stale);
        }
        if active {
            if self.current.lock != Lock::Requested || self.approved.is_some() {
                return Err(Error::Invalid);
            }
            self.approved = Some(serial);
        } else {
            self.approved = None;
            self.current.lock = Lock::Free;
        }
        self.floor = serial;
        Ok(())
    }

    /// Check after decoding the next ordered message. The same serial can
    /// carry several application-driven shape changes without mouse motion.
    pub fn apply(&mut self, update: Update, last_sent: u64) -> Result<()> {
        if update.applied < self.floor
            || update.applied > last_sent
            || (update.state.target.is_some() && update.state.target != self.focus)
        {
            return Err(Error::Stale);
        }
        update.encode()?;
        if update.state.lock == Lock::Active {
            if self.approved.is_none_or(|s| s > update.applied) {
                return Err(Error::Invalid);
            }
        } else {
            self.approved = None;
        }
        self.floor = update.applied;
        self.current = update.state;
        Ok(())
    }
}
