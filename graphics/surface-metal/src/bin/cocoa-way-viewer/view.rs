//! Layer configuration and rendering live on the AppKit thread. A native tick
//! or one worker supplies the drawable without blocking local input.
use crate::{
    Notice,
    door::{Proxy, Update},
    drawable::{Drawable, Source},
    menu::Menus,
};
use cocoa_way_core::{Key, Size};
use cocoa_way_surface_metal::{MetalReceiver, Presentation};
use objc2::rc::Retained;
use objc2_app_kit::NSView;
use objc2_foundation::NSSize;
use objc2_metal::{MTLPixelFormat, MTLTexture};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    io::{self, Error, ErrorKind},
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{dpi::LogicalSize, event_loop::ActiveEventLoop, window::Window};

pub struct View {
    link: Source,
    applied: Option<(Size, f64)>,
    skipped: bool,
    transition: Option<(u64, Instant)>,
    scale: f64,
    present_wait: bool,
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
    pending: Option<Update>,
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
        }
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
            strict: check,
            size: Size { w: 0, h: 0 },
            received: None,
            pending: None,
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
        self.window.set_visible(false);
        self.ready = false;
        self.dirty = false;
        if let Some(old) = self.pending.take() {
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
        self.pending = Some(update);
        self.upload(root, proxy)
    }

    pub fn upload(&mut self, root: Key, proxy: &Proxy) -> io::Result<()> {
        if let Some(frame) = self.pending.take() {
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
            match target.submit(image, &frame.damage) {
                Ok(submission) => {
                    // Retains, overlays and retries still draw the previous root texture.
                    if frame.commit.surface == root
                        && let Some(rx) = frame.received
                    {
                        self.received = Some(crate::receipt::Frame::new(
                            submission.serial,
                            rx,
                            frame.marker,
                        ));
                    }
                    self.revision += 1;
                    self.ready = true;
                    frame.release(crate::metrics::Applied::Upload(submission.uploaded_bytes))?;
                    self.request();
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => {
                    let wake = proxy.clone();
                    self.ready = false;
                    self.dirty = false;
                    self.pending = Some(frame);
                    target.after_uploads(move || {
                        let _ = wake.send_event(Notice::Retry(root));
                    })?;
                }
                Err(err) => return Err(err),
            }
        }
        Ok(())
    }

    pub fn occlusion(&mut self, hidden: bool) {
        if self.occluded == hidden {
            return;
        }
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
        if !self.gpu.can_present() {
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
                if ticket.is_some() || missing || retry {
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

#[cfg(test)]
mod tests {
    use super::*;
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
