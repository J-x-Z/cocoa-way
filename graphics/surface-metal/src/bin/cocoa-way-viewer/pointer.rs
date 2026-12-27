//! CWT1 sends a selection, never a position. Winit keeps the cursor local
//! to a window's content view and AppKit moves it independently of Metal.
mod sprite;
use cocoa_way_core::{
    Error, Key,
    cursor::{Binding, Gate, Selection, State, Update},
    transport::Stream,
};
pub use sprite::Picture;
use std::io::{self, BufRead};
use winit::{
    event_loop::ActiveEventLoop,
    window::{CursorIcon, CustomCursor, Window},
};

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid cursor feedback")
}

/// Shared with the input queue so focus changes and serial checks are atomic.
/// One pending event covers all intervening shape changes, including a reset.
#[derive(Default)]
pub struct Feedback {
    gate: Gate,
    cache: sprite::Cache,
    expected: u64,
    pending: bool,
    targeted: u64,
}

impl Feedback {
    pub fn picture(&self) -> Picture {
        match self.gate.state().selection {
            Selection::Surface { surface, .. } => self.cache.lookup(surface, self.expected),
            _ => Picture::Missing,
        }
    }

    pub fn image(&mut self, key: Key, picture: Picture) -> bool {
        let selected = match self.gate.state().selection {
            Selection::Surface { surface, .. } => Some(surface),
            _ => None,
        };
        self.cache.update(key, picture, selected) && !std::mem::replace(&mut self.pending, true)
    }

    pub fn focus(&mut self, key: Option<Key>, serial: u64) -> io::Result<()> {
        self.gate.focus(key, serial).map_err(|_| invalid())?;
        self.expected = 0;
        Ok(())
    }

    pub fn authorize(&mut self, key: Key, serial: u64, active: bool) -> bool {
        self.gate.authorize(key, serial, active).is_ok()
    }

    pub fn apply(&mut self, report: impl Into<Binding>, sent: u64) -> io::Result<bool> {
        let Binding { update, image } = report.into();
        if update.applied > sent {
            return Err(invalid());
        }
        let previous = self.gate.state();
        match self.gate.apply(update, sent) {
            Ok(()) => {}
            Err(Error::Stale) => return Ok(false),
            Err(_) => return Err(invalid()),
        }
        if update.state.target.is_some() {
            self.targeted = self.targeted.saturating_add(1);
        }
        let changed = previous != self.gate.state() || self.expected != image;
        self.expected = image;
        Ok(changed && !std::mem::replace(&mut self.pending, true))
    }

    pub fn take(&mut self) -> State {
        self.pending = false;
        self.gate.state()
    }

    pub fn targeted(&self) -> u64 {
        self.targeted
    }

    pub fn disconnected(&mut self) -> bool {
        let reset = self.gate.state() != State::default();
        self.gate = Gate::default();
        self.expected = 0;
        self.cache = sprite::Cache::default();
        reset && !std::mem::replace(&mut self.pending, true)
    }
}

/// Only an EOF between packets is an orderly close. CWT1 has no cursor FIN.
pub fn next(
    lane: &mut Stream,
    reader: &mut impl BufRead,
    images: bool,
) -> io::Result<Option<Binding>> {
    if reader.fill_buf()?.is_empty() {
        return Ok(None);
    }
    let mut body = [0; 56];
    let msg = lane.receive(reader, &mut body)?;
    let report = match (images, msg.kind, msg.length) {
        (true, 2, 56) => Binding::decode(&body),
        (false, 1, 48) => Update::decode(body[..48].try_into().unwrap()).map(Binding::from),
        _ => return Err(invalid()),
    };
    report.map(Some).map_err(|_| invalid())
}

