//! macOS native app-menu integration.
//!
//! Installs:  [Cocoa-Way]  [Connections ▾]
//! into NSApplication's main menu.
//!
//! "Connections" menu:
//!   - "Connect to Machine…"  → shows a quick-connect dialog
//!   - separator
//!   - saved connections from ~/.config/cocoa-way/connections.toml

use std::{cell::RefCell, sync::Mutex};

use objc2::declare_class;
use objc2::mutability::MainThreadOnly;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{ClassType, DeclaredClass, msg_send, msg_send_id, sel};
use objc2_app_kit::{
    NSAlert, NSApplication, NSEventModifierFlags, NSImage, NSMenu, NSMenuItem, NSStatusBar,
    NSStatusItem, NSVariableStatusItemLength, NSWorkspace,
};
use objc2_foundation::{MainThreadMarker, NSData, NSString, NSURL};

use crate::apple_runtime::{Version, version_text};
use crate::connections::Connection;
use crate::container_sessions::ContainerSession;
use crate::event_loop_signal::Sender;
use crate::i18n::{tr, tr_format};
use crate::messages::CompositorMessage;

mod brand;

// ── Global channel sender ─────────────────────────────────────────────────────
static SENDER: Mutex<Option<Sender<CompositorMessage>>> = Mutex::new(None);

#[derive(Default)]
struct DesktopBackgroundMenuState {
    active: bool,
    items: Vec<Retained<NSMenuItem>>,
}

#[derive(Default)]
struct NativeMenuState {
    handler: Option<Retained<MenuHandler>>,
    status_item: Option<Retained<NSStatusItem>>,
    machines: Option<Retained<NSMenu>>,
    machine_actions: Vec<(isize, crate::machines::Request)>,
    machine_tag: isize,
    update_item: Option<Retained<NSMenuItem>>,
    update: Option<Version>,
}

thread_local! {
    static DESKTOP_BACKGROUND_MENU: RefCell<DesktopBackgroundMenuState> =
        RefCell::new(DesktopBackgroundMenuState::default());
    static NATIVE_MENU: RefCell<NativeMenuState> = RefCell::new(NativeMenuState::default());
}

/// Sync only after the event loop knows the actual mode state, including a
/// cancelled/failed toggle or pre-close restore. Preserved across menu reloads.
pub fn set_desktop_background_active(active: bool) {
    if MainThreadMarker::new().is_none() {
        log::error!("Desktop background menu state requires the AppKit main thread");
        return;
    }
    DESKTOP_BACKGROUND_MENU.with(|state| {
        let mut state = state.borrow_mut();
        state.active = active;
        for item in &state.items {
            unsafe {
                let _: () = msg_send![&**item, setState: isize::from(active)];
            }
        }
    });
}

fn send(msg: CompositorMessage) {
    if let Ok(g) = SENDER.lock() {
        if let Some(tx) = g.as_ref() {
            let _ = tx.send(msg);
        }
    }
}

fn sender() -> Option<Sender<CompositorMessage>> {
    SENDER.lock().ok().and_then(|g| g.as_ref().cloned())
}

