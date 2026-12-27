//! The compositor owns physical position and may decline any lock request.
//! Only state transitions travel back; never wait for pixels or cursor credit.
use super::{Port, invalid};
use cocoa_way_core::{
    Key,
    cursor::{Binding, Lock, Selection, State, Update},
    transport::{Lane, Link},
};
use cocoa_wayland_lite::{Cursor, Provider};
use std::{
    io,
    sync::mpsc::{SyncSender, sync_channel},
    thread::{Builder, JoinHandle},
};

pub struct Feedback {
    last: (State, u64),
    reports: SyncSender<Binding>,
    worker: JoinHandle<io::Result<()>>,
}

impl Feedback {
    pub fn start(link: Link, mut port: Port, provider: &mut Provider) -> io::Result<Self> {
        let mut lane = link
            .bind(Lane::Cursor)
            .map_err(|_| invalid("missing cursor lane"))?;
        provider.enable_relative_pointer()?;
        provider.enable_pointer_constraints()?;
        provider.enable_cursor_shape()?;
        let (reports, pending) = sync_channel::<Binding>(16);
        let worker = Builder::new().name("cw-cursor".into()).spawn(move || {
            for report in pending {
                if link.cursor_images() {
                    let bytes = report
                        .encode()
                        .map_err(|_| invalid("invalid cursor binding"))?;
                    lane.send(&mut port, 2, &bytes)?;
                } else {
                    let bytes = report
                        .update
                        .encode()
                        .map_err(|_| invalid("invalid cursor state"))?;
                    lane.send(&mut port, 1, &bytes)?;
                }
            }
            Ok(())
        })?;
        Ok(Self {
            last: (State::default(), 0),
            reports,
            worker,
        })
    }

    pub fn observe(
        &mut self,
        provider: &Provider,
        applied: u64,
        version: impl FnOnce(Key) -> u64,
    ) -> io::Result<()> {
        let state = if let Some(key) = provider.pointer_target() {
            let lock = if provider.locked_pointer() == Some(key) {
                Lock::Active
            } else if provider.pointer_lock_requested() == Some(key) {
                Lock::Requested
            } else {
                Lock::Free
            };
            let selection = match provider.cursor() {
                Cursor::Default => Selection::Default,
                Cursor::Hidden => Selection::Hidden,
                Cursor::Named(n) => Selection::Named(n),
                Cursor::Surface { key, hotspot } => Selection::Surface {
                    surface: key,
                    hotspot,
                },
            };
            State {
                target: Some(key),
                selection,
                lock,
            }
        } else {
            State::default()
        };
        let image = match state.selection {
            Selection::Surface { surface, .. } => version(surface),
            _ => 0,
        };
        if (state, image) != self.last {
            let update = Update { state, applied };
            self.reports
                .try_send(Binding { update, image })
                .map_err(|_| io::Error::other("cursor channel stalled or closed"))?;
            self.last = (state, image);
        }
        Ok(())
    }

    pub fn finish(self) -> io::Result<()> {
        drop(self.reports);
        self.worker
            .join()
            .map_err(|_| io::Error::other("cursor worker failed"))?
    }
}