fn icon(selection: Selection) -> Option<CursorIcon> {
    use CursorIcon::*;
    // wp_cursor_shape_device_v1.shape is one-based, not a Rust enum ABI.
    const ICONS: [CursorIcon; 34] = [
        Default,
        ContextMenu,
        Help,
        Pointer,
        Progress,
        Wait,
        Cell,
        Crosshair,
        Text,
        VerticalText,
        Alias,
        Copy,
        Move,
        NoDrop,
        NotAllowed,
        Grab,
        Grabbing,
        EResize,
        NResize,
        NeResize,
        NwResize,
        SResize,
        SeResize,
        SwResize,
        WResize,
        EwResize,
        NsResize,
        NeswResize,
        NwseResize,
        ColResize,
        RowResize,
        AllScroll,
        ZoomIn,
        ZoomOut,
    ];
    match selection {
        Selection::Hidden => None,
        Selection::Named(n @ 1..=34) => Some(ICONS[n as usize - 1]),
        // A cursor surface reference alone conveys neither pixels nor a
        // trusted native image. Keep the pointer visible until we have both.
        _ => Some(Default),
    }
}

#[derive(Default)]
pub enum Bitmap {
    #[default]
    Fallback,
    Detached,
    Native(u64, (i32, i32), CustomCursor),
}

impl Bitmap {
    pub fn resolve(el: &ActiveEventLoop, selection: Selection, picture: &Picture) -> Self {
        if let Selection::Surface { hotspot, .. } = selection {
            match picture {
                Picture::Ready(image) => {
                    if let Some(src) = image.source(hotspot) {
                        return Self::Native(image.serial, hotspot, el.create_custom_cursor(src));
                    }
                }
                Picture::Detached(_) => return Self::Detached,
                Picture::Missing => {}
            }
        }
        Self::Fallback
    }
}

#[derive(PartialEq)]
enum Shape {
    Builtin(CursorIcon),
    Custom(u64, (i32, i32)),
    Hidden,
}

pub struct Local(Shape);
impl Default for Local {
    fn default() -> Self {
        Self(Shape::Builtin(CursorIcon::Default))
    }
}

impl Local {
    pub fn reset(&mut self, window: &Window) {
        self.set(window, Selection::Default, &Bitmap::Fallback);
    }

