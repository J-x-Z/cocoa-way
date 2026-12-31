//! Layer configuration and rendering live on the AppKit thread. A native tick
//! or one worker supplies the drawable without blocking local input.
use crate::{
    Notice,
    door::{Proxy, Update},
    drawable::{Drawable, Source},
    menu::Menus,
};
use cocoa_way_core::{Key, Size};
use cocoa_way_surface_metal::{MetalReceiver, Presentation, UploadRetry};
use objc2::rc::Retained;
use objc2_app_kit::NSView;
use objc2_foundation::NSSize;
use objc2_metal::{MTLPixelFormat, MTLTexture};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    io::{self, Error},
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{dpi::LogicalSize, event_loop::ActiveEventLoop, window::Window};

// A move between equal-scale screens need not resize the window. Observe
// AppKit's screen handoff, not every coordinate along a live drag.
#[cfg(feature = "display-credit")]
struct ScreenWatch(Retained<objc2_foundation::NSObject>);

#[cfg(feature = "display-credit")]
impl ScreenWatch {
    fn new(view: &NSView, (proxy, key): (&Proxy, Key)) -> Option<Self> {
        let window = view.window()?;
        let proxy = proxy.clone();
        let notify = block2::RcBlock::new(
            move |_: std::ptr::NonNull<objc2_foundation::NSNotification>| {
                let _ = proxy.send_event(Notice::ScreenChanged(key));
            },
        );
        // SAFETY: observe this window only; the callback owns no view or layer.
        let token = unsafe {
            objc2_foundation::NSNotificationCenter::defaultCenter()
                .addObserverForName_object_queue_usingBlock(
                    Some(objc2_app_kit::NSWindowDidChangeScreenNotification),
                    Some(&window),
                    None,
                    &notify,
                )
        };
        Some(Self(token))
    }
}

#[cfg(feature = "display-credit")]
impl Drop for ScreenWatch {
    fn drop(&mut self) {
        // SAFETY: unregister the retained token before View drops its window.
        unsafe { objc2_foundation::NSNotificationCenter::defaultCenter().removeObserver(&self.0) }
    }
}

// The GPU releases its source lease independently. Only small callback
// records are kept here, in submission order, never a drawable or image.
#[cfg(feature = "display-credit")]
struct Sample {
    receipt: Presentation,
    offers: u64,
    limit: Instant,
    learn: bool,
}

#[cfg(feature = "display-credit")]
#[derive(Default)]
struct Admission {
    budget: cocoa_way_kernels::DisplayBudget,
    pending: [Option<Sample>; 2],
    nominal: Option<u64>,
    single: bool,
    #[cfg(feature = "game-slot")]
    shared: bool,
    #[cfg(feature = "game-slot")]
    observed: u64,
    #[cfg(feature = "game-slot")]
    limited: u64,
    #[cfg(feature = "game-slot")]
    last_period: u64,
}

