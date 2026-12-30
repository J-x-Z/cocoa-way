//! Explicit clipboard exchange. Never poll the pasteboard or accept guest-initiated
//! updates. AppKit objects stay on the event thread, port I/O stays off it.
use crate::png_clip;
use crate::{
    Notice,
    door::{Proxy, Sender},
};
use cocoa_way_core::{
    Key,
    clipboard::{Channel, Focus, LIMIT, Reply, Request, valid, valid_png},
    transport::Link,
};
use objc2::rc::Retained;
use objc2_app_kit::{
    NSPasteboard, NSPasteboardContentsOptions, NSPasteboardTypePNG, NSPasteboardTypeString,
};
use objc2_foundation::{NSData, NSString};
use std::{
    io,
    os::unix::net::UnixStream,
    sync::mpsc::{SyncSender, sync_channel},
    thread,
    time::{Duration, Instant},
};

const GUEST: &str = "A: \u{4f60}\u{597d}\nGuest";
const HOST: &str = "B: \u{4e16}\u{754c}\nMac";
const GUIDE: &str = "Cocoa-Way | Cmd+Shift+V to Linux | Cmd+Shift+C to Mac";
const IMAGE_GUIDE: &str = "Cocoa-Way | Cmd+Shift+C/V text | +Option PNG";
const DECLINED: &str = "Cocoa-Way | Clipboard not transferred";
const WAIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Format {
    Text,
    Png,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Direction {
    ToMac,
    ToLinux,
}

enum Board {
    System,
    Fixture(Retained<NSPasteboard>),
}

impl Board {
    fn get(&self) -> Retained<NSPasteboard> {
        match self {
            Self::Fixture(board) => board.clone(),
            Self::System => unsafe { NSPasteboard::generalPasteboard() },
        }
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        if let Self::Fixture(board) = self {
            // SAFETY: release only the private name allocated for this run.
            unsafe {
                let _: () = objc2::msg_send![&**board, releaseGlobally];
            }
        }
    }
}

fn install(board: &NSPasteboard, count: isize, text: &str) -> bool {
    if !valid(text) {
        return false;
    }
    let string = NSString::from_str(text);
    unsafe {
        if board.changeCount() != count {
            return false;
        }
        board.prepareForNewContentsWithOptions(
            NSPasteboardContentsOptions::NSPasteboardContentsCurrentHostOnly,
        );
        board.setString_forType(&string, NSPasteboardTypeString)
    }
}

fn read(board: &NSPasteboard, count: isize) -> Option<String> {
    let s = unsafe { board.stringForType(NSPasteboardTypeString) }?;
    if s.len_utf16() > LIMIT || s.len() > LIMIT {
        return None;
    }
    let value = s.to_string();
    (valid(&value) && unsafe { board.changeCount() } == count).then_some(value)
}

fn install_png(board: &NSPasteboard, count: isize, bytes: &[u8]) -> bool {
    if !valid_png(bytes) {
        return false;
    }
    let data = NSData::with_bytes(bytes);
    unsafe {
        if board.changeCount() != count {
            return false;
        }
        board.prepareForNewContentsWithOptions(
            NSPasteboardContentsOptions::NSPasteboardContentsCurrentHostOnly,
        );
        board.setData_forType(Some(&data), NSPasteboardTypePNG)
    }
}

fn read_png(board: &NSPasteboard, count: isize) -> Option<Vec<u8>> {
    let data = unsafe { board.dataForType(NSPasteboardTypePNG) }?;
    let bytes = data.bytes();
    (valid_png(bytes) && unsafe { board.changeCount() } == count).then(|| bytes.to_vec())
}

fn transfer(
    channel: &mut Channel<UnixStream>,
    focus: Focus,
    request: Request,
) -> io::Result<Reply> {
    // Decode both directions before crossing the boundary. Invalid formats
    // decline this operation without tearing down a healthy text channel.
    let request = match request {
        Request::OfferPng(bytes) => match png_clip::normalize(&bytes) {
            Some(clean) => Request::OfferPng(clean),
            None => return Ok(Reply::Unavailable),
        },
        other => other,
    };
    Ok(match channel.request(focus, request)? {
        Reply::Png(bytes) => png_clip::normalize(&bytes).map_or(Reply::Unavailable, Reply::Png),
        other => other,
    })
}

struct Pending {
    focus: Focus,
    direction: Direction,
    format: Format,
    count: isize,
    deadline: Instant,
}

pub struct Exchange {
    tx: SyncSender<(Focus, Request)>,
    shutdown: UnixStream,
    pending: Option<Pending>,
    board: Board,
    pub png: bool,
    pub title: &'static str,
}

impl Drop for Exchange {
    fn drop(&mut self) {
        // The timeout covers the whole operation, not each 64 KiB read.
        let _ = self.shutdown.shutdown(std::net::Shutdown::Both);
    }
}

impl Exchange {
    pub fn new(link: Link, port: UnixStream, proxy: Proxy, fixture: bool) -> io::Result<Self> {
        port.set_read_timeout(Some(WAIT))?;
        let shutdown = port.try_clone()?;
        let mut channel = Channel::new(link, port)?;
        let (tx, rx) = sync_channel(1);
        thread::Builder::new()
            .name("cw-clipboard".into())
            .spawn(move || {
                for (focus, request) in rx {
                    let answer = transfer(&mut channel, focus, request);
                    let stop = answer.is_err();
                    if proxy.send_event(Notice::Clipboard(answer.ok())).is_err() || stop {
                        break;
                    }
                }
            })?;
        let board = if fixture {
            Board::Fixture(unsafe { NSPasteboard::pasteboardWithUniqueName() })
        } else {
            Board::System
        };
        Ok(Self {
            tx,
            shutdown,
            pending: None,
            board,
            png: link.clipboard_png(),
            title: if link.clipboard_png() {
                IMAGE_GUIDE
            } else {
                GUIDE
            },
        })
    }

    pub fn supports(&self, format: Format) -> bool {
        format == Format::Text || self.png
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.pending.as_ref().map(|p| p.deadline)
    }

    pub fn begin_fixture(&mut self, input: &Sender, key: Key, direction: Direction) -> bool {
        matches!(self.board, Board::Fixture(_))
            && self.begin(
                input,
                key,
                direction,
                if self.png { Format::Png } else { Format::Text },
            )
    }

    pub fn begin(
        &mut self,
        input: &Sender,
        key: Key,
        direction: Direction,
        format: Format,
    ) -> bool {
        if self.pending.is_some() || !self.supports(format) {
            return false;
        }
        self.title = DECLINED;
        let Some(focus) = input.text_target(key) else {
            return false;
        };
        let board = self.board.get();
        let mut count = unsafe { board.changeCount() };
        if let (Direction::ToLinux, Board::Fixture(_)) = (direction, &self.board) {
            let installed = match format {
                Format::Text => install(&board, count, HOST),
                Format::Png => install_png(&board, count, &png_clip::fixture(54321)),
            };
            if !installed {
                return false;
            }
            count = unsafe { board.changeCount() };
        }
        let request = match (direction, format) {
            (Direction::ToMac, Format::Text) => Request::Fetch,
            (Direction::ToMac, Format::Png) => Request::FetchPng,
            (Direction::ToLinux, Format::Png) => {
                let Some(bytes) = read_png(&board, count) else {
                    return false;
                };
                Request::OfferPng(bytes)
            }
            (Direction::ToLinux, Format::Text) => {
                let Some(text) = read(&board, count) else {
                    return false;
                };
                Request::Offer(text)
            }
        };
        if self.tx.try_send((focus, request)).is_err() {
            return false;
        }
        self.pending = Some(Pending {
            focus,
            count,
            direction,
            format,
            deadline: Instant::now() + WAIT,
        });
        self.title = "Cocoa-Way | Transferring clipboard";
        true
    }

    pub fn finish(
        &mut self,
        input: &Sender,
        active: Option<Key>,
        reply: Option<Reply>,
    ) -> Option<(Direction, Format)> {
        self.title = DECLINED;
        let p = self.pending.take()?;
        if Instant::now() >= p.deadline || input.text_target(active?) != Some(p.focus) {
            return None;
        }
        match (p.direction, p.format, reply?) {
            (Direction::ToMac, Format::Png, Reply::Png(bytes)) => {
                let board = self.board.get();
                if !install_png(&board, p.count, &bytes) {
                    return None;
                }
                if matches!(self.board, Board::Fixture(_))
                    && !png_clip::matches_fixture(
                        &read_png(&board, unsafe { board.changeCount() })?,
                        12345,
                    )
                {
                    return None;
                }
                self.title = "Cocoa-Way | PNG copied to Mac";
            }
            (Direction::ToMac, Format::Text, Reply::Text(text)) => {
                let board = self.board.get();
                if !install(&board, p.count, &text) {
                    return None;
                }
                if matches!(self.board, Board::Fixture(_))
                    && read(&board, unsafe { board.changeCount() }).as_deref() != Some(GUEST)
                {
                    return None;
                }
                self.title = "Cocoa-Way | Text copied to Mac";
            }
            (Direction::ToLinux, format, Reply::Accepted) => {
                self.title = match format {
                    Format::Text => "Cocoa-Way | Text available in Linux",
                    Format::Png => "Cocoa-Way | PNG available in Linux",
                };
            }
            _ => return None,
        }
        Some((p.direction, p.format))
    }

    pub fn reset_title(&mut self) {
        if self.pending.is_none() {
            self.title = if self.png { IMAGE_GUIDE } else { GUIDE };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "uses only a uniquely named macOS pasteboard"]
    fn slow_reply_never_replaces_newer_local_text() {
        objc2::rc::autoreleasepool(|_| unsafe {
            let private = Board::Fixture(NSPasteboard::pasteboardWithUniqueName());
            let b = private.get();
            let old = b.changeCount();
            assert!(install(&b, old, HOST));
            assert!(!install(&b, old, GUEST));
            assert!(!install_png(&b, old, &png_clip::fixture(12345)));
            assert!(!install_png(&b, b.changeCount(), b"not a PNG"));
            assert!(!install(&b, b.changeCount(), &"x".repeat(LIMIT + 1)));
            assert_eq!(read(&b, b.changeCount()).as_deref(), Some(HOST));

            let text_generation = b.changeCount();
            let image = png_clip::normalize(&png_clip::fixture(12345)).unwrap();
            assert!(install_png(&b, text_generation, &image));
            assert!(!install(&b, text_generation, GUEST));
            let png = read_png(&b, b.changeCount()).unwrap();
            assert!(png_clip::matches_fixture(&png, 12345));
        });
    }
}