    pub fn set(&mut self, window: &Window, selection: Selection, bitmap: &Bitmap) {
        let next = match (selection, bitmap) {
            (Selection::Surface { .. }, Bitmap::Native(serial, hot, _)) => {
                Shape::Custom(*serial, *hot)
            }
            (Selection::Surface { .. }, Bitmap::Detached) => Shape::Hidden,
            _ => icon(selection).map_or(Shape::Hidden, Shape::Builtin),
        };
        if next == self.0 {
            return;
        }
        match (&next, bitmap) {
            (Shape::Builtin(shape), _) => window.set_cursor(*shape),
            (Shape::Custom(..), Bitmap::Native(_, _, custom)) => window.set_cursor(custom.clone()),
            _ => {}
        }
        if (next == Shape::Hidden) != (self.0 == Shape::Hidden) {
            window.set_cursor_visible(next != Shape::Hidden);
        }
        self.0 = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cocoa_way_core::{
        cursor::Lock,
        transport::{Hello, LIVE, Lane},
    };

    fn focus(key: Key, applied: u64) -> Update {
        Update {
            applied,
            state: State {
                target: Some(key),
                selection: Selection::Hidden,
                lock: Lock::Free,
            },
        }
    }

    #[test]
    fn single_wake_reads_latest_shape_and_discards_old_focus() {
        let mut feed = Feedback::default();
        let a = Key::new(9, 1).unwrap();
        let b = Key::new(9, 2).unwrap();
        feed.focus(Some(a), 2).unwrap();
        assert!(feed.apply(focus(a, 2), 2).unwrap());
        let mut next = focus(a, 2);
        next.state.selection = Selection::Named(9);
        assert!(!feed.apply(next, 2).unwrap());
        assert_eq!(feed.take(), next.state);
        assert!(!feed.apply(next, 2).unwrap());
        assert!(feed.apply(focus(a, 2), 2).unwrap());
        feed.focus(None, 3).unwrap();
        feed.focus(Some(a), 4).unwrap();
        assert!(!feed.apply(focus(a, 2), 4).unwrap());
        assert_eq!(feed.take(), State::default());
        feed.focus(Some(b), 5).unwrap();
        assert!(!feed.apply(focus(a, 5), 5).unwrap());
        assert!(feed.apply(focus(b, 6), 5).is_err());
        let mut lock = focus(b, 5);
        lock.state.lock = Lock::Active;
        assert!(feed.apply(lock, 5).is_err());
        assert!(feed.apply(focus(b, 5), 5).unwrap());
        assert!(!feed.disconnected());
        assert_eq!(feed.take(), State::default());
        assert!(!feed.disconnected());
    }

    #[test]
    fn native_shape_order_and_unmapped_surface_fallback() {
        assert_eq!(icon(Selection::Hidden), None);
        assert_eq!(icon(Selection::Named(4)), Some(CursorIcon::Pointer));
        assert_eq!(icon(Selection::Named(9)), Some(CursorIcon::Text));
        assert_eq!(icon(Selection::Named(34)), Some(CursorIcon::ZoomOut));
        let surface = Key::new(123, 1).unwrap();
        assert_eq!(
            icon(Selection::Surface {
                surface,
                hotspot: (-2, 4)
            }),
            Some(CursorIcon::Default)
        );
    }

    #[test]
    fn reused_gtk_cursor_never_combines_new_hotspot_and_old_pixels() {
        let mut feed = Feedback::default();
        let a = Key::new(17, 3).unwrap();
        let b = Key::new(22, 4).unwrap();
        let surface = Key::new(13, 2).unwrap();
        let report = |target, applied, image, hotspot| Binding {
            update: Update {
                applied,
                state: State {
                    target: Some(target),
                    selection: Selection::Surface { surface, hotspot },
                    ..State::default()
                },
            },
            image,
        };
        let pixels = |serial| {
            Picture::Ready(std::sync::Arc::new(sprite::Sprite {
                serial,
                size: cocoa_way_core::Size { w: 1, h: 1 },
                rgba: vec![0, 0, 0, 255],
            }))
        };
        feed.focus(Some(a), 1).unwrap();
        feed.image(surface, pixels(9));
        assert!(feed.apply(report(a, 3, 9, (1, 3)), 3).unwrap());
        feed.take();
        assert!(matches!(feed.picture(), Picture::Ready(p) if p.serial == 9));
        feed.focus(Some(b), 4).unwrap();
        assert!(feed.apply(report(b, 6, 11, (5, 7)), 6).unwrap());
        feed.take();
        assert!(matches!(feed.picture(), Picture::Missing));
        assert!(feed.image(surface, pixels(11)));
        feed.take();
        assert!(matches!(feed.picture(), Picture::Ready(p) if p.serial == 11));
        // Pixels may also lead a later animation tick with the same hotspot.
        assert!(feed.image(surface, pixels(12)));
        feed.take();
        assert!(matches!(feed.picture(), Picture::Missing));
        assert!(feed.apply(report(b, 6, 12, (5, 7)), 6).unwrap());
        assert!(matches!(feed.picture(), Picture::Ready(p) if p.serial == 12));
    }

    #[test]
    fn a_truncated_cursor_is_not_a_clean_shutdown() {
        let h = Hello {
            session: 7,
            lanes: LIVE | Lane::Cursor.bit(),
            required: LIVE,
            max_chunk: 65536,
        };
        let bind = || h.agree(h).unwrap().bind(Lane::Cursor).unwrap();
        let mut bytes = Vec::new();
        let sample = focus(Key::new(5, 1).unwrap(), 1);
        bind()
            .send(&mut bytes, 1, &sample.encode().unwrap())
            .unwrap();
        for end in 1..bytes.len() {
            assert!(next(&mut bind(), &mut &bytes[..end], false).is_err());
        }
        let mut rx = bind();
        let mut buf = &bytes[..];
        assert_eq!(next(&mut rx, &mut buf, false).unwrap(), Some(sample.into()));
        assert_eq!(next(&mut rx, &mut buf, false).unwrap(), None);
        assert!(next(&mut rx, &mut &bytes[..], false).is_err());
        assert!(next(&mut bind(), &mut &bytes[..], true).is_err());
    }
}