#[cfg(feature = "display-credit")]
impl Admission {
    fn period(window: &Window) -> u64 {
        window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz())
            .and_then(|hz| 1_000_000_000_000u64.checked_div(u64::from(hz)))
            .unwrap_or(0)
    }

    fn change_period(&mut self, period: u64) {
        if self.nominal == Some(period) {
            return;
        }
        self.nominal = Some(period);
        self.reset_policy();
    }

    #[cfg(feature = "game-slot")]
    fn change_source(&mut self, shared: bool) {
        if self.shared != shared {
            self.shared = shared;
            self.reset_policy();
        }
    }

    fn reset_policy(&mut self) {
        self.budget = Default::default();
        self.single = false;
        // Pending receipts belong to the previous screen or source, even
        // if we switch back again before delivery.
        for sample in self.pending.iter_mut().flatten() {
            sample.learn = false;
        }
    }

    fn blocked(&self) -> bool {
        self.single && self.pending[0].is_some()
    }

    fn lost_feedback(&mut self) {
        // Clear the policy without erasing lifetime counters or changing
        // screens in response to a late callback.
        self.budget = Default::default();
        self.single = false;
        self.pending = [None, None];
    }

    fn reset_window(&mut self) {
        self.lost_feedback();
        self.nominal = None;
    }

    fn observe(&mut self, ns: u64, offers: u64) {
        let period = self.nominal.unwrap_or(0);
        #[cfg(feature = "game-slot")]
        {
            self.last_period = period;
            self.observed += 1;
            // The producer already waits for a shared slot. Waiting for
            // scanout as well serializes it behind a second credit. Keep
            // the normal drawable limit and return the slot on GPU finish.
            if self.shared {
                return;
            }
        }
        self.single = self.budget.observe(ns, offers, period) == 1;
        #[cfg(feature = "game-slot")]
        {
            self.limited += u64::from(self.single);
        }
    }

    fn drain(&mut self, now: Instant) {
        while let Some(old) = &self.pending[0] {
            let Some(time) = old.receipt.display_feedback() else {
                if now >= old.limit {
                    self.lost_feedback();
                }
                break;
            };
            let ns = if time.is_finite() && time > 0.0 {
                (time * 1e9) as u64
            } else {
                0
            };
            if old.learn {
                self.observe(ns, old.offers);
            }
            self.pending[0] = self.pending[1].take();
        }
    }

    fn submitted(&mut self, receipt: &Presentation, offers: u64, window: &Window) {
        let now = Instant::now();
        self.drain(now);
        if self.pending[1].is_some() {
            // The OS can recycle a drawable before delivering its notice.
            // Do not extrapolate a cadence across incomplete feedback.
            self.lost_feedback();
        }
        let nominal = *self.nominal.get_or_insert_with(|| Self::period(window));
        let next = usize::from(self.pending[0].is_some());
        self.pending[next] = Some(Sample {
            receipt: receipt.clone(),
            offers,
            limit: now + Duration::from_millis(125),
            learn: nominal != 0,
        });
    }
}

pub struct View {
    link: Source,
    applied: Option<(Size, f64)>,
    skipped: bool,
    transition: Option<(u64, Instant)>,
    scale: f64,
    present_wait: bool,
    // Never hold a source frame, GPU lease or drawable to wait for scanout.
    #[cfg(feature = "display-credit")]
    display: Admission,
    #[cfg(feature = "display-credit")]
    screen: Option<ScreenWatch>,
    strict: bool,
    layer: Retained<CAMetalLayer>,
    gpu: MetalReceiver,
    pub window: Arc<Window>,
    pub size: Size,
    pub menus: Menus,
    // Host presentation epoch, not the guest commit serial. Redrawing the
    // same image after exposure or a geometry change gets a fresh budget.
    pub revision: u64,
    pub received: Option<std::rc::Rc<crate::receipt::Frame>>,
    pending: Option<(Update, UploadRetry)>,
    #[cfg(feature = "late-latch")]
    latch: cocoa_way_surface_metal::FrameLatch<crate::door::FrameBytes>,
    dirty: bool,
    ready: bool,
    retry: Retry,
    occluded: bool,
}

// Retry the retained texture, never the guest input or upload. After a gap
// or on first order, the display can drop two consecutive drawables.
#[derive(Default)]
struct Retry {
    last: Option<u64>,
    due: Option<Instant>,
    settled: Option<u64>,
}

impl Retry {
    fn admit(&mut self, serial: u64, current: u64, eligible: bool) -> bool {
        if !eligible || serial != current || self.settled == Some(serial) {
            return false;
        }
        if self.last == Some(serial) {
            // One recovery deadline; new content need not wait for it.
            self.settled = Some(serial);
            self.due = Some(Instant::now() + Duration::from_millis(125));
            return false;
        }
        self.last = Some(serial);
        self.due = None;
        true
    }
}

impl View {
    pub fn prepare() -> io::Result<MetalReceiver> {
        let mut gpu = MetalReceiver::new()?;
        gpu.prepare_present()?;
        Ok(gpu)
    }

    pub fn sibling(&self) -> io::Result<MetalReceiver> {
        self.gpu.sibling()
    }