// ── ObjC handler class ────────────────────────────────────────────────────────
declare_class!(
    pub struct MenuHandler;

    unsafe impl ClassType for MenuHandler {
        type Super = NSObject;
        type Mutability = MainThreadOnly;
        const NAME: &'static str = "CocoaWayMenuHandler";
    }

    impl DeclaredClass for MenuHandler {
        type Ivars = ();
    }

    unsafe impl MenuHandler {
        /// "Connect to Machine…" — shows a quick-connect NSAlert dialog.
        #[method(quickConnect:)]
        fn quick_connect(&self, _sender: &AnyObject) {
            activate_application();
            unsafe { show_quick_connect_dialog(); }
        }

        /// Connects to a saved machine. The NSMenuItem tag = index into connections list.
        #[method(connectMachine:)]
        fn connect_machine(&self, sender: &AnyObject) {
            let tag: isize = unsafe { msg_send![sender, tag] };
            send(CompositorMessage::Connect(tag as usize));
        }

        #[method(disconnectClassicConnections:)]
        fn disconnect_classic_connections(&self, _sender: &AnyObject) {
            send(CompositorMessage::DisconnectClassicConnections);
        }

        #[method(openContainerMode:)]
        fn open_container_mode(&self, _sender: &AnyObject) {
            let Some(tx) = sender() else {
                return;
            };
            // Menu actions are delivered on the main thread.
            let mtm = unsafe { MainThreadMarker::new_unchecked() };
            activate_application();
            crate::container_mode::show(tx, mtm);
        }

        #[method(openApplications:)]
        fn open_applications(&self, _sender: &AnyObject) {
            open_panel(crate::container_mode::PanelPage::Applications);
        }

        #[method(openDisplays:)]
        fn open_displays(&self, _sender: &AnyObject) {
            open_panel(crate::container_mode::PanelPage::Displays);
        }

        #[method(openMachines:)]
        fn open_machines(&self,_sender:&AnyObject){
            open_panel(crate::container_mode::PanelPage::Machines);
        }

        #[method(openWindowsApps:)]
        fn open_windows_apps(&self, _sender: &AnyObject) {
            open_panel(crate::container_mode::PanelPage::WindowsApps);
        }

        #[method(openPreviewGuide:)]
        fn open_preview_guide(&self, _sender: &AnyObject) {
            if crate::startup::is_developer_preview() {
                if let Some(mtm) = MainThreadMarker::new() {
                    show_preview_guide(mtm);
                }
            }
        }

        #[method(machineShortcut:)]
        fn machine_shortcut(&self,sender:&AnyObject){
            let tag:isize=unsafe{msg_send![sender,tag]};
            let request=NATIVE_MENU.with(|state|state.borrow().machine_actions.iter()
                .find(|(key,_)|*key==tag).map(|(_,request)|request.clone()));
            if !request.is_some_and(|req|crate::machines::request(req).is_ok()) {
                open_panel(crate::container_mode::PanelPage::Machines);
            }
        }

        #[method(quitCocoaWay:)]
        fn quit_cocoa_way(&self, _sender: &AnyObject) {
            let Some(mtm) = MainThreadMarker::new() else { return };
            let view = crate::machines::snapshot();
            if view.needs_quit_confirmation() {
                let confirmed = if view.preview_busy() {
                    confirm_quit_preview(mtm)
                } else {
                    crate::container_mode::confirm_quit_machines()
                };
                if !confirmed {
                    return;
                }
            }
            unsafe { NSApplication::sharedApplication(mtm).terminate(None); }
        }

        #[method(openDiagnostics:)]
        fn open_diagnostics(&self, _sender: &AnyObject) {
            open_panel(crate::container_mode::PanelPage::Diagnostics);
        }

        #[method(openSettings:)]
        fn open_settings(&self, _sender: &AnyObject) {
            // AppKit delivers menu actions on the main thread.
            activate_application();
            crate::container_mode::show_settings();
        }

        #[method(viewAppRelease:)]
        fn view_app_release(&self, _sender: &AnyObject) {
            let Some(version) = NATIVE_MENU.with(|s| s.borrow().update) else { return };
            let page = crate::app_update::release_page(version);
            let opened = unsafe {
                NSURL::URLWithString(&NSString::from_str(&page))
                    .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url))
            };
            if !opened {
                log::warn!("Cannot open the Cocoa-Way release page");
            }
        }

        #[method(hideAppRelease:)]
        fn hide_app_release(&self, _sender: &AnyObject) {
            dismiss_update();
        }

        #[method(skipAppRelease:)]
        fn skip_app_release(&self, _sender: &AnyObject) {
            if let Some(version) = NATIVE_MENU.with(|s| s.borrow().update) {
                crate::app_update::skip(version);
            }
            dismiss_update();
        }

        #[method(disableAppUpdates:)]
        fn disable_app_updates(&self, _sender: &AnyObject) {
            crate::app_update::set_enabled(false);
            dismiss_update();
        }

        #[method(checkEnvironment:)]
        fn check_environment(&self, _sender: &AnyObject) {
            activate_application();
            if let Some(tx) = sender() {
                let mtm = unsafe { MainThreadMarker::new_unchecked() };
                crate::container_mode::show_startup_diagnostics(tx, mtm);
            }
        }

        #[method(newDisplayWindow:)]
        fn new_display_window(&self, _sender: &AnyObject) {
            send(CompositorMessage::CreateManagedDisplay(None));
        }

        #[method(openDiagnosticLogs:)]
        fn open_diagnostic_logs(&self, _sender: &AnyObject) {
            open_diagnostic_logs();
        }

        #[method(hideDefaultDisplay:)]
        fn hide_default_display(&self, _sender: &AnyObject) {
            send(CompositorMessage::HideDefaultDisplay);
        }

        #[method(showDefaultDisplay:)]
        fn show_default_display(&self, _sender: &AnyObject) {
            send(CompositorMessage::ShowDefaultDisplay);
        }

        #[method(toggleDesktopBackground:)]
        fn toggle_desktop_background(&self, _sender: &AnyObject) {
            send(CompositorMessage::ToggleDesktopBackground);
        }

        #[method(restoreDesktopWindow:)]
        fn restore_desktop_window(&self, _sender: &AnyObject) {
            send(CompositorMessage::RestoreDesktopWindow);
        }

        #[method(startContainerSession:)]
        fn start_container_session(&self, sender: &AnyObject) {
            let payload: Option<Retained<NSString>> = unsafe { msg_send_id![sender, representedObject] };
            let Some(payload) = payload else { return; };
            let Ok(target) = serde_json::from_str::<crate::container_sessions::ProfileActionTarget>(&payload.to_string()) else { return; };
            send(CompositorMessage::StartContainerSessionIfCurrent {
                profile_id: target.id,
                signature: target.signature,
            });
        }

        /// Toggles HiDPI rendering.
        #[method(toggleHiDpi:)]
        fn toggle_hidpi(&self, sender: &AnyObject) {
            let cur: isize = unsafe { msg_send![sender, state] };
            let next: isize = if cur == 1 { 0 } else { 1 };
            unsafe { let _: () = msg_send![sender, setState: next]; }
            send(CompositorMessage::ToggleHiDpi);
        }
    }
);

fn preview_guide_path(executable: &std::path::Path) -> Option<std::path::PathBuf> {
    let bin = executable.parent()?;
    let contents = bin.parent()?;
    if !bin.ends_with("Contents/MacOS") || contents.parent()?.extension()? != "app" {
        return None;
    }
    Some(contents.join("Resources/Developer Preview.html"))
}

