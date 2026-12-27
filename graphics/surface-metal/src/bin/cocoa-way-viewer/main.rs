//! Experimental single-app viewer, launched only with a private VM session.
//! Never listen on a socket, scrape the console, or attach to a host input tap.
#[cfg(feature = "app-slot")]
#[path = "../../../../app_slot.rs"]
mod app_slot;
mod capture;
mod check;
mod clipboard;
mod controls;
mod cube_check;
#[path = "../../../../../src/display_link.rs"]
mod display_link;
pub use display_link::NativeFrameSource;
mod door;
mod drawable;
mod firefox_check;
mod firefox_cost;
mod game_check;
#[path = "../../../../../src/keymap.rs"]
mod keymap;
mod menu;
mod menu_check;
mod metrics;
mod pair;
mod png_clip;
mod pointer;
mod qt_check;
mod receipt;
mod routing;
mod tree_check;
mod view;
mod window_state;

use cocoa_way_core::{
    Damage, Key, Size,
    cursor::{Lock, Selection, State},
    input::WindowAction,
    wire::Commit,
};
use door::{Ports, Sender, Update};
use std::{
    collections::BTreeMap,
    env,
    io::{self, Error},
    time::{Duration, Instant},
};
use view::View;
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS},
    window::WindowId,
};

// Empty damage is meaningful only against the admitted predecessor.
// Preserve the native paint budget (including resize/exposure/retry) and
// don't count this logical commit as a displayed drawable.
fn unchanged(old: Commit, c: Commit, damage: &Damage) -> bool {
    c.reuses_image(old) && matches!(damage, Damage::Pixels(rects) if rects.is_empty())
}

enum Notice {
    Cursor,
    Clipboard(Option<cocoa_way_core::clipboard::Reply>),
    Drawable(Key, u64, u64, f64, Option<usize>, Size),
    Image(Update),
    Placement(
        Key,
        cocoa_way_core::raster::Popup,
        std::sync::mpsc::SyncSender<()>,
    ),
    Hidden(Key),
    Retry(Key),
    ResizeReady(Key, u64),
    ModeChanged(Key),
    PresentReady(Key),
    Finished {
        sent: u64,
        acks: u64,
    },
    Error(String),
}

const MAX_WINDOWS: usize = 4;

struct ApplicationWindow {
    native_state: Option<window_state::Observer>,
    view: View,
    commit: Commit,
    pointer: pointer::Local,
    title: &'static str,
}

#[derive(Default)]
struct Seat {
    owner: Option<Key>,
    controls: controls::Controls,
    feedback: State,
    bitmap: pointer::Bitmap,
}

impl Seat {
    fn requested(&self, key: Key) -> bool {
        self.owner == Some(key)
            && self.controls.has_hit()
            && self.feedback.target == Some(key)
            && self.feedback.lock == Lock::Requested
    }

    fn selection(&self, key: Key) -> Selection {
        if self.owner == Some(key) && self.feedback.target == Some(key) && self.controls.has_hit() {
            self.feedback.selection
        } else {
            Selection::Default
        }
    }

    fn focus(&mut self, key: Key, active: bool) -> Option<controls::Outgoing> {
        if active {
            if self.owner == Some(key) {
                return None;
            }
            // AppKit can send the new focus before the old resign event.
            // The guest's enter releases the old seat and held buttons first.
            self.controls.focus(false);
            self.owner = Some(key);
        } else if self.owner == Some(key) {
            self.owner = None;
        } else {
            return None;
        }
        self.feedback = State::default();
        self.bitmap = pointer::Bitmap::default();
        self.controls.focus(active)
    }

    fn remove(&mut self, key: Key) {
        if self.owner == Some(key) {
            self.owner = None;
            self.controls.reset();
            self.feedback = State::default();
            self.bitmap = pointer::Bitmap::default();
        }
    }
}

struct Viewer {
    first_window: Option<winit::window::Window>,
    first_gpu: Option<(cocoa_way_surface_metal::MetalReceiver, f64)>,
    demand: bool,
    input: Sender,
    proxy: door::Proxy,
    windows: BTreeMap<Key, ApplicationWindow>,
    seat: Seat,
    grab: Option<capture::Capture>,
    check: Option<check::Check>,
    receipt: Option<receipt::Report>,
    clipboard: Option<clipboard::Exchange>,
    deadline: Option<Instant>,
    end: Option<(u64, u64)>,
    error: Option<Error>,
}

