use objc2::rc::Retained;
use objc2::{msg_send, msg_send_id, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSColor, NSLayoutAttribute as Attribute, NSStackView,
    NSStackViewDistribution, NSView,
};
use objc2_foundation::{MainThreadMarker, NSRect, NSString};

use super::native_layout::{self as ui, ScrollStack};
use super::*;

// AetherGlass rail, panel and canvas share a single geometry on both the
// frame-based list pages and Auto Layout pages.
pub(super) const EDGE: f64 = 12.0;
pub(super) const GAP: f64 = 12.0;
pub(super) const TOP: f64 = 42.0;
const RAIL: f64 = 58.0;
const EXPANDED: f64 = 212.0;
const SIDEBAR_KEY: &str = "panel.sidebarExpanded";

thread_local! {
    static COMPACT: std::cell::Cell<bool> = std::cell::Cell::new(
        crate::macos_preferences::app_defaults().is_some_and(|defaults| unsafe {
            let key = NSString::from_str(SIDEBAR_KEY);
            let preference: Option<Retained<AnyObject>> = msg_send_id![&*defaults, objectForKey: &*key];
            preference.is_some() && !msg_send![&*defaults, boolForKey: &*key]
        })
    );
}

pub(super) fn compact() -> bool {
    COMPACT.get()
}

pub(super) fn toggle_sidebar() {
    COMPACT.set(!compact());
    if let Some(defaults) = crate::macos_preferences::app_defaults() {
        unsafe {
            let _: () = msg_send![&*defaults, setBool: !compact() forKey: &*NSString::from_str(SIDEBAR_KEY)];
        }
    }
}

pub(super) fn split(nav: usize) -> bool {
    !matches!(
        nav,
        NAV_DISPLAYS
            | NAV_MACHINES
            | NAV_WINDOWS_APPS
            | NAV_APPLE_CONTAINER
            | NAV_DOCKER
            | NAV_ORBSTACK
            | NAV_ACTIVITY
            | NAV_COMMANDS
    )
}

pub(super) fn chrome_width(width: f64, nav: usize, compact: bool) -> f64 {
    let outer = 2.0 * EDGE + GAP;
    // Keep the left edge of the workspace stationary when changing pages.
    let max_rail = width - outer - GAP - LIST_MIN_WIDTH - DETAIL_MIN_WIDTH;
    let rail = if compact {
        RAIL
    } else {
        EXPANDED.min(max_rail)
    };
    outer + rail + if split(nav) { GAP } else { 0.0 }
}

pub(super) fn lens(parent: &NSView, frame: NSRect, mtm: MainThreadMarker) -> Retained<NSBox> {
    unsafe {
        let pane = NSBox::initWithFrame(mtm.alloc::<NSBox>(), frame);
        ui::surface(&pane, 24.0, if ui::solid_background() { 1.0 } else { 0.46 });
        pane.setBorderColor(&NSColor::labelColor().colorWithAlphaComponent(0.13));
        pane.setAutoresizingMask(NSAutoresizingMaskOptions::NSViewHeightSizable);
        parent.addSubview(&pane);
        pane
    }
}

pub(super) struct Shell {
    pub root: Retained<NSView>,
    pub main: Retained<NSView>,
    pub sidebar: ScrollStack,
}

pub(super) fn selection(parent: &NSView, frame: NSRect, selected: bool, mtm: MainThreadMarker) {
    if !selected {
        return;
    }
    unsafe {
        let highlight = NSBox::initWithFrame(mtm.alloc::<NSBox>(), frame);
        let accent = NSColor::controlAccentColor();
        ui::surface(&highlight, 16.0, 0.0);
        highlight.setFillColor(&accent.colorWithAlphaComponent(0.13));
        highlight.setBorderColor(&accent.colorWithAlphaComponent(0.4));
        parent.addSubview(&highlight);
    }
}

pub(super) fn style_more(popup: &NSPopUpButton) {
    unsafe {
        let _: () = msg_send![popup, setBordered: false];
        let cell: Retained<AnyObject> = msg_send_id![popup, cell];
        let _: () = msg_send![&*cell, setArrowPosition: 0usize];
        let _: () = msg_send![popup, setPullsDown: true];
        let _: () = msg_send![popup, setFont: &*NSFont::boldSystemFontOfSize(15.0)];
        let _: () = msg_send![popup, setAccessibilityLabel: &*NSString::from_str(&tr("More…"))];
    }
}

