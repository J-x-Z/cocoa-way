//! Shared presentation for the application list and inspector. Both surfaces
//! derive their label and primary action from the same lifecycle snapshot.
use super::*;
use components::symbol;
use objc2::runtime::Sel;

pub(super) const ROW_HEIGHT: f64 = 110.0;
pub(super) const MARGIN: f64 = 22.0;

pub(super) fn empty(
    parent: &NSView,
    running: bool,
    handler: *mut AnyObject,
    mtm: MainThreadMarker,
) {
    let (glyph, title, message, button_title, action) = if running {
        (
            "play.circle",
            "No Running Applications",
            "Launch an application profile to create an instance. Active containers, Waypipe workers, and display attachments will appear here.",
            "Applications",
            sel!(selectContainerNav:),
        )
    } else {
        (
            "square.grid.2x2",
            "No Applications",
            "Add a Wayland application or desktop with your preferred container image and launch command.",
            "New Application",
            sel!(addContainerSession:),
        )
    };
    let mut frame = parent.bounds();
    frame.origin.y += 26.0;
    panel_shell::empty_state(parent, frame, glyph, title, message, mtm);
    let button = add_button(
        parent,
        button_title,
        rect(
            (frame.size.width - 194.0) / 2.0,
            frame.size.height * 0.52 - 102.0,
            194.0,
            30.0,
        ),
        handler,
        action,
        mtm,
    );
    components::button_icon(
        &button,
        if running { "square.grid.2x2" } else { "plus" },
        button_title,
        true,
    );
    if running {
        unsafe {
            let _: () = msg_send![&*button,setTag:NAV_SESSIONS as isize];
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Launch,
    Stop,
    ForceStop,
    Check,
    Edit,
    Build,
    Import,
    Pull,
    Busy,
}

impl Action {
    fn appearance(self) -> (&'static str, &'static str, Sel) {
        match self {
            Self::Stop => ("Stop", "stop.fill", sel!(stopContainerSession:)),
            Self::ForceStop => (
                "Force Stop",
                "stop.circle",
                sel!(forceStopContainerSession:),
            ),
            Self::Build => ("Build", "hammer", sel!(buildSmokeContainerSessionImage:)),
            Self::Import => (
                "Load OCI",
                "square.and.arrow.down",
                sel!(loadContainerSessionImage:),
            ),
            Self::Pull => (
                "Pull",
                "arrow.down.circle",
                sel!(pullContainerSessionImage:),
            ),
            Self::Launch => ("Launch", "play.fill", sel!(launchContainerSession:)),
            Self::Check => (
                "Retry Check",
                "arrow.clockwise",
                sel!(checkContainerSession:),
            ),
            Self::Edit => ("Edit Profile", "pencil", sel!(editContainerSession:)),
            Self::Busy => ("Checking", "clock", sel!(checkContainerSession:)),
        }
    }
}

struct Presentation {
    status: &'static str,
    action: Action,
}

impl Presentation {
    fn for_session(session: &ContainerSession, index: usize, state: Option<&SessionState>) -> Self {
        Self::resolve(
            &session.image,
            container_sessions::is_apple_container_session(session),
            state,
            active_session(index).map(|snapshot| snapshot.instance.status),
            session_has_apple_transport_block(session),
        )
    }

    fn resolve(
        image: &str,
        apple: bool,
        state: Option<&SessionState>,
        tracked: Option<InstanceStatus>,
        blocked: bool,
    ) -> Self {
        if let Some(instance) = overview_instance_status(state, tracked).filter(|s| s.is_active()) {
            return Self {
                status: instance.label(),
                action: if state.is_some_and(|s| s.force_stop_available) {
                    Action::ForceStop
                } else {
                    Action::Stop
                },
            };
        }
        if state.is_some_and(|s| s.checking) {
            return Self {
                status: "Checking",
                action: Action::Busy,
            };
        }
        if state.is_some_and(is_missing_image_state) {
            return Self {
                status: "Missing image",
                action: if apple && is_smoke_image_reference(image) {
                    Action::Build
                } else if is_local_image_reference(image) {
                    if apple { Action::Import } else { Action::Edit }
                } else {
                    Action::Pull
                },
            };
        }
        if blocked {
            return Self {
                status: "Blocked",
                action: Action::Check,
            };
        }
        Self {
            status: state.map(session_state_label).unwrap_or("Validating"),
            action: Action::Launch,
        }
    }

    fn tint(&self) -> Retained<NSColor> {
        unsafe {
            match self.status {
                "Running" => NSColor::systemGreenColor(),
                "Invalid profile" | "Failed" => NSColor::systemRedColor(),
                "Missing image" | "Blocked" | "Stopping" => NSColor::systemOrangeColor(),
                "Ready" => NSColor::systemTealColor(),
                "Exited" => NSColor::secondaryLabelColor(),
                _ => NSColor::systemBlueColor(),
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Kind {
    Desktop,
    Terminal,
    Browser,
    Editor,
    Files,
    Media,
    Application,
}

fn kind(command: &str, rootless: bool) -> Kind {
    // Only inspect the executable; never execute user input or look for
    // application names inside arguments, shell scripts or URLs.
    let mut flatpak = false;
    for token in command.split_whitespace() {
        let token = token.trim_matches(['"', '\'']);
        if token.contains('=') || token == "--" {
            continue;
        }
        let name = token.rsplit('/').next().unwrap_or_default();
        match name {
            "env" | "exec" | "dbus-run-session" | "setsid" => continue,
            "flatpak" => {
                flatpak = true;
                continue;
            }
            "run" if flatpak => continue,
            _ if flatpak && token.starts_with('-') => continue,
            _ => {}
        }
        return match name.to_ascii_lowercase().as_str() {
            "niri" | "hyprland" | "sway" | "weston" | "labwc" | "kwin_wayland" | "gnome-shell"
            | "wayfire" => Kind::Desktop,
            "foot" | "footclient" | "xterm" | "wezterm" | "alacritty" | "kitty"
            | "weston-terminal" | "ghostty" | "konsole" | "gnome-terminal" | "sh" | "bash"
            | "zsh" => Kind::Terminal,
            "firefox"
            | "org.mozilla.firefox"
            | "firefox-esr"
            | "chromium"
            | "chromium-browser"
            | "google-chrome"
            | "google-chrome-stable"
            | "brave-browser"
            | "org.chromium.chromium" => Kind::Browser,
            "code" | "code-oss" | "gedit" | "org.gnome.texteditor" | "kate" | "codium" | "zed" => {
                Kind::Editor
            }
            "nautilus" | "dolphin" | "thunar" | "pcmanfm" | "nemo" => Kind::Files,
            "mpv" | "vlc" | "org.videolan.vlc" | "totem" => Kind::Media,
            _ if rootless => Kind::Application,
            _ => Kind::Desktop,
        };
    }
    Kind::Application
}

fn tile(parent: &NSView, session: &ContainerSession, frame: NSRect, mtm: MainThreadMarker) {
    let (name, tint) = unsafe {
        match kind(
            &session_display_command(session),
            session.presentation_mode().is_rootless(),
        ) {
            Kind::Desktop => ("desktopcomputer", NSColor::systemBlueColor()),
            Kind::Terminal => ("terminal", NSColor::systemTealColor()),
            Kind::Browser => ("globe", NSColor::systemOrangeColor()),
            Kind::Editor => (
                "chevron.left.forwardslash.chevron.right",
                NSColor::systemIndigoColor(),
            ),
            Kind::Files => ("folder", NSColor::systemBlueColor()),
            Kind::Media => ("play.rectangle", NSColor::systemPinkColor()),
            Kind::Application => ("macwindow", NSColor::controlAccentColor()),
        }
    };
    components::tile(parent, name, &tint, frame, mtm);
}

struct Controls<'a> {
    parent: &'a NSView,
    index: usize,
    handler: *mut AnyObject,
    mtm: MainThreadMarker,
}

impl Controls<'_> {
    fn more(&self, x: f64, y: f64) {
        let popup = add_popup(
            self.parent,
            rect(x, y, 30.0, 28.0),
            &[
                "…",
                &tr("Duplicate Profile"),
                &tr("Export Profile"),
                &tr("View Raw Configuration"),
                &tr("Delete Profile"),
                &tr("Resources & Platform..."),
            ],
            0,
            self.mtm,
        );
        unsafe {
            let _: () = msg_send![&*popup, setTarget: self.handler];
            let _: () = msg_send![&*popup, setAction: sel!(applicationProfileMoreAction:)];
            panel_shell::style_more(&popup);
            let name = NSString::from_str(&tr("More profile actions"));
            let _: () = msg_send![&*popup, setToolTip: &*name];
            let _: () = msg_send![&*popup, setAccessibilityLabel: &*name];
            bind_profile_control(&popup, self.index);
        }
    }

    fn action(&self, action: Action, frame: NSRect, prominent: bool) {
        let (label, name, selector) = action.appearance();
        let is_stop = matches!(action, Action::Stop | Action::ForceStop);
        unsafe {
            let color = if is_stop {
                NSColor::systemRedColor()
            } else {
                NSColor::controlAccentColor()
            };
            let pill = NSBox::initWithFrame(self.mtm.alloc::<NSBox>(), frame);
            native_layout::surface(&pill, frame.size.height / 2.0, 0.0);
            let filled = prominent && !is_stop && action != Action::Busy;
            pill.setFillColor(&color.colorWithAlphaComponent(if filled { 1.0 } else { 0.14 }));
            pill.setBorderWidth(0.0);
            self.parent.addSubview(&pill);
            let button = add_button(
                self.parent,
                &format!(" {}", tr(label)),
                frame,
                self.handler,
                selector,
                self.mtm,
            );
            bind_profile_control(&button, self.index);
            button.setBordered(false);
            button.setFrame(frame);
            button.setEnabled(action != Action::Busy);
            components::button_icon(&button, name, label, true);
            let _: () = msg_send![&*button, setFont: &*NSFont::systemFontOfSize_weight(if prominent {13.0} else {12.0},0.23)];
            let _: () = msg_send![&*button, setLineBreakMode: 4isize];
            let tint = if filled {
                NSColor::whiteColor()
            } else {
                NSColor::labelColor()
            };
            button.setContentTintColor(Some(&tint));
        }
    }
}

pub(super) fn row(
    parent: &NSView,
    session: &ContainerSession,
    index: usize,
    selected: bool,
    state: Option<&SessionState>,
    y: f64,
    width: f64,
    handler: *mut AnyObject,
    mtm: MainThreadMarker,
) {
    let view = Presentation::for_session(session, index, state);
    let controls = Controls {
        parent,
        index,
        handler,
        mtm,
    };
    let card = rect(12.0, y + 5.0, width - 24.0, ROW_HEIGHT - 10.0);
    let left = card.origin.x + 14.0;
    let right = width - left;
    panel_shell::selection(parent, card, selected, mtm);
    tile(parent, session, rect(left, y + 55.0, 36.0, 36.0), mtm);
    let text_x = left + 48.0;
    let text_width = right - text_x - 26.0;
    add_label(
        parent,
        &session.name,
        rect(text_x, y + 71.0, text_width, 22.0),
        mtm,
        TextStyle::Heading,
    );
    let subtitle = format!(
        "{}  ·  {}",
        runtime_label(&session.runtime),
        tr(session_presentation_summary(session))
    );
    add_label(
        parent,
        &subtitle,
        rect(text_x, y + 53.0, text_width, 17.0),
        mtm,
        TextStyle::Caption,
    );
    components::badge(
        parent,
        view.status,
        &view.tint(),
        left,
        y + 21.0,
        right - left - 121.0,
        mtm,
    );
    let hit = add_hit_button(
        parent,
        card,
        index,
        handler,
        sel!(selectContainerSession:),
        mtm,
    );
    unsafe {
        let name = NSString::from_str(&format!(
            "{}, {}, {}",
            session.name,
            subtitle,
            tr(view.status)
        ));
        let _: () = msg_send![&*hit, setAccessibilityLabel: &*name];
        let _: () = msg_send![&*hit, setAccessibilitySelected: selected];
        let detail = format!("{}\n{}", session.image, session_display_command(session));
        let _: () = msg_send![&*hit, setToolTip: &*NSString::from_str(&detail)];
    }
    controls.more(right - 25.0, y + 62.0);
    controls.action(
        view.action,
        rect(right - 110.0, y + 18.0, 110.0, 27.0),
        false,
    );
}

fn toolbar_frames(x: f64, y: f64, width: f64) -> [NSRect; 4] {
    let check = if width >= 466.0 { 134.0 } else { 32.0 };
    [
        rect(x, y, check, 28.0),
        rect(x + check + 8.0, y, 110.0, 28.0),
        rect(x + width - 206.0, y, 170.0, 28.0),
        rect(x + width - 30.0, y, 30.0, 28.0),
    ]
}

pub(super) fn heading(
    parent: &NSView,
    index: usize,
    session: &ContainerSession,
    state: Option<&SessionState>,
    x: f64,
    top: f64,
    width: f64,
    overview: bool,
    handler: *mut AnyObject,
    mtm: MainThreadMarker,
) -> f64 {
    let controls = Controls {
        parent,
        index,
        handler,
        mtm,
    };
    let view = Presentation::for_session(session, index, state);
    tile(parent, session, rect(x, top - 64.0, 46.0, 46.0), mtm);
    let text_x = x + 58.0;
    let title_width = width - 58.0 - 128.0;
    add_label(
        parent,
        &session.name,
        rect(text_x, top - 44.0, title_width, 30.0),
        mtm,
        TextStyle::Title,
    );
    let subtitle = format!(
        "{}  ·  {}",
        runtime_label(&session.runtime),
        session_display_command(session)
    );
    add_label(
        parent,
        &subtitle,
        rect(text_x, top - 64.0, title_width, 18.0),
        mtm,
        TextStyle::Caption,
    );
    let end = x + width;
    controls.action(
        view.action,
        rect(end - 118.0, top - 57.0, 118.0, 32.0),
        true,
    );
    if !overview {
        return top - 84.0;
    }
    let row_y = top - 110.0;
    let [check_frame, edit_frame, mode_frame, more_frame] = toolbar_frames(x, row_y, width);
    let check = add_button(
        parent,
        "Run Health Check",
        check_frame,
        handler,
        sel!(checkContainerSession:),
        mtm,
    );
    let edit = add_button(
        parent,
        "Edit Profile",
        edit_frame,
        handler,
        sel!(editContainerSession:),
        mtm,
    );
    let presentation = add_popup(
        parent,
        mode_frame,
        &[&tr("Desktop compositor"), &tr("Rootless Wayland apps")],
        usize::from(session.presentation_mode().is_rootless()),
        mtm,
    );
    unsafe {
        bind_profile_control(&check, index);
        check.setEnabled(session_can_check(state));
        if check_frame.size.width == 32.0 {
            components::button_icon(&check, "stethoscope", "Run Health Check", false);
        }
        let _: () = msg_send![&*check, setToolTip: &*NSString::from_str(&tr("Validate the profile, runtime, image, command, and transport without launching"))];
        bind_profile_control(&edit, index);
        let _: () = msg_send![&*edit, setToolTip: &*NSString::from_str(&tr("Edit this saved application profile. Running instances are not changed until their next launch."))];
        let _: () = msg_send![&*presentation, setTarget: handler];
        let _: () = msg_send![&*presentation, setAction: sel!(changeContainerSessionPresentation:)];
        bind_profile_control(&presentation, index);
        let _: () = msg_send![&*presentation, setToolTip: &*NSString::from_str(&tr("Use desktop for a compositor such as niri/Hyprland, or rootless for native Wayland applications such as foot"))];
        presentation.setEnabled(
            !matches!(view.action, Action::Stop | Action::ForceStop)
                && !session_is_launch_busy(state),
        );
    }
    controls.more(more_frame.origin.x, row_y);
    row_y - 16.0
}

pub(super) fn missing_image(
    parent: &NSView,
    index: usize,
    session: &ContainerSession,
    x: f64,
    top: f64,
    width: f64,
    handler: *mut AnyObject,
    mtm: MainThreadMarker,
) -> f64 {
    let apple = container_sessions::is_apple_container_session(session);
    let example = apple && is_smoke_image_reference(&session.image);
    let local = is_local_image_reference(&session.image);
    let title = if local {
        "Local image missing"
    } else {
        "Missing image"
    };
    let message = if example {
        "Build the example image on this Mac or import an existing OCI archive."
    } else if local && apple {
        "Load an OCI archive or edit the profile to use an image installed on this Mac."
    } else if local {
        "Import the image into this runtime or choose an installed image in Edit Profile."
    } else {
        "Pull the image from its registry, then run the health check again."
    };
    let text_x = x + 48.0;
    let text_width = width - 66.0;
    let (label, text_height) = components::measured(&tr(message), TextStyle::Body, text_width, mtm);
    let height = 88.0 + text_height;
    let bottom = top - height;
    unsafe {
        let color = NSColor::systemOrangeColor();
        let box_ = NSBox::initWithFrame(mtm.alloc::<NSBox>(), rect(x, bottom, width, height));
        native_layout::surface(&box_, 14.0, 0.0);
        box_.setFillColor(&color.colorWithAlphaComponent(0.072));
        box_.setBorderColor(&color.colorWithAlphaComponent(0.23));
        parent.addSubview(&box_);
        symbol(
            parent,
            "exclamationmark.triangle",
            &color,
            rect(x + 15.0, top - 36.0, 22.0, 22.0),
            16.0,
            mtm,
        );
        add_label(
            parent,
            &tr(title),
            rect(text_x, top - 36.0, text_width, 21.0),
            mtm,
            TextStyle::Heading,
        );
        label.setFrame(rect(
            text_x,
            top - 40.0 - text_height,
            text_width,
            text_height,
        ));
        label.setSelectable(true);
        parent.addSubview(&label);
        let logs = add_button(
            parent,
            "View Logs",
            rect(text_x, bottom + 10.0, 100.0, 26.0),
            handler,
            sel!(selectContainerTab:),
            mtm,
        );
        let _: () = msg_send![&*logs, setTag: 1isize];
        if apple && (example || !local) {
            let load = add_button(
                parent,
                "Load OCI",
                rect(text_x + 108.0, bottom + 10.0, 94.0, 26.0),
                handler,
                sel!(loadContainerSessionImage:),
                mtm,
            );
            bind_profile_control(&load, index);
        }
        if example {
            let copy = add_button(
                parent,
                "Copy Build Cmd",
                rect(text_x + 210.0, bottom + 10.0, 106.0, 26.0),
                handler,
                sel!(copySmokeImageBuildCommand:),
                mtm,
            );
            let _: () = msg_send![&*copy, setToolTip: &*NSString::from_str(&tr("Copy an Apple Container build command for the bundled example image"))];
        }
    }
    bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_executables_not_demo_names_or_arguments() {
        assert_eq!(
            kind(
                "env MOZ_ENABLE_WAYLAND=1 /usr/bin/firefox --new-instance",
                true
            ),
            Kind::Browser
        );
        assert_eq!(kind("flatpak run org.mozilla.firefox", true), Kind::Browser);
        assert_eq!(kind("dbus-run-session -- Hyprland", false), Kind::Desktop);
        assert_eq!(kind("foot -e firefox", true), Kind::Terminal);
        assert_eq!(
            kind("myapp https://example.org/firefox", true),
            Kind::Application
        );
        assert_eq!(kind("private-shell", false), Kind::Desktop);
    }

    #[test]
    fn missing_images_offer_the_right_recovery_without_overriding_stop() {
        let mut state = SessionState {
            profile: ProfileStatus::Invalid,
            instance: None,
            checking: false,
            detail: "image not available locally".into(),
            failed_step: None,
            force_stop_available: false,
            health_check: None,
        };
        for (image, apple, action) in [
            ("localhost/cocoa-way-niri:latest", true, Action::Build),
            ("localhost/cocoa-way-niri:custom", true, Action::Import),
            ("localhost/myapp", false, Action::Edit),
            ("ghcr.io/org/app:v1", true, Action::Pull),
        ] {
            assert_eq!(
                Presentation::resolve(image, apple, Some(&state), None, false).action,
                action
            );
            assert_eq!(
                Presentation::resolve(
                    image,
                    apple,
                    Some(&state),
                    Some(InstanceStatus::Running),
                    false
                )
                .action,
                Action::Stop
            );
        }
        state.checking = true;
        assert_eq!(
            Presentation::resolve("localhost/myapp", true, Some(&state), None, false).action,
            Action::Busy
        );
    }

    #[test]
    fn inspector_toolbar_clears_the_legacy_scroller_and_sidebar() {
        for width in [PANEL_MIN_WIDTH, 1040.0, 1180.0, 1440.0] {
            for compact in [true, false] {
                let (_, _, detail) = panel_pane_widths(width, NAV_SESSIONS, compact);
                let available = detail - 15.0 - MARGIN * 2.0;
                let frames = toolbar_frames(MARGIN, 200.0, available);
                for pair in frames.windows(2) {
                    assert!(pair[0].origin.x + pair[0].size.width + 6.0 <= pair[1].origin.x);
                }
                assert!(frames[3].origin.x + frames[3].size.width <= MARGIN + available);
                assert_eq!(
                    panel_shell::chrome_width(width, NAV_SESSIONS, compact) - panel_shell::GAP,
                    panel_shell::chrome_width(width, NAV_ACTIVITY, compact)
                );
            }
        }
    }
}