pub(crate) fn show_preview_guide(mtm: MainThreadMarker) {
    let guide = std::env::current_exe()
        .ok()
        .and_then(|exe| preview_guide_path(&exe))
        .filter(|path| path.symlink_metadata().is_ok_and(|meta| meta.is_file()));
    unsafe {
        if let Some(path) = guide.as_deref().and_then(std::path::Path::to_str) {
            let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(path), false);
            if NSWorkspace::sharedWorkspace().openURL(&url) {
                return;
            }
        }
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&tr(
            "Could not open the Developer Preview Guide",
        )));
        alert.setInformativeText(&NSString::from_str(&tr(
            "Check that Developer Preview.html is in the app's Contents/Resources folder.",
        )));
        alert.addButtonWithTitle(&NSString::from_str(&tr("OK")));
        alert.runModal();
    }
}

fn activate_application() {
    if let Some(mtm) = MainThreadMarker::new() {
        unsafe {
            NSApplication::sharedApplication(mtm).activate();
        }
    }
}

pub(crate) fn open_panel(page: crate::container_mode::PanelPage) {
    let Some(tx) = sender() else {
        return;
    };
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    activate_application();
    crate::container_mode::show_page(tx, mtm, page);
}

fn open_diagnostic_logs() {
    let Some(path) = crate::startup::log_directory() else {
        return;
    };
    if let Err(error) = crate::startup::prepare_private_directory(&path) {
        log::error!("Could not open diagnostic logs: {error}");
        return;
    }
    if let Err(error) = std::process::Command::new("/usr/bin/open")
        .arg(&path)
        .spawn()
    {
        log::error!("Could not open {}: {error}", path.display());
    }
}

pub fn remove_status_item(mtm: MainThreadMarker) {
    brand::detach(mtm);
    NATIVE_MENU.with(|state| {
        let mut state = state.borrow_mut();
        if let Some(item) = state.status_item.take() {
            unsafe {
                NSStatusBar::systemStatusBar().removeStatusItem(&item);
            }
        }
        state.handler = None;
        state.machines = None;
        state.machine_actions.clear();
        state.update_item = None;
        state.update = None;
    });
}

// ── Quick-connect dialog ──────────────────────────────────────────────────────