pub(super) fn empty_state(
    parent: &NSView,
    bounds: NSRect,
    icon: &str,
    title: &str,
    message: &str,
    mtm: MainThreadMarker,
) {
    let center = bounds.origin.x + bounds.size.width * 0.5;
    let mid = bounds.origin.y + bounds.size.height * 0.52;
    let width = (bounds.size.width - 64.0).clamp(100.0, 380.0);
    let left = center - width / 2.0;
    let accent = unsafe { NSColor::controlAccentColor() };
    components::symbol(
        parent,
        icon,
        &accent,
        rect(center - 32.0, mid + 12.0, 64.0, 52.0),
        36.0,
        mtm,
    );
    let heading = add_label(
        parent,
        &tr(title),
        rect(left, mid - 20.0, width, 29.0),
        mtm,
        TextStyle::Title,
    );
    let hint = add_label(
        parent,
        &tr(message),
        rect(left, mid - 85.0, width, 57.0),
        mtm,
        TextStyle::Body,
    );
    unsafe {
        heading.setAlignment(objc2_app_kit::NSTextAlignment::Center);
        hint.setAlignment(objc2_app_kit::NSTextAlignment::Center);
        hint.setTextColor(Some(&NSColor::secondaryLabelColor()));
    }
}

impl Shell {
    pub fn new(
        window: &NSWindow,
        count: usize,
        nav: usize,
        handler: *mut AnyObject,
        mtm: MainThreadMarker,
    ) -> Self {
        let (width, height) = content_size(window);
        let root = glass::backdrop(rect(0.0, 0.0, width, height), mtm);
        window_chrome(&root, handler, mtm);
        let compact = compact();
        let gap = if split(nav) { GAP } else { 0.0 };
        let inset = chrome_width(width, nav, compact) - gap - EDGE;
        let height = height - TOP - EDGE;
        let frame = rect(EDGE, EDGE, inset - GAP - EDGE, height);
        let nav_host = add_sidebar_background(&root, frame, compact, mtm);
        let sidebar = sidebar(&nav_host, count, nav, handler, compact, mtm);
        let main = framed_host(&root, rect(inset, EDGE, width - inset - EDGE, height), mtm);
        unsafe {
            main.setAutoresizingMask(
                NSAutoresizingMaskOptions::NSViewWidthSizable
                    | NSAutoresizingMaskOptions::NSViewHeightSizable,
            );
        }
        Self {
            root,
            main,
            sidebar,
        }
    }
}

fn segments(
    titles: &[&str],
    selected: usize,
    handler: *mut AnyObject,
    action: objc2::runtime::Sel,
) -> Retained<NSView> {
    unsafe {
        let control: Retained<NSView> = msg_send_id![
            objc2::runtime::AnyClass::get("NSSegmentedControl").expect("AppKit segmented control"),
            new
        ];
        let _: () = msg_send![&*control, setSegmentCount: titles.len() as isize];
        for (index, title) in titles.iter().enumerate() {
            let _: () = msg_send![&*control, setLabel: &*NSString::from_str(&tr(title)) forSegment: index as isize];
        }
        let _: () = msg_send![&*control, setSelectedSegment: selected as isize];
        let _: () = msg_send![&*control, setTarget: &*handler];
        let _: () = msg_send![&*control, setAction: Some(action)];
        control
    }
}

fn window_chrome(root: &NSView, handler: *mut AnyObject, mtm: MainThreadMarker) {
    let modes = segments(
        &["Dynamic", "Static"],
        usize::from(!glass::enabled()),
        handler,
        sel!(selectQuantumBackground:),
    );
    let description = tr("Quantum Background");
    let icon = ui::symbol("sparkles", &description, mtm);
    let controls = ui::stack(false, 7.0, mtm);
    unsafe {
        let label = NSString::from_str(&description);
        let _: () = msg_send![&*modes, setAccessibilityLabel: &*label];
        let _: () = msg_send![&*modes, setToolTip: &*label];
        let _: () = msg_send![&*modes, setControlSize: 1usize];
    }
    ui::arranged(&controls, &icon, false);
    ui::arranged(&controls, &modes, false);
    ui::attach(root, &controls);
    ui::constrain(
        &controls,
        Attribute::Trailing,
        Some((root, Attribute::Trailing)),
        -22.0,
    );
    ui::constrain(
        &controls,
        Attribute::CenterY,
        Some((root, Attribute::Top)),
        TOP * 0.5,
    );

    let credit = ui::single_line(
        "Powered by Aetherlang quantum runtime",
        TextStyle::Caption,
        mtm,
    );
    unsafe {
        let _: () = msg_send![&*credit, setFont: &*NSFont::systemFontOfSize(10.0)];
    }
    ui::attach(root, &credit);
    ui::constrain(
        &credit,
        Attribute::Trailing,
        Some((root, Attribute::Trailing)),
        -24.0,
    );
    ui::constrain(
        &credit,
        Attribute::Bottom,
        Some((root, Attribute::Bottom)),
        -8.0,
    );
}