    pub fn create(
        el: &ActiveEventLoop,
        logical: Size,
        check: bool,
        fixed_x: Option<f64>,
        drawables: usize,
        demand: bool,
        initial: (MetalReceiver, Option<Window>),
        #[cfg(feature = "game-session")] reveal_first: bool,
        #[cfg(feature = "display-credit")] events: (&Proxy, Key),
    ) -> io::Result<Self> {
        let (gpu, prepared) = initial;
        let fit = (1100. / logical.w as f64)
            .min(760. / logical.h as f64)
            .min(1.);
        let size = LogicalSize::new(
            (logical.w as f64 * fit).max(160.),
            (logical.h as f64 * fit).max(100.),
        );
        let window = Arc::new(match prepared {
            None => Self::hidden(el, check, fixed_x, size)?,
            Some(window) => {
                let _ = window.request_inner_size(size);
                if window.inner_size() == size.to_physical::<u32>(window.scale_factor()) {
                    window
                } else {
                    Self::hidden(el, check, fixed_x, size)?
                }
            }
        });
        let handle = window.window_handle().map_err(Error::other)?;
        let RawWindowHandle::AppKit(mac) = handle.as_raw() else {
            return Err(Error::other("not an AppKit window"));
        };
        // SAFETY: the retained window owns the view. All changes to the view
        // and layer are on the winit main thread while this handle is live.
        let (view, layer) = unsafe {
            let view = &*mac.ns_view.as_ptr().cast::<NSView>();
            let layer = CAMetalLayer::new();
            layer.setDevice(Some(gpu.device()));
            layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
            layer.setPresentsWithTransaction(false);
            layer.setFramebufferOnly(true);
            layer.setDisplaySyncEnabled(true);
            layer.setMaximumDrawableCount(drawables);
            view.setWantsLayer(true);
            view.setLayer(Some(&layer));
            (view, layer)
        };
        let link = Source::new(&layer, &window, demand)?;
        if check {
            let ns = view
                .window()
                .ok_or_else(|| Error::other("missing test window"))?;
            ns.setIgnoresMouseEvents(true);
            // SAFETY: the test window is attached and is not made key.
            unsafe {
                ns.orderFrontRegardless();
            }
        } else {
            window.set_visible(true);
            // A managed launch warms up in the background. Order just the
            // first mapped root above the launcher, without taking activation
            // or changing the window level. Input still requires real focus.
            #[cfg(feature = "game-session")]
            if reveal_first && let Some(ns) = view.window() {
                // SAFETY: attached to the retained window on the AppKit thread.
                unsafe { ns.orderFrontRegardless() };
            }
        }
        #[cfg(feature = "display-credit")]
        let screen = if !check && matches!(link, Source::Demand(_)) {
            ScreenWatch::new(view, events)
        } else {
            None
        };
        let mut out = Self {
            window,
            layer,
            gpu,
            link,
            applied: None,
            skipped: false,
            transition: None,
            scale: 0.,
            present_wait: false,
            #[cfg(feature = "display-credit")]
            display: Admission::default(),
            #[cfg(feature = "display-credit")]
            screen,
            strict: check,
            size: Size { w: 0, h: 0 },
            received: None,
            pending: None,
            #[cfg(feature = "late-latch")]
            latch: Default::default(),
            menus: Menus::default(),
            revision: 0,
            dirty: false,
            ready: false,
            retry: Retry::default(),
            occluded: false,
        };
        out.resize();
        Ok(out)
    }

    pub fn hidden(
        el: &ActiveEventLoop,
        check: bool,
        fixed_x: Option<f64>,
        size: LogicalSize<f64>,
    ) -> io::Result<Window> {
        let mut attrs = Window::default_attributes()
            .with_title(crate::capture::TITLE)
            .with_visible(false)
            .with_active(!check)
            .with_inner_size(size);
        if let Some(x) = fixed_x {
            attrs = attrs.with_position(winit::dpi::LogicalPosition::new(x, 120.0));
        }
        el.create_window(attrs).map_err(Error::other)
    }

    #[cfg(feature = "display-credit")]
    pub fn screen_changed(&mut self) {
        if self.screen.is_none() || self.display.nominal.is_none() {
            return;
        }
        let blocked = self.display.blocked();
        self.display.change_period(Admission::period(&self.window));
        if blocked && !self.display.blocked() && self.dirty {
            self.request();
        }
    }