/// Shows a compact form for the same SSH path exposed by run_waypipe.sh.
/// The connection is sent back to the compositor loop so its child is tracked.
unsafe fn show_quick_connect_dialog() {
    use objc2_app_kit::{NSAlert, NSButton, NSSecureTextField, NSTextField, NSView};
    use objc2_foundation::NSRect;

    let mtm = unsafe { MainThreadMarker::new_unchecked() };

    let alert: Retained<NSAlert> = msg_send_id![NSAlert::class(), new];
    let _: () =
        msg_send![&*alert, setMessageText: &*NSString::from_str(&tr("Connect to Remote Machine"))];
    let _: () = msg_send![&*alert, setInformativeText:
        &*NSString::from_str(&tr("Enter the SSH host and Wayland app. Saved entries appear in Connections; passwords are never stored."))];

    // Accessory view containing host, password, app, and an optional display slot.
    // NSView origin is bottom-left, so y increases upward.
    let frame = NSRect {
        origin: objc2_foundation::NSPoint { x: 0.0, y: 0.0 },
        size: objc2_foundation::NSSize {
            width: 340.0,
            height: 224.0,
        },
    };
    let view: Retained<NSView> = msg_send_id![
        msg_send_id![NSView::class(), alloc],
        initWithFrame: frame
    ];

    // Optional friendly name for a reusable connection.
    let name_frame = NSRect {
        origin: objc2_foundation::NSPoint { x: 0.0, y: 188.0 },
        size: objc2_foundation::NSSize {
            width: 340.0,
            height: 28.0,
        },
    };
    let name_field: Retained<NSTextField> = msg_send_id![
        msg_send_id![NSTextField::class(), alloc],
        initWithFrame: name_frame
    ];
    let _: () = msg_send![&*name_field, setPlaceholderString:
        &*NSString::from_str(&tr("Connection name (defaults to user@host)"))];

    // SSH target: user@host
    let host_frame = NSRect {
        origin: objc2_foundation::NSPoint { x: 0.0, y: 152.0 },
        size: objc2_foundation::NSSize {
            width: 340.0,
            height: 28.0,
        },
    };
    let host_field: Retained<NSTextField> = msg_send_id![
        msg_send_id![NSTextField::class(), alloc],
        initWithFrame: host_frame
    ];
    let _: () = msg_send![&*host_field, setPlaceholderString:
        &*NSString::from_str("user@hostname-or-IP")];

    // Middle field: password (masked)
    let pass_frame = NSRect {
        origin: objc2_foundation::NSPoint { x: 0.0, y: 116.0 },
        size: objc2_foundation::NSSize {
            width: 340.0,
            height: 28.0,
        },
    };
    let pass_field: Retained<NSSecureTextField> = msg_send_id![
        msg_send_id![NSSecureTextField::class(), alloc],
        initWithFrame: pass_frame
    ];
    let _: () = msg_send![&*pass_field, setPlaceholderString:
        &*NSString::from_str(&tr("Password (leave blank to use SSH key)"))];

    // Bottom field: app to launch
    let prog_frame = NSRect {
        origin: objc2_foundation::NSPoint { x: 0.0, y: 80.0 },
        size: objc2_foundation::NSSize {
            width: 340.0,
            height: 28.0,
        },
    };
    let prog_field: Retained<NSTextField> = msg_send_id![
        msg_send_id![NSTextField::class(), alloc],
        initWithFrame: prog_frame
    ];
    let _: () = msg_send![&*prog_field, setPlaceholderString:
        &*NSString::from_str(&tr("App to launch (e.g. niri or foot)"))];

    let display_frame = NSRect {
        origin: objc2_foundation::NSPoint { x: 0.0, y: 44.0 },
        size: objc2_foundation::NSSize {
            width: 340.0,
            height: 28.0,
        },
    };
    let display_field: Retained<NSTextField> = msg_send_id![
        msg_send_id![NSTextField::class(), alloc],
        initWithFrame: display_frame
    ];
    let _: () = msg_send![&*display_field, setPlaceholderString:
        &*NSString::from_str(&tr("Display slot (blank or default; e.g. display-1)"))];

    let save_button = unsafe {
        NSButton::checkboxWithTitle_target_action(
            &NSString::from_str(&tr("Save this connection for later")),
            None,
            None,
            mtm,
        )
    };
    let _: () = msg_send![&*save_button, setFrame: NSRect {
        origin: objc2_foundation::NSPoint { x: 0.0, y: 4.0 },
        size: objc2_foundation::NSSize { width: 340.0, height: 28.0 },
    }];

    let _: () = msg_send![&*view, addSubview: &*name_field];
    let _: () = msg_send![&*view, addSubview: &*host_field];
    let _: () = msg_send![&*view, addSubview: &*pass_field];
    let _: () = msg_send![&*view, addSubview: &*prog_field];
    let _: () = msg_send![&*view, addSubview: &*display_field];
    let _: () = msg_send![&*view, addSubview: &*save_button];
    let _: () = msg_send![&*alert, setAccessoryView: &*view];

    let _: Retained<NSObject> = msg_send_id![&*alert, addButtonWithTitle:
        &*NSString::from_str(&tr("Connect"))];
    let _: Retained<NSObject> = msg_send_id![&*alert, addButtonWithTitle:
        &*NSString::from_str(&tr("Cancel"))];

    // Make the first field the initial responder
    let _: () = msg_send![&*alert, layout];
    let _win: Retained<NSObject> = msg_send_id![&*alert, window];
    let response: isize = msg_send![&*alert, runModal];
    // NSAlertFirstButtonReturn = 1000
    if response == 1000 {
        let name_ns: Retained<NSString> = msg_send_id![&*name_field, stringValue];
        let host_ns: Retained<NSString> = msg_send_id![&*host_field, stringValue];
        let pass_ns: Retained<NSString> = msg_send_id![&*pass_field, stringValue];
        let prog_ns: Retained<NSString> = msg_send_id![&*prog_field, stringValue];
        let display_ns: Retained<NSString> = msg_send_id![&*display_field, stringValue];
        let name_str = name_ns.to_string().trim().to_string();
        let host_str = host_ns.to_string().trim().to_string();
        let pass_str = pass_ns.to_string();
        let prog_str = prog_ns.to_string().trim().to_string();
        let display_str = display_ns.to_string().trim().to_string();
        let save_state: isize = msg_send![&*save_button, state];
        if !host_str.is_empty() {
            let (user, host_addr) = if let Some(idx) = host_str.find('@') {
                (
                    Some(host_str[..idx].to_string()),
                    host_str[idx + 1..].to_string(),
                )
            } else {
                (None, host_str.clone())
            };
            log::info!("Quick-connect: {} app={}", host_str, prog_str);
            let conn = crate::connections::Connection {
                name: if name_str.is_empty() {
                    host_str
                } else {
                    name_str
                },
                conn_type: "ssh".to_string(),
                host: Some(host_addr),
                user,
                port: None,
                identity: None,
                socket: None,
                app: if prog_str.is_empty() {
                    None
                } else {
                    Some(prog_str)
                },
                display: if display_str.is_empty() {
                    None
                } else {
                    Some(display_str)
                },
                compression: None,
                password: if pass_str.is_empty() {
                    None
                } else {
                    Some(pass_str)
                },
                waypipe_path: None,
            };
            if save_state == 1 {
                match crate::connections::save_connection(&conn) {
                    Ok(_) => {
                        log::info!("Saved connection '{}'", conn.name);
                        send(CompositorMessage::ReloadMenu);
                    }
                    Err(error) => show_connection_save_error(&error, mtm),
                }
            }
            send(CompositorMessage::ConnectMachine(conn));
        } else {
            show_connection_error(&tr("Enter a hostname or IP address."), mtm);
        }
    }
}

fn confirm_quit_preview(mtm: MainThreadMarker) -> bool {
    unsafe {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&tr("Quit Cocoa-Way?")));
        alert.setInformativeText(&NSString::from_str(&tr(
            "Quitting stops the preview and all virtual machines, including paused ones. To keep local saves, exit the game first. Unsaved changes may be lost.",
        )));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Cancel")));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Quit Cocoa-Way")));
        alert.runModal() == 1001
    }
}