// Winit reports backing pixels. XDG wants logical window geometry, and the
// toolkit can add shadows outside it. Leave space within the 8 MiB GPU limit.
fn suggestion(backing: Size, scale: f64, guest_scale_120: u32) -> Option<Size> {
    if !backing.valid()
        || !scale.is_finite()
        || scale <= 0.0
        || !(1..=1920).contains(&guest_scale_120)
    {
        return None;
    }
    let w = f64::from(backing.w) / scale;
    let h = f64::from(backing.h) / scale;
    let pixel = f64::from(guest_scale_120) / 120.;
    let fit = (3800. / w.max(h)).min((1_750_000. / (w * h)).sqrt()) / pixel;
    let map = |v: f64| (v * fit.min(1.)).floor().max(1.) as u32;
    let size = Size {
        w: map(w),
        h: map(h),
    };
    size.scaled(guest_scale_120).ok()?;
    Some(size)
}

impl Viewer {
    fn refresh_pointer(&mut self) {
        for (&key, window) in &mut self.windows {
            let captured = self.grab.as_ref().is_some_and(|g| g.key == key);
            let mut title = capture::title(
                self.check.is_none()
                    && window.view.menus.top_grab().is_none()
                    && self.seat.requested(key),
                captured,
            );
            if title == capture::TITLE
                && self.seat.owner == Some(key)
                && self.check.is_none()
                && let Some(exchange) = &self.clipboard
            {
                title = exchange.title;
            }
            if window.title != title {
                window.view.window.set_title(title);
                window.title = title;
            }
            window.pointer.set(
                &window.view.window,
                self.seat.selection(
                    self.seat
                        .owner
                        .filter(|&k| window.view.menus.contains(k))
                        .unwrap_or(key),
                ),
                &self.seat.bitmap,
            );
        }
    }