    pub fn resize(&mut self) -> bool {
        let s = self.window.inner_size();
        let size = Size {
            w: s.width,
            h: s.height,
        };
        let scale = self.window.scale_factor();
        if (self.size, self.scale) == (size, scale) {
            return false;
        }
        #[cfg(feature = "display-credit")]
        self.display.reset_window();
        self.size = size;
        self.scale = scale;
        if !size.valid() {
            self.applied = None;
        } else if !self.link.pending() && self.transition.is_none() {
            self.apply_size();
        }
        true
    }

    fn apply_size(&mut self) {
        let target = (self.size, self.scale);
        if !self.size.valid() || self.applied == Some(target) {
            return;
        }
        self.applied = Some(target);
        self.revision += 1;
        self.layer.setContentsScale(self.scale);
        // SAFETY: drawableSize uses nonzero physical pixels, not AppKit points.
        unsafe {
            self.layer
                .setDrawableSize(NSSize::new(self.size.w as f64, self.size.h as f64));
        }
        self.request();
    }

    pub fn request(&mut self) {
        if self.ready && self.size.valid() {
            if self.retry.last != Some(self.revision) {
                self.retry.due = None;
            }
            self.dirty = true;
            #[cfg(feature = "display-credit")]
            if self.display.blocked() {
                return;
            }
            if !self.occluded && !self.present_wait && self.transition.is_none() {
                self.link.request_frame();
            }
        }
    }

    pub fn can_retain(&self) -> bool {
        self.ready
            && self.pending.is_none()
            && self.applied == Some((self.size, self.scale))
            && self.transition.is_none()
    }

    pub fn hide(&mut self) -> io::Result<()> {
        #[cfg(feature = "display-credit")]
        self.display.reset_window();
        self.window.set_visible(false);
        #[cfg(feature = "late-latch")]
        self.latch.clear();
        self.ready = false;
        self.dirty = false;
        if let Some((old, _)) = self.pending.take() {
            old.release(crate::metrics::Applied::Abandon)?;
        }
        Ok(())
    }

    pub fn remove_menu(&mut self, root: Key, key: Key) {
        self.menus.remove(root, key);
        self.revision += 1;
        self.request();
    }

    pub fn receive(&mut self, root: Key, update: Update, proxy: &Proxy) -> io::Result<()> {
        if self.pending.is_some() {
            return Err(Error::other("unreturned graphics credit"));
        }
        let c = update.commit;
        if let Some(position) = update.rx.popup(c.surface) {
            self.menus
                .place(root, c.surface, position, c.logical, || self.gpu.overlay())?;
        }
        #[cfg(feature = "late-latch")]
        let mut update = update;
        #[cfg(feature = "late-latch")]
        if c.surface == root
            && !self.strict
            && let Some(rx) = update.received
        {
            let eligible = self.can_retain() && matches!(self.link, Source::Demand(_));
            let image = update
                .rx
                .image(root)
                .ok_or_else(|| Error::other("missing root"))?;
            if self
                .latch
                .offer(&self.gpu, image, &mut update.damage, eligible)?
            {
                #[cfg(feature = "game-slot")]
                {
                    use cocoa_way_surface_metal::UploadSource;
                    self.display
                        .change_source(crate::door::FrameBytes::direct(image).is_some());
                }
                self.received = Some(crate::receipt::Frame::root(
                    image.serial,
                    rx,
                    update.marker,
                    image.desc.pixels,
                ));
                self.revision += 1;
                update.release(crate::metrics::Applied::Deferred)?;
                self.request();
                return Ok(());
            }
        }
        self.pending = Some((update, UploadRetry::default()));
        self.upload(root, proxy)
    }