pub fn show_connection_error(message: &str, mtm: MainThreadMarker) {
    unsafe {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&tr("Connection Failed")));
        alert.setInformativeText(&NSString::from_str(message));
        alert.addButtonWithTitle(&NSString::from_str(&tr("OK")));
        alert.runModal();
    }
}

pub fn show_startup_error(message: &str, mtm: MainThreadMarker) {
    unsafe {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&tr("Cocoa-Way Could Not Start")));
        let detail = crate::startup::log_directory().map_or_else(
            || message.to_string(),
            |path| {
                tr_format(
                    "{message}\n\nDiagnostic logs: {path}",
                    &[("message", message), ("path", &path.display().to_string())],
                )
            },
        );
        alert.setInformativeText(&NSString::from_str(&detail));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Quit")));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Open Diagnostic Logs")));
        if alert.runModal() == 1001 {
            open_diagnostic_logs();
        }
    }
}

fn show_connection_save_error(message: &str, mtm: MainThreadMarker) {
    unsafe {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&tr("Could Not Save Connection")));
        alert.setInformativeText(&NSString::from_str(message));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Continue Without Saving")));
        alert.runModal();
    }
}

pub(crate) fn app_icon(mtm: MainThreadMarker) -> Option<Retained<NSImage>> {
    thread_local! {
        static ICON: std::cell::OnceCell<Option<Retained<NSImage>>> = const { std::cell::OnceCell::new() };
    }
    ICON.with(|icon| {
        icon.get_or_init(|| {
            let data = NSData::with_bytes(include_bytes!("../assets/AppIcon.icns"));
            NSImage::initWithData(mtm.alloc::<NSImage>(), &data)
        })
        .clone()
    })
}

fn install_application_icon(app: &NSApplication, mtm: MainThreadMarker) {
    match app_icon(mtm) {
        Some(icon) => unsafe { app.setApplicationIconImage(Some(&icon)) },
        None => log::warn!("Failed to decode the embedded Cocoa-Way app icon"),
    }
}

// ── Helper ────────────────────────────────────────────────────────────────────

unsafe fn label_item(title: &str, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &NSString::from_str(title),
            None,
            &NSString::from_str(""),
        )
    }
}

// ── Public setup ──────────────────────────────────────────────────────────────

/// Rebuild localized menus after a language change without changing preferences.
pub fn refresh_localized_menu(mtm: MainThreadMarker) {
    let Some(tx) = sender() else {
        return;
    };
    setup_menu(
        &crate::connections::load_connections(),
        &crate::container_sessions::load_sessions(),
        tx,
        mtm,
    );
}

unsafe fn menu_action_state(menu: &NSMenu, action: objc2::runtime::Sel) -> Option<isize> {
    unsafe {
        for index in 0..menu.numberOfItems() {
            let Some(item) = menu.itemAtIndex(index) else {
                continue;
            };
            if item.action() == Some(action) {
                return Some(msg_send![&*item, state]);
            }
            if let Some(submenu) = item.submenu() {
                if let Some(state) = menu_action_state(&submenu, action) {
                    return Some(state);
                }
            }
        }
    }
    None
}