    fn handle(&mut self, el: &ActiveEventLoop, msg: Notice) -> io::Result<()> {
        match msg {
            Notice::ModeChanged(key) => {
                if self.end.is_none()
                    && let Some(w) = self.windows.get_mut(&key)
                    && let Some(observer) = &mut w.native_state
                {
                    let changed = w.view.resize();
                    observer.update(&self.input, &w.view, w.commit, changed)?;
                }
            }
            Notice::ResizeReady(key, epoch) => {
                if let Some(window) = self.windows.get_mut(&key) {
                    window.view.finish_transition(epoch);
                    if let Some(qa) = &mut self.check {
                        qa.live_resize(&mut window.view)?;
                    }
                }
            }
            Notice::Drawable(key, serial, revision, time, ticket, extent) => {
                let zero = !time.is_finite() || time <= 0.0;
                if !zero {
                    if let Some(window) = self.windows.get_mut(&key) {
                        window.view.shown(revision);
                    }
                    if self.check.as_ref().is_some_and(|q| q.menu.is_some()) {
                        return self.menu_presented(key, revision);
                    }
                    if self.check.as_ref().is_some_and(|q| q.tree.is_some()) {
                        return self.tree_presented(key, revision);
                    }
                    if self.check.as_ref().is_some_and(|q| q.qt.is_some()) {
                        return self.qt_presented(key, revision);
                    }
                    if self.check.as_ref().is_some_and(|q| q.firefox.is_some()) {
                        return self.browser_presented(key, time, ticket);
                    }
                }
                if let Some(window) = self.windows.get_mut(&key) {
                    let retry = zero && self.end.is_none() && window.view.retry_unshown(revision);
                    if let Some(qa) = &mut self.check {
                        if retry {
                            println!("CW_VIEWER_RETRY {} {} {revision}", key.id, key.generation);
                        } else if !zero {
                            if qa.resizing(&mut window.view, ticket, extent)? {
                                return Ok(());
                            }
                            qa.drawable(
                                serial,
                                key,
                                &self.input,
                                &mut self.seat,
                                self.clipboard.as_mut(),
                            )?;
                        }
                    }
                }
            }
            Notice::Clipboard(reply) => {
                let live = self.seat.owner.filter(|k| {
                    self.end.is_none()
                        && self.grab.is_none()
                        && self
                            .windows
                            .get(k)
                            .is_some_and(|w| self.check.is_some() || w.view.window.has_focus())
                });
                let outcome = self
                    .clipboard
                    .as_mut()
                    .and_then(|exchange| exchange.finish(&self.input, live, reply));
                if let Some(check) = &mut self.check {
                    check.transfer(outcome, &self.input, &mut self.seat)?;
                }
                self.refresh_pointer();
            }
            Notice::Cursor => {
                let (state, picture) = self.input.cursor()?;
                self.seat.bitmap = pointer::Bitmap::resolve(el, state.selection, &picture);
                if let Some(qa) = &self.check
                    && qa.paired()
                    && let Some(key) = state.target
                    && let pointer::Bitmap::Native(_, (x, y), _) = &self.seat.bitmap
                    && let pointer::Picture::Ready(sprite) = &picture
                {
                    qa.cursor(key, *x, *y, sprite.size, &sprite.rgba)?;
                }
                self.seat.feedback = state;
                self.lock_feedback()?;
                self.refresh_pointer();
            }
            Notice::Error(reason) => return Err(Error::other(reason)),
            Notice::Placement(key, position, ack) => {
                if let Some(root) = self.menu_root(key) {
                    let view = &mut self.windows.get_mut(&root).unwrap().view;
                    view.menus.move_to(root, key, position)?;
                    view.revision += 1;
                    view.request();
                    if self.focus_within(root).is_some() {
                        self.seat.controls.invalidate_hit();
                        self.refresh_pointer();
                    }
                }
                ack.try_send(())
                    .map_err(|_| Error::other("placement receiver closed"))?;
            }
            Notice::Image(mut image) => {
                let c = image.commit;
                if let Some(p) = image.rx.popup(c.surface) {
                    return self.show_menu(image, p);
                }
                if let Some(report) = &mut self.receipt {
                    image.marker = report.observe(&image);
                }
                let check = self.check.is_some();
                let created = !self.windows.contains_key(&c.surface);
                if created {
                    if self.windows.len() >= MAX_WINDOWS {
                        return Err(Error::other("window capacity exceeded"));
                    }
                    let sibling = self.windows.values().next().map(|w| &w.view);
                    let fixed = self.check.as_ref().is_some_and(check::Check::fixed_size);
                    let drawables = self
                        .check
                        .as_ref()
                        .and_then(|qa| qa.firefox.as_ref()?.slots())
                        .unwrap_or(if self.demand { 2 } else { 3 });
                    let begin = objc2_quartz_core::CACurrentMediaTime();
                    let (mut gpu, early, cost) = if let Some(view) = sibling {
                        (view.sibling()?, false, None)
                    } else if let Some((gpu, cost)) = self.first_gpu.take() {
                        (gpu, true, Some(cost))
                    } else {
                        (View::prepare()?, false, None)
                    };
                    if let Some(game) = self.check.as_ref().and_then(|q| q.game.as_ref()) {
                        gpu.trace_present(game.depth())?;
                        println!("CW_VIEWER_DEPTH {}", game.depth());
                    }
                    let x = (check && fixed).then_some(if sibling.is_some() { 580. } else { 40. });
                    let before = objc2_quartz_core::CACurrentMediaTime();
                    let view = View::create(
                        el,
                        c.logical,
                        check,
                        x,
                        drawables,
                        self.demand,
                        (gpu, self.first_window.take()),
                    )?;
                    if cube_check::OPEN.get().is_some() {
                        println!("CW_CUBE_TARGET {} {}", view.size.w, view.size.h);
                        let _ = cube_check::SETUP.set((
                            early,
                            cost.unwrap_or(before - begin),
                            begin,
                            objc2_quartz_core::CACurrentMediaTime() - before,
                        ));
                    }
                    self.windows.insert(
                        c.surface,
                        ApplicationWindow {
                            native_state: if !check && self.input.window_state() {
                                Some(window_state::Observer::new(
                                    &view.window,
                                    &self.proxy,
                                    c.surface,
                                )?)
                            } else {
                                None
                            },
                            view,
                            commit: c,
                            pointer: pointer::Local::default(),
                            title: capture::TITLE,
                        },
                    );
                }
                let prev = self.windows[&c.surface].commit;
                if self.focus_within(c.surface).is_some()
                    && (prev.logical, prev.pixels, prev.scale_120)
                        != (c.logical, c.pixels, c.scale_120)
                {
                    self.release_pointer(true)?;
                    self.seat.controls.invalidate_hit();
                    self.refresh_pointer();
                }
                let window = self.windows.get_mut(&c.surface).unwrap();
                let retain =
                    !created && window.view.can_retain() && unchanged(prev, c, &image.damage);
                if let Some(qa) = &mut self.check {
                    qa.inspect(&image, retain)?;
                }
                if retain {
                    image.release(metrics::Applied::Retain)?;
                    if let Some(cube) = self.check.as_mut().and_then(|q| q.cube.as_mut()) {
                        cube.retained += 1;
                    }
                } else {
                    window.view.receive(c.surface, image, &self.proxy)?;
                }
                window.commit = c;
                if created
                    && self
                        .check
                        .as_ref()
                        .is_some_and(|qa| qa.firefox.is_some() || qa.game.is_some())
                {
                    // Model a foreground window from its first map, not the
                    // later instant at which a page finishes loading.
                    self.route_event(c.surface, &WindowEvent::Focused(true))?;
                    self.fixture_motion(
                        c.surface,
                        c.logical.w as i32 * 3 / 4,
                        c.logical.h as i32 * 2 / 3,
                    )?;
                } else if created && !check && window.view.window.has_focus() {
                    self.release_pointer(false)?;
                    self.route_event(c.surface, &WindowEvent::Focused(true))?;
                }
                if let Some(game) = self.check.as_mut().and_then(|qa| qa.game.as_mut()) {
                    game.advance(c.surface, &self.input)?;
                }
            }
            Notice::Retry(key) => {
                if let Some(window) = self.windows.get_mut(&key) {
                    window.view.upload(key, &self.proxy)?;
                }
            }
            Notice::PresentReady(key) => {
                if let Some(window) = self.windows.get_mut(&key) {
                    window.view.resume_present();
                }
            }
            Notice::Hidden(key) => {
                if let Some(root) = self.menu_root(key) {
                    return self.hide_menu(root, key);
                }
                if self.grab.as_ref().is_some_and(|g| g.key == key) {
                    self.release_pointer(false)?;
                }
                if let Some(target) = self.focus_within(key) {
                    self.seat.remove(target);
                }
                if let Some(mut window) = self.windows.remove(&key) {
                    window.pointer.reset(&window.view.window);
                    window.view.hide()?;
                    if let Some(qa) = &mut self.check {
                        qa.hidden(key, &self.input)?;
                    }
                }
            }
            Notice::Finished { sent, acks } => {
                self.release_pointer(false)?;
                self.seat.controls.invalidate_hit();
                self.refresh_pointer();
                self.end = Some((sent, acks));
                self.deadline = Some(Instant::now() + Duration::from_secs(3));
            }
        }
        Ok(())
    }