fn rail_button(
    title: &str,
    symbol: &str,
    handler: *mut AnyObject,
    action: objc2::runtime::Sel,
    tag: usize,
    compact: bool,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    use objc2_app_kit::{
        NSCellImagePosition, NSImageSymbolConfiguration, NSLayoutConstraintOrientation as Axis,
    };
    let title = tr(title);
    let button = ui::button(&title, handler, action, tag, mtm);
    unsafe {
        let name = NSString::from_str(&title);
        let image = ui::symbol_image(symbol, &title);
        button.setBordered(false);
        button.setImage(image.as_deref());
        button.setImagePosition(if compact {
            NSCellImagePosition::NSImageOnly
        } else {
            NSCellImagePosition::NSImageLeft
        });
        button.setImageHugsTitle(true);
        button.setSymbolConfiguration(Some(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(
                if compact { 17.0 } else { 14.0 },
                0.0,
            ),
        ));
        button.setContentHuggingPriority_forOrientation(249.0, Axis::Horizontal);
        button.setContentCompressionResistancePriority_forOrientation(249.0, Axis::Horizontal);
        if !compact {
            button.setAlignment(objc2_app_kit::NSTextAlignment::Left);
            let _: () = msg_send![&*button, setLineBreakMode: 4isize];
        }
        let _: () = msg_send![&*button, setToolTip: &*name];
        let _: () = msg_send![&*button, setAccessibilityLabel: &*name];
    }
    button
}

fn nav_row(
    button: &NSButton,
    selected: bool,
    compact: bool,
    short: bool,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let row = ui::view(mtm);
    let height = match (compact, short) {
        (true, false) => 42.0,
        (true, true) | (false, false) => 35.0,
        (false, true) => 27.0,
    };
    ui::constrain(&row, Attribute::Height, None, height);
    if selected {
        unsafe {
            let pill = NSBox::initWithFrame(mtm.alloc::<NSBox>(), rect(0.0, 0.0, 1.0, 1.0));
            ui::surface(&pill, if compact { 15.0 } else { 12.0 }, 0.60);
            pill.setFillColor(&NSColor::controlAccentColor().colorWithAlphaComponent(0.17));
            pill.setBorderColor(&NSColor::controlAccentColor().colorWithAlphaComponent(0.28));
            pin_inset(&row, &pill, 1.0, 0.0);
            let accent = NSColor::controlAccentColor();
            let mark = NSBox::initWithFrame(mtm.alloc::<NSBox>(), rect(0.0, 0.0, 3.0, 16.0));
            ui::surface(&mark, 1.5, 1.0);
            mark.setFillColor(&accent);
            mark.setBorderWidth(0.0);
            ui::attach(&row, &mark);
            ui::constrain(&mark, Attribute::Width, None, 3.0);
            ui::constrain(&mark, Attribute::Height, None, 16.0);
            ui::constrain(
                &mark,
                Attribute::Leading,
                Some((&row, Attribute::Leading)),
                0.0,
            );
            ui::constrain(
                &mark,
                Attribute::CenterY,
                Some((&row, Attribute::CenterY)),
                0.0,
            );
            button.setContentTintColor(Some(&NSColor::labelColor()));
            let _: () = msg_send![button, setAccessibilitySelected: true];
        }
    }
    pin_inset(&row, button, if compact { 0.0 } else { 10.0 }, 0.0);
    row
}

