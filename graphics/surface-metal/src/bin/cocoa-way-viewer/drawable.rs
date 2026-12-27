//! A single sleeping worker per visible viewer. Never wait for an available
//! drawable on AppKit; only wake it when there is a new image to draw.
use crate::display_link::NativeFrameSource;
use objc2::{
    rc::{Retained, autoreleasepool},
    runtime::ProtocolObject,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use std::{
    io,
    sync::{
        Arc,
        mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
    },
    thread,
};
use winit::window::Window;

pub type Drawable = Retained<ProtocolObject<dyn CAMetalDrawable>>;

// Only nextDrawable is invoked on the worker. The layer is configured before
// launch. Explicit size and scale changes wait for the outstanding reply.
struct Pool(Retained<CAMetalLayer>);
// SAFETY: the layer stays retained, no view access, and exactly one consumer
// borrows the drawable pool. No layer mutation is exposed through this type.
unsafe impl Send for Pool {}

pub struct Acquired(Drawable);
// SAFETY: the worker transfers exclusive use of the retained Metal drawable
// to the render thread. It does not access it again.
unsafe impl Send for Acquired {}

impl Pool {
    fn acquire(&self) -> Option<Acquired> {
        // SAFETY: the device, format, dimensions, and timeout policy are set.
        autoreleasepool(|_| unsafe { self.0.nextDrawable().map(Acquired) })
    }
}

pub struct Worker<T> {
    wake: SyncSender<()>,
    reply: Receiver<T>,
    pending: bool,
}

impl<T: Send + 'static> Worker<T> {
    fn new(
        get: impl Fn() -> T + Send + 'static,
        redraw: impl Fn() + Send + 'static,
    ) -> io::Result<Self> {
        let (wake, requests) = sync_channel(1);
        let (ready, reply) = sync_channel(1);
        thread::Builder::new()
            .name("viewer-drawable".into())
            .spawn(move || {
                while requests.recv().is_ok() {
                    // If acquisition panics, wake AppKit to observe the
                    // disconnected channel and take the fallback path.
                    let Ok(value) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&get))
                    else {
                        drop(ready);
                        redraw();
                        return;
                    };
                    if ready.try_send(value).is_err() {
                        break;
                    }
                    redraw();
                }
            })?;
        Ok(Self {
            wake,
            reply,
            pending: false,
        })
    }

    fn request(&mut self) {
        if !self.pending {
            self.pending = true;
            // Capacity one and no outstanding request. On worker failure a
            // redraw is already scheduled to drain the disconnected reply.
            let _ = self.wake.try_send(());
        }
    }

    fn take(&mut self) -> io::Result<Option<T>> {
        match self.reply.try_recv() {
            Ok(value) => {
                self.pending = false;
                Ok(Some(value))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(io::Error::other("drawable worker exited")),
        }
    }
}

pub enum Source {
    Link(NativeFrameSource),
    Demand(Worker<Option<Acquired>>),
}

impl Source {
    pub fn new(
        layer: &Retained<CAMetalLayer>,
        window: &Arc<Window>,
        demand: bool,
    ) -> io::Result<Self> {
        if demand {
            let pool = Pool(layer.clone());
            let weak = Arc::downgrade(window);
            let worker = Worker::new(
                move || pool.acquire(),
                move || {
                    if let Some(window) = weak.upgrade() {
                        window.request_redraw();
                    }
                },
            )?;
            Ok(Self::Demand(worker))
        } else {
            NativeFrameSource::on_demand(layer, window.clone())
                .map_err(io::Error::other)?
                .map(Self::Link)
                .ok_or_else(|| {
                    io::Error::other("this viewer requires CAMetalDisplayLink (macOS 14+)")
                })
        }
    }

    pub fn pending(&self) -> bool {
        matches!(self, Self::Demand(w) if w.pending)
    }

    pub fn request_frame(&mut self) {
        match self {
            Self::Demand(worker) => worker.request(),
            Self::Link(link) => link.request_frame(),
        }
    }

    pub fn take_drawable(&mut self) -> io::Result<Option<Drawable>> {
        match self {
            Self::Demand(worker) => match worker.take()? {
                Some(Some(d)) => Ok(Some(d.0)),
                Some(None) => Err(io::Error::other("drawable pool unavailable")),
                None => Ok(None),
            },
            Self::Link(link) => Ok(link.take_drawable()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::mpsc::{RecvTimeoutError, channel},
        time::Duration,
    };

    const LIMIT: Duration = Duration::from_secs(2);

    #[test]
    fn duplicate_requests_coalesce_until_the_view_consumes_a_reply() {
        let (permit, gate) = channel();
        let (started, requests) = channel();
        let (redraw, wakes) = channel();
        let mut worker = Worker::new(
            move || {
                started.send(()).unwrap();
                gate.recv_timeout(LIMIT).unwrap()
            },
            move || redraw.send(()).unwrap(),
        )
        .unwrap();
        assert!(matches!(requests.try_recv(), Err(TryRecvError::Empty)));
        for i in 0..3 {
            worker.request();
            requests.recv_timeout(LIMIT).unwrap();
            assert_eq!(worker.take().unwrap(), None);
            for _ in 0..512 {
                worker.request();
            }
            permit.send(i).unwrap();
            wakes.recv_timeout(LIMIT).unwrap();
            worker.request();
            assert_eq!(worker.take().unwrap(), Some(i));
            assert!(!worker.pending);
            assert!(matches!(requests.try_recv(), Err(TryRecvError::Empty)));
        }
        drop(worker);
        assert_eq!(
            wakes.recv_timeout(LIMIT),
            Err(RecvTimeoutError::Disconnected)
        );
    }

    #[test]
    fn failed_acquisition_wakes_the_consumer_to_switch_source() {
        let (redraw, events) = channel();
        let mut worker = Worker::<()>::new(
            || panic!("acquisition failed"),
            move || redraw.send(()).unwrap(),
        )
        .unwrap();
        worker.request();
        events.recv_timeout(LIMIT).unwrap();
        assert!(worker.take().is_err());
    }

    #[test]
    fn closing_during_acquisition_does_not_wait_or_redraw() {
        let (started, acquiring) = channel();
        let (release, gate) = channel();
        let (redraw, events) = channel();
        let mut worker = Worker::new(
            move || {
                started.send(()).unwrap();
                gate.recv_timeout(LIMIT).unwrap()
            },
            move || redraw.send(()).unwrap(),
        )
        .unwrap();
        worker.request();
        acquiring.recv_timeout(LIMIT).unwrap();
        drop(worker);
        release.send(()).unwrap();
        assert_eq!(
            events.recv_timeout(LIMIT),
            Err(RecvTimeoutError::Disconnected)
        );
    }
}