/// Build and install the custom NSApplication main menu.
/// Must be called on the main thread after winit's `applicationDidFinishLaunching`.
pub fn setup_menu(
    connections: &[Connection],
    container_sessions: &[ContainerSession],
    sender: Sender<CompositorMessage>,
    mtm: MainThreadMarker,
) {
    *SENDER.lock().unwrap() = Some(sender);

    unsafe {
        let handler = NATIVE_MENU.with(|state| {
            state
                .borrow_mut()
                .handler
                .get_or_insert_with(|| msg_send_id![MenuHandler::class(), new])
                .clone()
        });

        let app = NSApplication::sharedApplication(mtm);
        // Read the current item by selector, not its potentially translated title.
        let hidpi_state = app
            .mainMenu()
            .and_then(|menu| menu_action_state(&menu, sel!(toggleHiDpi:)))
            .unwrap_or(0);
        if NATIVE_MENU.with(|state| state.borrow().status_item.is_none()) {
            install_application_icon(&app, mtm);
        }
        let root = NSMenu::new(mtm);

        // ── 1. App menu ("Cocoa-Way") ─────────────────────────────────────────
        let app_item = NSMenuItem::new(mtm);
        let app_menu = NSMenu::new(mtm);
        let settings = action_item(&tr("Settings..."), sel!(openSettings:), &handler, mtm);
        settings.setKeyEquivalent(&NSString::from_str(","));
        settings.setKeyEquivalentModifierMask(NSEventModifierFlags::NSEventModifierFlagCommand);
        app_menu.addItem(&settings);
        app_menu.addItem(&NSMenuItem::separatorItem(mtm));
        let quit = NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &NSString::from_str(&tr("Quit Cocoa-Way")),
            Some(sel!(quitCocoaWay:)),
            &NSString::from_str("q"),
        );
        quit.setTarget(Some(&handler));
        app_menu.addItem(&quit);
        app_item.setSubmenu(Some(&app_menu));
        root.addItem(&app_item);

        // ── 2. Connections menu ───────────────────────────────────────────────
        let conn_item = label_item(&tr("Connections"), mtm);
        let conn_menu = NSMenu::initWithTitle(
            mtm.alloc::<NSMenu>(),
            &NSString::from_str(&tr("Connections")),
        );

        // "Connect to Machine…" dialog item (always present)
        let quick = NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &NSString::from_str(&tr("Connect to Machine…")),
            Some(sel!(quickConnect:)),
            &NSString::from_str("n"),
        );
        let _: () = msg_send![&*quick, setTarget: &*handler];
        conn_menu.addItem(&quick);
        conn_menu.addItem(&NSMenuItem::separatorItem(mtm));

        // Saved connections
        if connections.is_empty() {
            let ph = label_item(&tr("No saved connections — use 'Connect to Machine…'"), mtm);
            let _: () = msg_send![&*ph, setEnabled: false];
            conn_menu.addItem(&ph);
        } else {
            for (i, conn) in connections.iter().enumerate() {
                let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                    mtm.alloc::<NSMenuItem>(),
                    &NSString::from_str(&conn.name),
                    Some(sel!(connectMachine:)),
                    &NSString::from_str(""),
                );
                let _: () = msg_send![&*item, setTag: i as isize];
                let _: () = msg_send![&*item, setTarget: &*handler];
                conn_menu.addItem(&item);
            }
        }
        conn_menu.addItem(&NSMenuItem::separatorItem(mtm));
        let disconnect = NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &NSString::from_str(&tr("Disconnect Classic Connections")),
            Some(sel!(disconnectClassicConnections:)),
            &NSString::from_str(""),
        );
        let _: () = msg_send![&*disconnect, setTarget: &*handler];
        conn_menu.addItem(&disconnect);
        conn_item.setSubmenu(Some(&conn_menu));
        root.addItem(&conn_item);

        // ── 3. Container menu ─────────────────────────────────────────────────
        let container_item = label_item(&tr("Container"), mtm);
        let container_menu =
            NSMenu::initWithTitle(mtm.alloc::<NSMenu>(), &NSString::from_str(&tr("Container")));

        let open_container = NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &NSString::from_str(&tr("Open Container Mode…")),
            Some(sel!(openContainerMode:)),
            &NSString::from_str(""),
        );
        let _: () = msg_send![&*open_container, setTarget: &*handler];
        container_menu.addItem(&open_container);
        container_menu.addItem(&action_item(
            &tr("Virtual Machines..."),
            sel!(openMachines:),
            &handler,
            mtm,
        ));
        container_menu.addItem(&action_item(
            &tr("Windows Apps..."),
            sel!(openWindowsApps:),
            &handler,
            mtm,
        ));
        container_menu.addItem(&NSMenuItem::separatorItem(mtm));

        if container_sessions.is_empty() {
            let ph = label_item(&tr("No container sessions configured"), mtm);
            let _: () = msg_send![&*ph, setEnabled: false];
            container_menu.addItem(&ph);
        } else {
            for (i, session) in container_sessions.iter().enumerate() {
                let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                    mtm.alloc::<NSMenuItem>(),
                    &NSString::from_str(&session.name),
                    Some(sel!(startContainerSession:)),
                    &NSString::from_str(""),
                );
                let _: () = msg_send![&*item, setTag: i as isize];
                let _: () = msg_send![&*item, setRepresentedObject:
                    &*NSString::from_str(&serde_json::to_string(&crate::container_sessions::ProfileActionTarget::capture(session)).unwrap())];
                let _: () = msg_send![&*item, setTarget: &*handler];
                container_menu.addItem(&item);
            }
        }

        container_item.setSubmenu(Some(&container_menu));
        root.addItem(&container_item);

        // ── 4. View menu ──────────────────────────────────────────────────────
        let view_item = label_item(&tr("View"), mtm);
        let view_menu =
            NSMenu::initWithTitle(mtm.alloc::<NSMenu>(), &NSString::from_str(&tr("View")));
        let new_display = action_item(
            &tr("New Display Window"),
            sel!(newDisplayWindow:),
            &handler,
            mtm,
        );
        view_menu.addItem(&new_display);
        let show_display = NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &NSString::from_str(&tr("Show Default Display")),
            Some(sel!(showDefaultDisplay:)),
            &NSString::from_str("1"),
        );
        let _: () = msg_send![&*show_display, setTarget: &*handler];
        view_menu.addItem(&show_display);
        view_menu.addItem(&NSMenuItem::separatorItem(mtm));
        let hidpi = NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &NSString::from_str(&tr("HiDPI Display")),
            Some(sel!(toggleHiDpi:)),
            &NSString::from_str(""),
        );
        let _: () = msg_send![&*hidpi, setState: hidpi_state];
        let _: () = msg_send![&*hidpi, setTarget: &*handler];
        view_menu.addItem(&hidpi);
        view_menu.addItem(&NSMenuItem::separatorItem(mtm));
        let desktop_background = NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &NSString::from_str(&tr("Use Desktop Background (Experimental)")),
            Some(sel!(toggleDesktopBackground:)),
            &NSString::from_str(""),
        );
        let _: () = msg_send![&*desktop_background, setTarget: &*handler];
        DESKTOP_BACKGROUND_MENU.with(|state| {
            let mut state = state.borrow_mut();
            let _: () = msg_send![&*desktop_background, setState: isize::from(state.active)];
            state.items = vec![desktop_background.clone()];
        });
        view_menu.addItem(&desktop_background);
        let restore_desktop = NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &NSString::from_str(&tr("Restore Desktop Window")),
            Some(sel!(restoreDesktopWindow:)),
            &NSString::from_str("b"),
        );
        restore_desktop.setKeyEquivalentModifierMask(
            NSEventModifierFlags::NSEventModifierFlagCommand
                | NSEventModifierFlags::NSEventModifierFlagOption,
        );
        let _: () = msg_send![&*restore_desktop, setTarget: &*handler];
        // Keep the escape action available even when desktop mode is off.
        let _: () = msg_send![&*restore_desktop, setEnabled: true];
        view_menu.addItem(&restore_desktop);
        view_item.setSubmenu(Some(&view_menu));
        root.addItem(&view_item);

        app.setMainMenu(Some(&root));
        install_status_menu(connections, container_sessions, &handler, mtm);
    }
}