    fn window(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) -> io::Result<()> {
        let Some(key) = self
            .windows
            .iter()
            .find_map(|(&k, w)| (w.view.window.id() == id).then_some(k))
        else {
            return Ok(());
        };
        if self.check.is_none() && self.end.is_none() && self.intercept(key, &event)? {
            return Ok(());
        }
        if self.check.is_none()
            && self.end.is_none()
            && self.seat.owner == Some(key)
            && self.windows[&key].view.menus.top_grab().is_none()
            && self.grab.is_none()
            && let Some(format) = self.seat.controls.clipboard_format()
            && let Some(exchange) = &mut self.clipboard
            && exchange.supports(format)
            && let WindowEvent::KeyboardInput {
                event: press,
                is_synthetic: false,
                ..
            } = &event
            && press.state == winit::event::ElementState::Pressed
            && !press.repeat
            && self.windows[&key].view.window.has_focus()
        {
            use winit::keyboard::{KeyCode, PhysicalKey};
            let direction = match press.physical_key {
                PhysicalKey::Code(KeyCode::KeyC) => Some(clipboard::Direction::ToMac),
                PhysicalKey::Code(KeyCode::KeyV) => Some(clipboard::Direction::ToLinux),
                _ => None,
            };
            if let Some(direction) = direction {
                exchange.begin(&self.input, key, direction, format);
                self.refresh_pointer();
                return Ok(());
            }
        }
        if matches!(event, WindowEvent::Focused(true))
            && let Some(exchange) = &mut self.clipboard
        {
            exchange.reset_title();
        }
        if self.focus_within(key).is_some()
            && matches!(
                event,
                WindowEvent::Resized(_)
                    | WindowEvent::ScaleFactorChanged { .. }
                    | WindowEvent::Occluded(true)
            )
        {
            self.seat.controls.invalidate_hit();
            self.refresh_pointer();
        }
        if self.check.is_none() && self.end.is_none() {
            self.route_event(key, &event)?;
        }
        let w = self.windows.get_mut(&key).unwrap();
        let c = w.commit;
        let v = &mut w.view;
        match event {
            WindowEvent::Destroyed => {
                self.seat.remove(c.surface);
                self.windows.remove(&c.surface);
                if self.windows.is_empty() {
                    el.exit();
                }
            }
            WindowEvent::CloseRequested => {
                if self.check.is_none() && self.end.is_none() {
                    self.input.action(c.surface, WindowAction::Close)?;
                } else {
                    el.exit();
                }
            }
            WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::Focused(true) => {
                let changed = !matches!(event, WindowEvent::Focused(_)) && v.resize();
                if let Some(observer) = &mut w.native_state
                    && self.end.is_none()
                {
                    observer.update(&self.input, v, c, changed)?;
                } else if self.check.is_none()
                    && self.end.is_none()
                    && changed
                    && let Some(size) = suggestion(v.size, v.window.scale_factor(), c.scale_120)
                {
                    self.input.action(c.surface, WindowAction::Resize(size))?;
                }
            }
            WindowEvent::Occluded(hidden) => {
                if self.check.as_ref().is_some_and(|qa| qa.game.is_some()) {
                    println!("CW_VIEWER_OCCLUDED {}", u8::from(hidden));
                }
                v.occlusion(hidden)
            }
            WindowEvent::RedrawRequested => {
                let ticket = self.check.as_ref().map(check::Check::next_ticket);
                let start = self
                    .check
                    .as_ref()
                    .and_then(|qa| qa.firefox.as_ref())
                    .and_then(|b| b.start_draw(c.surface));
                let receipt = v.draw(&self.proxy, c.surface, c.logical, ticket)?;
                if let Some(qa) = &mut self.check {
                    if let Some(receipt) = receipt {
                        if let (Some(begin), Some(id), Some(browser)) =
                            (start, ticket, qa.firefox.as_mut())
                        {
                            browser.submitted(id, begin, c.logical);
                        }
                        qa.submitted(receipt, c.surface)?;
                    }
                    qa.live_resize(v)?;
                } else if let (Some(report), Some(receipt)) = (&mut self.receipt, receipt) {
                    report.submitted(receipt, v.received.as_ref());
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn drain(&mut self, el: &ActiveEventLoop) -> io::Result<()> {
        let now = Instant::now();
        let pending = self
            .clipboard
            .as_ref()
            .and_then(clipboard::Exchange::deadline);
        let transfer = if pending.is_some_and(|deadline| deadline <= now) {
            self.clipboard = None;
            self.refresh_pointer();
            None
        } else {
            pending
        };
        let retry = if self.end.is_none() {
            self.windows
                .iter_mut()
                .filter_map(|(&key, w)| w.view.retry_deadline(key, now))
                .min()
        } else {
            None
        };
        let menu = if self.end.is_none() {
            self.menu_deadline(now)?
        } else {
            None
        };
        let key_due = if self.end.is_none() {
            self.browser_key_due(now)?
        } else {
            None
        };
        let cube_due = if self.end.is_none()
            && let Some(cube) = self.check.as_mut().and_then(|q| q.cube.as_mut())
        {
            cube.due(now, &self.input)?
        } else {
            None
        };
        let wait = |deadline: Option<Instant>| {
            el.set_control_flow(
                retry
                    .into_iter()
                    .chain(deadline)
                    .chain(menu)
                    .chain(key_due)
                    .chain(cube_due)
                    .chain(transfer)
                    .min()
                    .map_or(ControlFlow::Wait, ControlFlow::WaitUntil),
            );
        };
        let Some(limit) = self.deadline else {
            if let Some(end) = self.grab.as_ref().and_then(capture::Capture::deadline) {
                if now < end {
                    wait(Some(end));
                    return Ok(());
                }
                self.release_pointer(true)?;
            }
            wait(None);
            return Ok(());
        };
        let expired = now >= limit;
        if let Some((sent, acks)) = self.end {
            if let Some(qa) = &self.check
                && !qa.finished(sent, acks, expired)?
            {
                // A single final look at late drawable receipts, no idle polling.
                el.set_control_flow(ControlFlow::WaitUntil(limit));
            } else {
                // winit can call about_to_wait again while AppKit is quitting.
                if self.check.is_some() {
                    match self.input.cursor_reports()? {
                        Some(count) => println!("CW_VIEWER_CURSOR 1 {count}"),
                        None => println!("CW_VIEWER_CURSOR 0 0"),
                    }
                }
                self.deadline = None;
                el.set_control_flow(ControlFlow::Wait);
                el.exit();
            }
            return Ok(());
        }
        if expired {
            if let Some(qa) = &self.check {
                qa.timeout();
                self.input.test_progress();
            }
            return Err(Error::other("viewer test or final frame timed out"));
        }
        wait(Some(limit));
        Ok(())
    }

    fn stop(&mut self, el: &ActiveEventLoop, err: Error) {
        self.error.get_or_insert(err);
        // AppKit can dispatch more callbacks before the run loop has exited.
        // Don't leave it armed with an expired WaitUntil or keep feeding the guest.
        el.set_control_flow(ControlFlow::Wait);
        el.exit();
    }
}

impl ApplicationHandler<Notice> for Viewer {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        // Only the first negotiated panel application. No window is exposed
        // until a mapped toplevel provides its real size and image.
        if self.first_window.is_none() && self.first_gpu.is_some() {
            let start = Instant::now();
            let fixed = self.check.as_ref().is_some_and(check::Check::fixed_size);
            self.first_window = View::hidden(
                el,
                self.check.is_some(),
                fixed.then_some(40.),
                winit::dpi::LogicalSize::new(800., 600.),
            )
            .ok();
            if cube_check::OPEN.get().is_some() {
                let hidden = self
                    .first_window
                    .as_ref()
                    .is_some_and(|w| w.is_visible() == Some(false));
                println!(
                    "CW_CUBE_SHELL {} {}",
                    u8::from(hidden),
                    start.elapsed().as_micros()
                );
            }
        }
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        if let Err(e) = self.release_pointer(false) {
            self.error.get_or_insert(e);
        }
        self.seat.controls.invalidate_hit();
        self.refresh_pointer();
    }
    fn device_event(&mut self, el: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if !el.exiting()
            && self.grab.is_some()
            && let DeviceEvent::MouseMotion { delta } = event
            && let Err(e) = self.relative(delta)
        {
            self.stop(el, e);
        }
    }
    fn user_event(&mut self, el: &ActiveEventLoop, event: Notice) {
        if !el.exiting()
            && let Err(e) = self.handle(el, event)
        {
            self.stop(el, e)
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if !el.exiting()
            && let Err(e) = self.window(el, id, event)
        {
            self.stop(el, e)
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if !el.exiting()
            && let Err(e) = self.drain(el)
        {
            self.stop(el, e)
        }
    }
}

fn main() -> io::Result<()> {
    let entered = objc2_quartz_core::CACurrentMediaTime();
    let args: Vec<_> = env::args_os().skip(1).collect();
    let (args, receipt) = receipt::parse(&args);
    let demand = args.last().is_some_and(|s| s == "--on-demand");
    let args = &args[..args.len() - usize::from(demand)];
    if demand && args == ["--check-game-receive", "--pointer"] {
        return game_check::receive(Ports::inherit(true, true, false, false, false)?);
    }
    let metrics = args.last().is_some_and(|s| s == "--metrics");
    let args = &args[..args.len() - usize::from(metrics)];
    let png = args.len() == 4 && args[3] == "--clipboard-png" && args[2] == "--clipboard-text";
    let args = &args[..args.len() - usize::from(png)];
    let text = args.len() == 3
        && args[2] == "--clipboard-text"
        && (args[0] == "run-virtio" || args[0] == "--check-gtk-windows");
    let args = &args[..args.len() - usize::from(text)];
    let pointer = args.len() == 2 && args[1] == "--pointer";
    let qa = match &args[..args.len() - usize::from(pointer)] {
        [s] if s == "--check-gtk"
            || s == "--check-gtk-windows"
            || ((cube_check::mode(s).is_some()
                || game_check::mode(s).is_some()
                || s == "--check-gtk-menu"
                || s == "--check-gtk-tree"
                || s == "--check-firefox"
                || s == "--check-firefox-2"
                || s == "--check-firefox-3"
                || s == "--check-firefox-2-cost"
                || s == "--check-firefox-3-cost"
                || s == "--check-qt-1"
                || s == "--check-qt-1.5"
                || s == "--check-qt-2")
                && pointer) =>
        {
            true
        }
        [s] if s == "run-fds" || s == "run-virtio" => false,
        _ => {
            return Err(Error::other(
                "expected run-fds, run-virtio, --check-gtk or --check-gtk-windows, optionally followed by --pointer [--clipboard-text [--clipboard-png]]; or --check-vkcube/--check-gtk-menu/--check-gtk-tree/--check-qt-{1,1.5,2}/--check-firefox --pointer",
            ));
        }
    };
    let cube = cube_check::mode(&args[0]);
    let slot = cube.is_some_and(|(slot, _)| slot);
    if cube.is_some() {
        let _ = cube_check::OPEN.set(entered);
    }
    let outlet = metrics.then(metrics::Outlet::inherit).transpose()?;
    let mut ports = Ports::inherit(args[0] != "run-fds", pointer, text, png, slot)?;
    if qa && demand {
        println!("CW_VIEWER_DEMAND 1");
    }
    let mut builder = EventLoop::<Notice>::with_user_event();
    if qa {
        builder
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_default_menu(false)
            .with_activate_ignoring_other_apps(false);
    }
    let el = builder.build().map_err(Error::other)?;
    el.set_control_flow(ControlFlow::Wait);
    let panel = ports.send_panel_mode(qa)?;
    let proxy = door::Proxy::AppKit(el.create_proxy());
    let clipboard = ports.clipboard(&proxy, qa)?;
    if text && qa && !clipboard.as_ref().is_some_and(|c| c.png == png) {
        return Err(Error::other("clipboard not negotiated"));
    }
    let input = ports.start(&proxy, outlet, receipt.as_ref().map(|r| r.counter.clone()))?;
    // Compile the pipelines while the client starts, not while the first
    // surface holds the only receiver credit. Retain lazy creation on failure.
    let first_gpu = if panel {
        let begin = objc2_quartz_core::CACurrentMediaTime();
        View::prepare()
            .ok()
            .map(|gpu| (gpu, objc2_quartz_core::CACurrentMediaTime() - begin))
    } else {
        None
    };
    let mut viewer = Viewer {
        first_window: None,
        first_gpu,
        demand,
        input,
        clipboard,
        proxy,
        windows: BTreeMap::new(),
        seat: Seat::default(),
        grab: None,
        check: qa.then(|| check::Check::new(&args[0], demand)),
        deadline: qa.then(|| {
            Instant::now()
                + Duration::from_secs(if game_check::mode(&args[0]).is_some() {
                    56
                } else if cube.is_some_and(|(_, keys)| keys) {
                    26
                } else {
                    16
                })
        }),
        receipt,
        end: None,
        error: None,
    };
    let result = el.run_app(&mut viewer);
    if let Some(report) = viewer.receipt.take() {
        report.emit();
    }
    result.map_err(Error::other)?;
    viewer.error.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_updates_keep_only_the_identical_surface_mapping() {
        let size = Size { w: 1920, h: 1080 };
        let first = Commit {
            session: 1,
            surface: Key::new(1, 1).unwrap(),
            serial: 5,
            buffer: Some(Key::new(3, 1).unwrap()),
            pixels: size,
            logical: size,
            scale_120: 120,
            transform: 0,
            full: true,
        };
        let c = Commit {
            serial: 6,
            full: false,
            ..first
        };
        let empty = Damage::Pixels(vec![]);
        assert!(unchanged(first, c, &empty));
        assert!(!unchanged(first, c, &Damage::Full));
        assert!(!unchanged(first, c, &Damage::Pixels(vec![size.rect()])));
        for new in [
            Commit {
                scale_120: 180,
                ..c
            },
            Commit {
                logical: Size { w: 960, h: 540 },
                ..c
            },
            Commit {
                buffer: Some(Key::new(3, 2).unwrap()),
                ..c
            },
            Commit { buffer: None, ..c },
            Commit { transform: 1, ..c },
            Commit { full: true, ..c },
            Commit { serial: 5, ..c },
        ] {
            assert!(!unchanged(first, new, &empty));
        }
    }

    #[test]
    fn focus_crossing_and_out_of_order_blur_do_not_clear_a_new_target() {
        use cocoa_way_core::input::Event;
        let mut seat = Seat::default();
        let a = Key::new(3, 1).unwrap();
        let b = Key::new(4, 1).unwrap();
        let remapped = Key::new(3, 2).unwrap();
        assert_eq!(seat.focus(a, true).unwrap().event, Event::Focus(true));
        assert!(seat.focus(a, true).is_none());
        assert_eq!(seat.focus(b, true).unwrap().event, Event::Focus(true));
        assert!(seat.focus(a, false).is_none());
        assert_eq!(seat.owner, Some(b));
        assert_eq!(seat.focus(b, false).unwrap().event, Event::Focus(false));
        seat.focus(remapped, true).unwrap();
        seat.remove(a);
        assert_eq!(seat.owner, Some(remapped));
        seat.remove(remapped);
        assert!(seat.owner.is_none());
    }

    #[test]
    fn hide_is_limited_to_the_focused_generation_and_fitted_content() {
        use winit::{dpi::PhysicalPosition, event::DeviceId};
        let mut seat = Seat::default();
        let a = Key::new(3, 1).unwrap();
        let b = Key::new(3, 2).unwrap();
        seat.focus(a, true).unwrap();
        seat.feedback = State {
            target: Some(a),
            selection: Selection::Hidden,
            ..State::default()
        };
        assert_eq!(seat.selection(a), Selection::Default);
        let surface = Size { w: 100, h: 100 };
        let view = Size { w: 400, h: 200 };
        let motion = |x| WindowEvent::CursorMoved {
            device_id: DeviceId::dummy(),
            position: PhysicalPosition::new(x, 50.),
        };
        seat.controls
            .translate(&motion(125.), surface, surface, view, 2.);
        assert_eq!(seat.selection(a), Selection::Hidden);
        assert_eq!(seat.selection(b), Selection::Default);
        seat.controls
            .translate(&motion(75.), surface, surface, view, 2.);
        assert_eq!(seat.selection(a), Selection::Default);
        seat.controls
            .translate(&motion(224.), surface, surface, view, 2.);
        seat.controls.invalidate_hit();
        assert_eq!(seat.selection(a), Selection::Default);
        seat.focus(b, true).unwrap();
        assert_eq!(seat.feedback, State::default());
    }

    #[test]
    fn logical_geometry_respects_both_scales_and_leaves_decoration_space() {
        let p = Size { w: 2000, h: 1200 };
        assert_eq!(suggestion(p, 2., 120), Some(Size { w: 1000, h: 600 }));
        assert_eq!(suggestion(p, 0., 120), None);
        assert_eq!(suggestion(p, 2., 0), None);
        assert_eq!(suggestion(Size { w: 0, h: 800 }, 1., 120), None);
        for f in [120, 180, 240, 480] {
            let s = suggestion(p, 1., f).unwrap().scaled(f).unwrap();
            assert!((s.w + 64) * (s.h + 64) * 4 <= 8 << 20);
            assert!((i64::from(s.w) * 3 - i64::from(s.h) * 5).abs() <= 20);
        }
    }
}