    pub fn upload(&mut self, root: Key, proxy: &Proxy) -> io::Result<()> {
        if let Some((frame, mut retry)) = self.pending.take() {
            let image = frame
                .rx
                .image(frame.commit.surface)
                .ok_or_else(|| Error::other("missing retained frame"))?;
            let target = if frame.commit.surface == root {
                &mut self.gpu
            } else {
                self.menus
                    .gpu(frame.commit.surface)
                    .ok_or_else(|| Error::other("no menu texture"))?
            };
            match target.poll_ordered(image, &frame.damage, &mut retry)? {
                Some(submission) => {
                    // Retains, overlays and retries still draw the previous root texture.
                    if frame.commit.surface == root
                        && let Some(rx) = frame.received
                    {
                        #[cfg(feature = "game-slot")]
                        self.display.change_source(submission.shared_bytes != 0);
                        self.received = Some(crate::receipt::Frame::root(
                            submission.serial,
                            rx,
                            frame.marker,
                            image.desc.pixels,
                        ));
                    }
                    self.revision += 1;
                    self.ready = true;
                    frame.release(crate::metrics::Applied::Upload(submission.uploaded_bytes))?;
                    self.request();
                }
                None => {
                    let wake = proxy.clone();
                    self.ready = false;
                    self.dirty = false;
                    self.pending = Some((frame, retry));
                    target.after_uploads(move || {
                        let _ = wake.send_event(Notice::Retry(root));
                    })?;
                }
            }
        }
        Ok(())
    }

    pub fn occlusion(&mut self, hidden: bool) {
        if self.occluded == hidden {
            return;
        }
        #[cfg(feature = "display-credit")]
        self.display.reset_window();
        self.occluded = hidden;
        self.retry.due = None;
        if !hidden {
            self.revision += 1;
            self.request();
        }
    }

    pub fn can_test_resize(&self) -> bool {
        self.ready
            && self.applied == Some((self.size, self.scale))
            && !self.present_wait
            && self.transition.is_none()
    }

    pub fn test_resize(&mut self, size: LogicalSize<u32>) -> io::Result<()> {
        // Force a real in-flight old-size request. Do not wait for the pool.
        self.request();
        if !self.link.pending() {
            return Err(Error::other("no outstanding drawable during resize"));
        }
        let _ = self.window.request_inner_size(size);
        self.resize();
        Ok(())
    }

    pub fn shown(&mut self, revision: u64) {
        if revision == self.revision {
            self.retry.settled = Some(revision);
            self.retry.due = None;
        }
    }
    pub fn retry_unshown(&mut self, serial: u64) -> bool {
        let eligible = self.ready && !self.occluded && !self.dirty && self.size.valid();
        if !self.retry.admit(serial, self.revision, eligible) {
            return false;
        }
        self.request();
        true
    }

    pub fn finish_transition(&mut self, epoch: u64) {
        if self.transition.is_none_or(|(pending, _)| pending != epoch) {
            return;
        }
        self.transition = None;
        self.apply_size();
        if self.dirty {
            self.request();
        }
    }

    pub fn retry_deadline(&mut self, key: Key, now: Instant) -> Option<Instant> {
        // The drawable notice wakes the main loop. Read the actual receipt,
        // not the serial (a redraw may present the same image twice).
        #[cfg(feature = "display-credit")]
        if self.dirty && !self.occluded && self.display.blocked() {
            self.display.drain(now);
            if self.display.blocked() {
                return self.display.pending[0].as_ref().map(|old| old.limit);
            }
            self.request();
        }
        if let Some((epoch, deadline)) = self.transition {
            if now < deadline {
                return Some(deadline);
            }
            // The display can disappear without presenting. Never block the
            // event loop or wait indefinitely for Core Animation.
            self.revision += 1;
            self.finish_transition(epoch);
        }
        let due = self.retry.due?;
        if due > now {
            return Some(due);
        }
        self.retry.due = None;
        if self.ready
            && !self.occluded
            && self.size.valid()
            && self.retry.last == Some(self.revision)
        {
            if self.strict {
                println!(
                    "CW_VIEWER_DELAYED {} {} {}",
                    key.id, key.generation, self.revision
                );
            }
            self.request();
        }
        None
    }

    pub fn resume_present(&mut self) {
        self.present_wait = false;
        if self.dirty {
            self.request();
        }
    }