unsafe fn action_item(
    title: &str,
    action: objc2::runtime::Sel,
    handler: &MenuHandler,
    mtm: MainThreadMarker,
) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &NSString::from_str(title),
            Some(action),
            &NSString::from_str(""),
        )
    };
    unsafe {
        item.setTarget(Some(handler));
    }
    item
}

fn dismiss_update() {
    if let Some(mtm) = MainThreadMarker::new() {
        set_update(None, mtm);
    }
}

/// Keep the menu-bar-only startup model: no modal alert, focus or new window.
pub(crate) fn set_update(version: Option<Version>, mtm: MainThreadMarker) {
    let (item, status) = NATIVE_MENU.with(|state| {
        let mut state = state.borrow_mut();
        state.update = version;
        (state.update_item.clone(), state.status_item.clone())
    });
    if let Some(item) = item {
        let button = status.and_then(|item| unsafe { item.button(mtm) });
        crate::app_update::controls::render(
            &item,
            button.as_deref().map(|b| &**b),
            version.map(version_text).as_deref(),
        );
    }
}

pub(crate) fn refresh_machines(mtm: MainThreadMarker) {
    let view = crate::machines::snapshot();
    brand::refresh(&view, mtm);
    NATIVE_MENU.with(|state| {
        let mut state = state.borrow_mut();
        let (Some(menu), Some(handler)) = (state.machines.clone(), state.handler.clone()) else {
            return;
        };
        state.machine_actions.clear();
        unsafe {
            menu.removeAllItems();
            menu.addItem(&action_item(
                &tr("Manage Virtual Machines..."),
                sel!(openMachines:),
                &handler,
                mtm,
            ));
            if view.error.is_some()
                || view
                    .rows
                    .iter()
                    .any(|r| r.state == crate::machines::State::Failed)
            {
                menu.addItem(&action_item(
                    &tr("View machine error..."),
                    sel!(openMachines:),
                    &handler,
                    mtm,
                ));
            }
            for row in &view.rows {
                let Some(request) = row.shortcut(view.supports(&row.entry) && !view.working) else {
                    continue;
                };
                if state.machine_actions.is_empty() {
                    menu.addItem(&NSMenuItem::separatorItem(mtm));
                }
                state.machine_tag = state.machine_tag.wrapping_add(1);
                let tag = state.machine_tag;
                let verb = if row.active() {
                    "Open Console"
                } else {
                    "Start"
                };
                let label = format!("{}: {}", tr(verb), row.entry.spec.name);
                let item = action_item(&label, sel!(machineShortcut:), &handler, mtm);
                item.setTag(tag);
                item.setEnabled(!view.working);
                menu.addItem(&item);
                state.machine_actions.push((tag, request));
            }
        }
    });
}