fn sidebar(
    parent: &NSView,
    session_count: usize,
    selected_nav: usize,
    handler: *mut AnyObject,
    compact: bool,
    mtm: MainThreadMarker,
) -> ScrollStack {
    use objc2_app_kit::{
        NSApplication, NSBezierPath, NSCellImagePosition, NSImage, NSImageScaling,
    };
    let logo = ui::button("Cocoa-Way", handler, sel!(replayPanelOpening:), 0, mtm);
    unsafe {
        logo.setBordered(false);
        // The artwork already includes the margins used for its Dock icon.
        let icon = NSApplication::sharedApplication(mtm)
            .applicationIconImage()
            .map(|source| {
                NSImage::imageWithSize_flipped_drawingHandler(
                    NSSize {
                        width: 36.0,
                        height: 36.0,
                    },
                    false,
                    &block2::RcBlock::new(move |bounds: NSRect| {
                        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(bounds, 9.0, 9.0)
                            .addClip();
                        source.drawInRect(rect(-4.0, -4.0, 44.0, 44.0));
                        objc2::runtime::Bool::YES
                    }),
                )
            });
        logo.setImage(icon.as_deref());
        logo.setImagePosition(NSCellImagePosition::NSImageOnly);
        logo.setImageScaling(NSImageScaling::NSImageScaleProportionallyUpOrDown);
        let _: () = msg_send![&*logo, setToolTip: &*NSString::from_str(&tr("Replay Opening"))];
        let _: () =
            msg_send![&*logo, setAccessibilityLabel: &*NSString::from_str(&tr("Replay Opening"))];
    }
    ui::attach(parent, &logo);
    ui::constrain(&logo, Attribute::Width, None, 36.0);
    ui::constrain(&logo, Attribute::Height, None, 36.0);
    ui::constrain(
        &logo,
        Attribute::Top,
        Some((parent, Attribute::Top)),
        if compact { 2.0 } else { 12.0 },
    );
    if compact {
        ui::constrain(
            &logo,
            Attribute::CenterX,
            Some((parent, Attribute::CenterX)),
            0.0,
        );
    } else {
        ui::constrain(
            &logo,
            Attribute::Leading,
            Some((parent, Attribute::Leading)),
            10.0,
        );
        let brand = ui::single_line("Cocoa-Way", TextStyle::Heading, mtm);
        ui::attach(parent, &brand);
        ui::constrain(
            &brand,
            Attribute::Leading,
            Some((&logo, Attribute::Trailing)),
            6.0,
        );
        ui::constrain(
            &brand,
            Attribute::CenterY,
            Some((&logo, Attribute::CenterY)),
            0.0,
        );
    }
    let utilities = ui::stack(true, 3.0, mtm);
    ui::attach(parent, &utilities);
    let pad = if compact { 4.0 } else { 12.0 };
    ui::constrain(
        &utilities,
        Attribute::Leading,
        Some((parent, Attribute::Leading)),
        pad,
    );
    ui::constrain(
        &utilities,
        Attribute::Trailing,
        Some((parent, Attribute::Trailing)),
        -pad,
    );
    ui::constrain(
        &utilities,
        Attribute::Bottom,
        Some((parent, Attribute::Bottom)),
        -pad,
    );
    let toggle = rail_button(
        if compact {
            "Show Sidebar"
        } else {
            "Hide Sidebar"
        },
        "sidebar.left",
        handler,
        sel!(togglePanelSidebar:),
        0,
        compact,
        mtm,
    );
    let settings = rail_button(
        "Settings...",
        "gearshape",
        handler,
        sel!(openContainerSettings:),
        0,
        compact,
        mtm,
    );
    for button in [&toggle, &settings] {
        ui::constrain(
            button,
            Attribute::Height,
            None,
            if compact { 36.0 } else { 32.0 },
        );
        ui::arranged(&utilities, button, true);
    }
    let mut menu = ScrollStack::new(pad, mtm);
    let short = parent.bounds().size.height < 610.0;
    unsafe {
        menu.body.setSpacing(if short {
            7.0
        } else if compact {
            12.0
        } else {
            14.0
        });
    }
    ui::attach(parent, &menu.scroll);
    for edge in [Attribute::Leading, Attribute::Trailing] {
        ui::constrain(&menu.scroll, edge, Some((parent, edge)), 0.0);
    }
    ui::constrain(
        &menu.scroll,
        Attribute::Top,
        Some((&logo, Attribute::Bottom)),
        10.0,
    );
    ui::constrain(
        &menu.scroll,
        Attribute::Bottom,
        Some((&utilities, Attribute::Top)),
        -6.0,
    );
    let selected = match selected_nav {
        NAV_ORBSTACK => NAV_DOCKER,
        nav => nav,
    };
    for (section, entries) in [
        (
            "Workspace",
            &[
                (NAV_SESSIONS, "square.grid.2x2"),
                (NAV_RUNNING, "play.circle"),
                (NAV_WINDOWS_APPS, "gamecontroller"),
            ][..],
        ),
        (
            "Resources",
            &[
                (NAV_IMAGES, "square.stack.3d.up"),
                (NAV_VOLUMES, "externaldrive"),
                (NAV_DISPLAYS, "display.2"),
            ][..],
        ),
        (
            "Runtimes",
            &[
                (NAV_APPLE_CONTAINER, "shippingbox"),
                (NAV_MACHINES, "desktopcomputer"),
                (NAV_DOCKER, "square.stack.3d.down.right"),
            ][..],
        ),
        (
            "Diagnostics",
            &[
                (NAV_ACTIVITY, "waveform.path.ecg"),
                (NAV_COMMANDS, "terminal"),
            ][..],
        ),
    ] {
        let group = ui::stack(true, 4.0, mtm);
        if !compact {
            let heading = menu.label(&tr(section), TextStyle::Caption, mtm);
            ui::arranged(&group, &heading, true);
        }
        for &(nav, symbol) in entries {
            let button = rail_button(
                nav_title(nav),
                symbol,
                handler,
                sel!(selectContainerNav:),
                nav,
                compact,
                mtm,
            );
            if nav == NAV_SESSIONS {
                let count = tr_format(
                    "{count} saved applications",
                    &[("count", &session_count.to_string())],
                );
                let title = format!("{} · {count}", tr(nav_title(nav)));
                unsafe {
                    let _: () = msg_send![&*button, setToolTip: &*NSString::from_str(&title)];
                }
            }
            let row = nav_row(&button, nav == selected, compact, short, mtm);
            ui::arranged(&group, &row, true);
        }
        ui::arranged(&menu.body, &group, true);
    }
    menu
}