    pub fn draw(
        &mut self,
        proxy: &Proxy,
        key: Key,
        logical: Size,
        ticket: Option<usize>,
    ) -> io::Result<Option<Presentation>> {
        let drawable = match self.link.take_drawable() {
            Ok(Some(drawable)) => drawable,
            Ok(None) => return Ok(None),
            Err(e) if self.strict => return Err(e),
            Err(e) => {
                eprintln!("Falling back to display link: {e}");
                self.link = Source::new(&self.layer, &self.window, false)?;
                self.applied = None;
                self.apply_size();
                return Ok(None);
            }
        };
        // Skip a superseded drawable once. During continuous live resize
        // finish the next one at its original extent before reconfiguring.
        if !self.skipped && self.applied != Some((self.size, self.scale)) {
            self.skipped = true;
            drop(drawable);
            self.apply_size();
            return Ok(None);
        }
        let receipt = self.paint(drawable, proxy, key, logical, ticket)?;
        if receipt.is_some() {
            self.skipped = false;
        }
        if self.transition.is_none() {
            self.apply_size();
        }
        Ok(receipt)
    }

    fn paint(
        &mut self,
        drawable: Drawable,
        proxy: &Proxy,
        key: Key,
        logical: Size,
        ticket: Option<usize>,
    ) -> io::Result<Option<Presentation>> {
        let Some((extent, _)) = self.applied else {
            return Ok(None);
        };
        if self.occluded || !self.dirty || !self.size.valid() {
            return Ok(None);
        }
        if self.strict && matches!(self.link, Source::Demand(_)) {
            // SAFETY: this is the acquired drawable, before any presentation.
            let tex = unsafe { drawable.texture() };
            if (tex.width(), tex.height()) != (extent.w as usize, extent.h as usize) {
                return Err(Error::other("stale drawable extent"));
            }
        }
        #[cfg(feature = "late-latch")]
        let uploaded = match self.latch.poll(&mut self.gpu)? {
            cocoa_way_surface_metal::LatchPoll::Ready => true,
            cocoa_way_surface_metal::LatchPoll::GpuBusy => false,
            cocoa_way_surface_metal::LatchPoll::AwaitUpdate => {
                // Only the following image/unmap notice can resolve this.
                // Do not request another drawable just to drop it again.
                self.dirty = false;
                return Ok(None);
            }
        };
        #[cfg(not(feature = "late-latch"))]
        let uploaded = true;
        if !uploaded || !self.gpu.can_present() {
            // Do not immediately acquire and discard another drawable. The
            // command queue will wake us once; further uploads coalesce.
            self.present_wait = true;
            let wake = proxy.clone();
            self.gpu.after_uploads(move || {
                let _ = wake.send_event(Notice::PresentReady(key));
            })?;
            return Ok(None);
        }
        let wake = proxy.clone();
        let revision = self.revision;
        let retry = self.retry.last == Some(revision);
        let transition = self.applied != Some((self.size, self.scale));
        let feedback = cfg!(feature = "display-credit")
            && !self.strict
            && !transition
            && self.received.is_some()
            && matches!(self.link, Source::Demand(_));
        let mut overlays = self.menus.overlays();
        let receipt = self.gpu.present_layers_with_notice(
            &drawable,
            logical,
            &mut overlays,
            move |serial, time| {
                let missing = !time.is_finite() || time <= 0.0;
                if transition {
                    let _ = wake.send_event(Notice::ResizeReady(key, revision));
                }
                if feedback || ticket.is_some() || missing || retry {
                    let _ = wake.send_event(Notice::Drawable(
                        key, serial, revision, time, ticket, extent,
                    ));
                }
            },
        )?;
        if transition {
            // Changing drawableSize immediately invalidates an in-flight
            // transition frame. Coalesce newer extents until presentation.
            self.transition = Some((revision, Instant::now() + Duration::from_millis(125)));
        }
        #[cfg(feature = "display-credit")]
        if feedback && self.screen.is_some() {
            self.display
                .submitted(&receipt, self.latch.offered, &self.window);
        }
        if retry && self.strict {
            println!(
                "CW_VIEWER_RESUBMIT {} {} {revision}",
                key.id, key.generation
            );
        }
        self.dirty = false;
        Ok(Some(receipt))
    }
}