unsafe fn install_status_menu(
    connections: &[Connection],
    sessions: &[ContainerSession],
    handler: &MenuHandler,
    mtm: MainThreadMarker,
) {
    let menu = NSMenu::new(mtm);
    unsafe {
        menu.setAutoenablesItems(false);
    }
    let preview = crate::startup::is_developer_preview();
    let heading = if preview {
        crate::startup::PREVIEW_TITLE
    } else {
        concat!("Cocoa-Way ", env!("CARGO_PKG_VERSION"))
    };
    let title = unsafe { label_item(heading, mtm) };
    unsafe {
        title.setEnabled(false);
    }
    menu.addItem(&title);
    let machines = NSMenu::new(mtm);
    unsafe {
        machines.setAutoenablesItems(false);
    }
    let machines_item = unsafe { label_item(&tr("Virtual Machines"), mtm) };
    machines_item.setSubmenu(Some(&machines));
    let add_action = |title: &str, action| {
        let item = unsafe { action_item(&tr(title), action, handler, mtm) };
        menu.addItem(&item);
    };
    let update = if preview {
        add_action("Developer Preview Guide...", sel!(openPreviewGuide:));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&machines_item);
        add_action("Windows Apps & Games...", sel!(openWindowsApps:));
        None
    } else {
        let update = unsafe { label_item("", mtm) };
        let choices = NSMenu::new(mtm);
        for (title, action) in [
            ("View Release on GitHub...", sel!(viewAppRelease:)),
            ("Hide Until Restart", sel!(hideAppRelease:)),
            ("Skip This Version", sel!(skipAppRelease:)),
            ("Turn Off Update Checks", sel!(disableAppUpdates:)),
        ] {
            let item = unsafe { action_item(&tr(title), action, handler, mtm) };
            choices.addItem(&item);
        }
        update.setSubmenu(Some(&choices));
        menu.addItem(&update);
        Some(update)
    };
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    add_action("Applications...", sel!(openApplications:));
    if !preview {
        add_action("Windows Apps...", sel!(openWindowsApps:));
    }
    for (title, action) in [
        ("Connect to Machine...", sel!(quickConnect:)),
        ("New Display Window", sel!(newDisplayWindow:)),
        ("Displays...", sel!(openDisplays:)),
        ("Diagnostics...", sel!(openDiagnostics:)),
        ("Check Environment...", sel!(checkEnvironment:)),
        ("Open Diagnostic Logs", sel!(openDiagnosticLogs:)),
        ("Settings...", sel!(openSettings:)),
    ] {
        add_action(title, action);
    }
    if !preview {
        menu.addItem(&machines_item);
    }
    NATIVE_MENU.with(|state| state.borrow_mut().machines = Some(machines));
    refresh_machines(mtm);
    if !connections.is_empty() {
        let submenu = NSMenu::new(mtm);
        for (index, connection) in connections.iter().enumerate() {
            let item =
                unsafe { action_item(&connection.name, sel!(connectMachine:), handler, mtm) };
            unsafe {
                item.setTag(index as isize);
            }
            submenu.addItem(&item);
        }
        let saved = unsafe { label_item(&tr("Saved Connections"), mtm) };
        saved.setSubmenu(Some(&submenu));
        menu.addItem(&saved);
    }
    if !sessions.is_empty() {
        let submenu = NSMenu::new(mtm);
        for (index, session) in sessions.iter().enumerate() {
            let item =
                unsafe { action_item(&session.name, sel!(startContainerSession:), handler, mtm) };
            unsafe {
                item.setTag(index as isize);
                let _: () = msg_send![&*item, setRepresentedObject:
                    &*NSString::from_str(&serde_json::to_string(&crate::container_sessions::ProfileActionTarget::capture(session)).unwrap())];
            }
            submenu.addItem(&item);
        }
        let applications = unsafe { label_item(&tr("Launch Application"), mtm) };
        applications.setSubmenu(Some(&submenu));
        menu.addItem(&applications);
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    for (title, action) in [
        ("Show Default Display", sel!(showDefaultDisplay:)),
        ("Hide Default Display", sel!(hideDefaultDisplay:)),
        (
            "Use Desktop Background (Experimental)",
            sel!(toggleDesktopBackground:),
        ),
        ("Restore Desktop Window", sel!(restoreDesktopWindow:)),
    ] {
        let item = unsafe { action_item(&tr(title), action, handler, mtm) };
        if action == sel!(toggleDesktopBackground:) {
            DESKTOP_BACKGROUND_MENU.with(|state| {
                let mut state = state.borrow_mut();
                unsafe {
                    let _: () = msg_send![&*item, setState: isize::from(state.active)];
                }
                state.items.push(item.clone());
            });
        }
        menu.addItem(&item);
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    let quit = unsafe { action_item(&tr("Quit Cocoa-Way"), sel!(quitCocoaWay:), handler, mtm) };
    menu.addItem(&quit);
    let version = NATIVE_MENU.with(|state| {
        let mut state = state.borrow_mut();
        state.update_item = update;
        let item = state.status_item.get_or_insert_with(|| unsafe {
            NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength)
        });
        unsafe {
            if let Some(button) = item.button(mtm) {
                brand::attach(&button, mtm);
                button.setImagePosition(objc2_app_kit::NSCellImagePosition::NSImageLeft);
                if preview {
                    button.setToolTip(Some(&NSString::from_str(heading)));
                    if button.image().is_none() {
                        button.setTitle(&NSString::from_str("CW"));
                    }
                }
            }
            item.setMenu(Some(&menu));
        }
        state.update
    });
    set_update(version, mtm);
}

/// Disable macOS window tab bar (removes "Show Tab Bar" from the View menu).
/// Call this once after the winit window is created.
pub fn disable_window_tabbing(ns_window_ptr: *mut std::ffi::c_void) {
    if ns_window_ptr.is_null() {
        return;
    }
    unsafe {
        let win = ns_window_ptr as *mut AnyObject;
        // NSWindowTabbingModeDisallowed = 2
        let _: () = msg_send![win, setTabbingMode: 2isize];
    }
}

#[cfg(test)]
mod tests {
    use super::preview_guide_path;
    use std::path::Path;

    #[test]
    fn guide_is_relative_to_the_running_app_not_a_runtime_or_checkout() {
        let app = Path::new("/Volumes/Test Kit/Cocoa-Way.app/Contents");
        assert_eq!(
            preview_guide_path(&app.join("MacOS/cocoa-way")),
            Some(app.join("Resources/Developer Preview.html"))
        );
        assert_eq!(
            preview_guide_path(Path::new("/tmp/target/debug/cocoa-way")),
            None
        );
        assert_eq!(
            preview_guide_path(Path::new("/tmp/Contents/MacOS/cocoa-way")),
            None
        );
    }
}