pub(super) fn summary(mtm: MainThreadMarker) -> Retained<NSStackView> {
    summary_grid(
        runtime_diagnostics(&[]).into_iter().map(|diagnostic| {
            let state = if diagnostic.name == "Tasks" {
                tr_format(
                    "{count} active",
                    &[("count", &active_task_count().to_string())],
                )
            } else {
                tr(&diagnostic.state).into_owned()
            };
            (diagnostic.name, state)
        }),
        mtm,
    )
}

fn summary_grid(
    items: impl IntoIterator<Item = (&'static str, String)>,
    mtm: MainThreadMarker,
) -> Retained<NSStackView> {
    let footer = ui::stack(false, 16.0, mtm);
    unsafe {
        footer.setDistribution(NSStackViewDistribution::FillEqually);
    }
    for (caption, state) in items {
        let item = ui::stack(true, 4.0, mtm);
        let name = ui::single_line(&tr(caption), TextStyle::Caption, mtm);
        let value = ui::single_line(&state, TextStyle::Heading, mtm);
        if caption == "Display FPS" {
            *SUMMARY_FPS_LABEL.lock().unwrap() = Some(Retained::as_ptr(&value) as usize);
        }
        ui::arranged(&item, &name, true);
        ui::arranged(&item, &value, true);
        ui::arranged(&footer, &item, false);
    }
    footer
}

pub(super) const HEADER_HEIGHT: f64 = 64.0;
pub(super) const FOOTER_HEIGHT: f64 = 78.0;

pub(super) struct WidePage {
    pub root: Retained<NSView>,
    pub sidebar: ScrollStack,
    pub content: ScrollStack,
}

impl WidePage {
    pub fn new(
        window: &NSWindow,
        session_count: usize,
        nav: usize,
        handler: *mut AnyObject,
        mtm: MainThreadMarker,
    ) -> Self {
        let Shell {
            root,
            main,
            sidebar,
        } = Shell::new(window, session_count, nav, handler, mtm);
        let frame = main.bounds();
        let surface = lens(
            &main,
            rect(
                0.0,
                FOOTER_HEIGHT,
                frame.size.width,
                frame.size.height - FOOTER_HEIGHT,
            ),
            mtm,
        );
        unsafe {
            surface.setAutoresizingMask(
                NSAutoresizingMaskOptions::NSViewWidthSizable
                    | NSAutoresizingMaskOptions::NSViewHeightSizable,
            );
        }

        let header = ui::view(mtm);
        ui::attach(&main, &header);
        for edge in [Attribute::Leading, Attribute::Trailing, Attribute::Top] {
            ui::constrain(&header, edge, Some((&main, edge)), 0.0);
        }
        ui::constrain(&header, Attribute::Height, None, HEADER_HEIGHT);
        populate_header(&header, nav, handler, mtm);

        let footer = ui::view(mtm);
        ui::attach(&main, &footer);
        for edge in [Attribute::Leading, Attribute::Trailing, Attribute::Bottom] {
            ui::constrain(&footer, edge, Some((&main, edge)), 0.0);
        }
        ui::constrain(&footer, Attribute::Height, None, FOOTER_HEIGHT);
        if nav == NAV_WINDOWS_APPS {
            let view = crate::machines::snapshot();
            let availability = |mode: crate::machines::LocalModes| {
                tr(if view.working {
                    "Checking"
                } else if (mode.session || mode.preview) && view.app_storage_error.is_none() {
                    "Ready"
                } else {
                    "Unavailable"
                }).into_owned()
            };
            let grid = summary_grid(
                [
                    ("Host architecture", crate::machines::architecture().to_owned()),
                    ("DX11 · x64", availability(view.local_modes[0])),
                    ("DX12 · x64", availability(view.local_modes[1])),
                ],
                mtm,
            );
            attach_footer(&footer, &grid);
        } else if nav == NAV_MACHINES {
            let view = crate::machines::snapshot();
            let count = |state| {
                view.rows
                    .iter()
                    .filter(|row| row.state == state && !row.busy)
                    .count()
                    .to_string()
            };
            let grid = summary_grid(
                [
                    (
                        "Host architecture",
                        crate::machines::architecture().to_owned(),
                    ),
                    ("Virtual Machines", view.rows.len().to_string()),
                    ("Running", count(crate::machines::State::Running)),
                    ("Paused", count(crate::machines::State::Paused)),
                ],
                mtm,
            );
            attach_footer(&footer, &grid);
        } else {
            populate_footer(&footer, mtm);
        }

        let content = ScrollStack::new(24.0, mtm);
        ui::attach(&main, &content.scroll);
        for edge in [Attribute::Leading, Attribute::Trailing] {
            ui::constrain(&content.scroll, edge, Some((&main, edge)), 0.0);
        }
        ui::constrain(
            &content.scroll,
            Attribute::Top,
            Some((&header, Attribute::Bottom)),
            0.0,
        );
        ui::constrain(
            &content.scroll,
            Attribute::Bottom,
            Some((&footer, Attribute::Top)),
            0.0,
        );
        Self {
            root,
            sidebar,
            content,
        }
    }

    pub fn reflow(&self) {
        unsafe { self.root.layoutSubtreeIfNeeded() };
        self.sidebar.reflow();
        self.content.reflow();
    }
}

pub(super) fn header(
    parent: &NSView,
    frame: NSRect,
    nav: usize,
    handler: *mut AnyObject,
    mtm: MainThreadMarker,
) {
    let host = framed_host(parent, frame, mtm);
    populate_header(&host, nav, handler, mtm);
}

fn tool(
    title: &str,
    symbol: &str,
    action: objc2::runtime::Sel,
    tag: usize,
    handler: *mut AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let button = rail_button(title, symbol, handler, action, tag, true, mtm);
    ui::constrain(&button, Attribute::Width, None, 32.0);
    ui::constrain(&button, Attribute::Height, None, 30.0);
    button
}

pub(super) fn populate_header(
    parent: &NSView,
    nav: usize,
    handler: *mut AnyObject,
    mtm: MainThreadMarker,
) {
    let actions = ui::stack(false, 6.0, mtm);
    let heading = ui::single_line(&tr(nav_title(nav)), TextStyle::Title, mtm);
    let primary = match nav {
        NAV_SESSIONS => Some((
            "New Application",
            "plus.circle.fill",
            sel!(addContainerSession:),
        )),
        NAV_DISPLAYS => Some((
            "Create Display",
            "plus.circle.fill",
            sel!(createManagedDisplay:),
        )),
        NAV_MACHINES => Some((
            "New Virtual Machine",
            "plus.circle.fill",
            sel!(newVirtualMachine:),
        )),
        NAV_ACTIVITY => Some(("Clear", "trash", sel!(clearContainerActivity:))),
        _ => None,
    };
    if let Some((title, symbol, action)) = primary {
        let button = tool(title, symbol, action, 0, handler, mtm);
        if nav != NAV_ACTIVITY {
            unsafe {
                button.setContentTintColor(Some(&NSColor::controlAccentColor()));
                button.setSymbolConfiguration(Some(
                    &objc2_app_kit::NSImageSymbolConfiguration::configurationWithPointSize_weight(
                        21.0, 0.0,
                    ),
                ));
            }
        }
        ui::arranged(&actions, &button, false);
    }
    let reload = tool(
        "Reload",
        "arrow.clockwise",
        sel!(reloadContainerMode:),
        0,
        handler,
        mtm,
    );
    ui::arranged(&actions, &reload, false);
    let toolbar = ui::toolbar(&heading, &actions, mtm);
    ui::attach(parent, &toolbar);
    ui::constrain(
        &toolbar,
        Attribute::Leading,
        Some((parent, Attribute::Leading)),
        20.0,
    );
    ui::constrain(
        &toolbar,
        Attribute::Trailing,
        Some((parent, Attribute::Trailing)),
        -20.0,
    );
    ui::constrain(
        &toolbar,
        Attribute::CenterY,
        Some((parent, Attribute::CenterY)),
        0.0,
    );
}

pub(super) fn footer(parent: &NSView, frame: NSRect, mtm: MainThreadMarker) {
    let host = framed_host(parent, frame, mtm);
    populate_footer(&host, mtm);
    unsafe {
        host.setAutoresizingMask(NSAutoresizingMaskOptions::NSViewWidthSizable);
    }
}

pub(super) fn populate_footer(parent: &NSView, mtm: MainThreadMarker) {
    attach_footer(parent, &summary(mtm));
}

fn attach_footer(parent: &NSView, footer: &NSStackView) {
    ui::attach(parent, footer);
    ui::constrain(
        footer,
        Attribute::Leading,
        Some((parent, Attribute::Leading)),
        20.0,
    );
    ui::constrain(
        footer,
        Attribute::Trailing,
        Some((parent, Attribute::Trailing)),
        -20.0,
    );
    ui::constrain(footer, Attribute::Top, Some((parent, Attribute::Top)), 12.0);
}

pub(super) fn framed_host(
    parent: &NSView,
    frame: NSRect,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let host = ui::view(mtm);
    unsafe {
        host.setFrame(frame);
        parent.addSubview(&host);
    }
    host
}

pub(super) fn detail_header(
    parent: &NSView,
    frame: NSRect,
    selected_tab: usize,
    application: bool,
    active_index: Option<usize>,
    handler: *mut AnyObject,
    mtm: MainThreadMarker,
) {
    let host = framed_host(parent, frame, mtm);
    if !application {
        let heading = ui::single_line(&tr("Details"), TextStyle::Title, mtm);
        ui::attach(&host, &heading);
        ui::constrain(
            &heading,
            Attribute::Leading,
            Some((&host, Attribute::Leading)),
            20.0,
        );
        ui::constrain(
            &heading,
            Attribute::CenterY,
            Some((&host, Attribute::CenterY)),
            0.0,
        );
        return;
    }
    let tabs = segments(
        &["Overview", "Logs", "Terminal", "Files"],
        selected_tab.min(3),
        handler,
        sel!(selectContainerNativeTab:),
    );
    let toolbar = ui::stack(false, 12.0, mtm);
    ui::arranged(&toolbar, &tabs, false);
    if let Some(index) = active_index {
        let terminal = tool(
            "New Terminal",
            "terminal",
            sel!(openContainerTerminal:),
            index,
            handler,
            mtm,
        );
        bind_profile_control(&terminal, index);
        ui::arranged(&toolbar, &terminal, false);
    }
    pin_inset(&host, &toolbar, 20.0, 10.0);
}

pub(super) fn pin_inset(parent: &NSView, child: &NSView, horizontal: f64, vertical: f64) {
    ui::attach(parent, child);
    ui::constrain(
        child,
        Attribute::Leading,
        Some((parent, Attribute::Leading)),
        horizontal,
    );
    ui::constrain(
        child,
        Attribute::Trailing,
        Some((parent, Attribute::Trailing)),
        -horizontal,
    );
    ui::constrain(
        child,
        Attribute::Top,
        Some((parent, Attribute::Top)),
        vertical,
    );
    ui::constrain(
        child,
        Attribute::Bottom,
        Some((parent, Attribute::Bottom)),
        -vertical,
    );
}