#[cfg(feature = "late-latch")]
impl Drop for View {
    fn drop(&mut self) {
        self.latch.clear();
        let l = &self.latch;
        if l.offered != 0 {
            use std::io::Write;
            let _ = writeln!(
                io::stdout(),
                "CW_LATCH offered={} incoming={} merged={} uploaded={} staged={} expired={} rebased={} abandoned={} plans={}",
                l.offered,
                l.incoming_bytes,
                l.coalesced,
                l.uploaded,
                l.staged_bytes,
                l.expired,
                l.rebased,
                l.abandoned,
                cocoa_way_kernels::damage_calls()
            );
            #[cfg(feature = "game-session")]
            let _ = writeln!(
                io::stdout(),
                "CW_DIRECT frames={} bytes={}",
                l.shared_frames,
                l.shared_bytes
            );
            #[cfg(feature = "linear-game")]
            let _ = writeln!(
                io::stdout(),
                "CW_LINEAR primary_frames={}",
                self.gpu.linear_game_frames()
            );
            #[cfg(feature = "linear-game")]
            let _ = writeln!(
                io::stdout(),
                "CW_PACKED primary_frames={}",
                self.gpu.packed_game_frames()
            );
            #[cfg(feature = "game-slot")]
            let _ = writeln!(
                io::stdout(),
                "CW_BUDGET feedback={} single={} nominal_ns={}",
                self.display.observed,
                self.display.limited,
                self.display.last_period
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "display-credit")]
    #[test]
    fn display_credit_follows_period_not_window_position() {
        let mut gate = Admission {
            nominal: Some(8_333_333),
            single: true,
            ..Admission::default()
        };
        gate.change_period(8_333_333);
        assert!(gate.single);
        gate.change_period(16_666_666);
        assert!(!gate.single);
        gate.lost_feedback();
        assert_eq!(gate.nominal, Some(16_666_666));
        gate.single = true;
        gate.change_period(0);
        assert!(!gate.single);
        assert_eq!(gate.nominal, Some(0));
    }

    #[cfg(feature = "game-slot")]
    #[test]
    fn shared_images_do_not_wait_for_scanout_to_reuse_a_slot() {
        let period = 13_333_333;
        let mut gate = Admission {
            nominal: Some(period),
            single: true,
            ..Admission::default()
        };
        gate.change_source(true);
        assert!(!gate.single);
        for i in 1..=40 {
            gate.observe(i * period, i * 3);
        }
        assert_eq!((gate.observed, gate.limited), (40, 0));
        gate.change_source(false);
        gate.observe(41 * period, 123);
        assert!(!gate.single);
        assert_eq!(gate.last_period, period);
    }

    #[cfg(feature = "game-slot")]
    #[test]
    fn hiding_window_resets_learning_but_not_diagnostics() {
        let mut gate = Admission {
            nominal: Some(13_338_135),
            last_period: 13_338_135,
            single: true,
            observed: 50,
            limited: 26,
            ..Admission::default()
        };
        gate.reset_window();
        assert_eq!(gate.nominal, None);
        assert!(!gate.single);
        assert_eq!(
            (gate.observed, gate.limited, gate.last_period),
            (50, 26, 13_338_135)
        );
    }

    #[test]
    fn static_frame_recovery_is_bounded_even_if_all_drawables_are_dropped() {
        let mut gate = Retry::default();
        assert!(gate.admit(1, 1, true));
        assert!(gate.due.is_none());
        assert!(!gate.admit(1, 1, true));
        assert!(gate.due.take().is_some());
        assert!(!gate.admit(1, 1, true));
        assert!(gate.due.is_none());
        assert!(gate.admit(2, 2, true));
        assert!(!gate.admit(2, 2, true));
        assert!(gate.due.is_some());
        assert!(gate.admit(3, 3, true));
        assert!(gate.due.is_none());
    }
    #[test]
    fn only_the_latest_visible_frame_can_trigger_one_immediate_retry() {
        let mut gate = Retry::default();
        assert!(!gate.admit(10, 11, true));
        assert!(!gate.admit(11, 11, false));
        assert!(gate.admit(11, 11, true));
        assert!(!gate.admit(11, 11, true));
        assert!(gate.admit(13, 13, true));
        assert!(!gate.admit(11, 13, true));
        assert!(!gate.admit(13, 13, true));
    }
}
