use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

use objc2_app_kit::NSStackView;
use objc2_foundation::{NSArray, NSURL};

use super::native_layout::{self as ui, ResponsiveActions, ScrollStack};
use super::*;
use crate::machines::{
    self, Boot, Draft, Entry, GuestCatalog, Op, Provider, Request, Row, State, Translation,
};
use crate::machines::{ViewerAction, ViewerPhase};

thread_local! {
    static PAGE: RefCell<Option<Page>> = const {RefCell::new(None)};
    static NEXT: Cell<usize> = const {Cell::new(1)};
    static LAYOUT: Cell<bool> = const {Cell::new(false)};
}

#[derive(Clone)]
enum Action {
    Create,
    Import,
    Locate(Entry),
    GuestApps((ProfileId, u64)),
    Send(Request),
    Confirm(&'static str, String, &'static str, Request),
}

struct Page {
    layout: panel_shell::WidePage,
    actions: HashMap<usize, Action>,
}

pub(super) fn clear() {
    PAGE.with(|p| {
        p.replace(None);
    });
}

pub(super) fn relayout() -> bool {
    if LAYOUT.replace(true) {
        return true;
    }
    let result = PAGE.with(|p| {
        let Ok(borrow) = p.try_borrow() else {
            return true;
        };
        let Some(page) = borrow.as_ref() else {
            return false;
        };
        page.layout.reflow();
        true
    });
    LAYOUT.set(false);
    result
}

pub(super) fn install(
    window: &NSWindow,
    count: usize,
    handler: *mut AnyObject,
    mtm: MainThreadMarker,
) {
    let mut layout = panel_shell::WidePage::new(window, count, NAV_MACHINES, handler, mtm);
    let mut actions = HashMap::new();
    Cards {
        content: &mut layout.content,
        actions: &mut actions,
        handler,
        mtm,
    }
    .populate(&machines::snapshot());
    let key = format!("list:{NAV_MACHINES}");
    let distance = SCROLL_POSITIONS
        .lock()
        .unwrap()
        .get(&key)
        .copied()
        .unwrap_or_default();
    *DETAIL_SCROLL_VIEW.lock().unwrap() = None;
    *LIST_SCROLL_VIEW.lock().unwrap() = Some(TrackedScrollView {
        pointer: Retained::as_ptr(&layout.content.scroll) as usize,
        key,
        installed_height: None,
    });
    let root = layout.root.clone();
    PAGE.with(|p| p.replace(Some(Page { layout, actions })));
    window.setContentView(Some(&root));
    relayout();
    PAGE.with(|p| {
        if let Some(page) = p.borrow().as_ref() {
            page.layout.content.restore(distance);
        }
    });
}

struct Cards<'a> {
    content: &'a mut ScrollStack,
    actions: &'a mut HashMap<usize, Action>,
    handler: *mut AnyObject,
    mtm: MainThreadMarker,
}

impl Cards<'_> {
    fn label(&mut self, parent: &NSStackView, text: &str, style: TextStyle) {
        let label = self.content.label(text, style, self.mtm);
        ui::arranged(parent, &label, true);
    }

    fn button(&mut self, caption: &str, action: Action, enabled: bool) -> Retained<NSButton> {
        let tag = NEXT.get();
        NEXT.set(tag.wrapping_add(1));
        self.actions.insert(tag, action);
        let button = ui::button(
            &tr(caption),
            self.handler,
            sel!(virtualMachineAction:),
            tag,
            self.mtm,
        );
        button.setEnabled(enabled);
        button
    }

    fn buttons(&mut self, parent: &NSStackView, items: Vec<(&str, Action)>, enabled: bool) {
        if items.is_empty() {
            return;
        }
        let buttons: Vec<_> = items
            .into_iter()
            .map(|(caption, action)| self.button(caption, action, enabled))
            .collect();
        let responsive = ResponsiveActions::new(&buttons, self.mtm);
        // Buttons keep their intrinsic width. Leave room for the rest of the
        // document to stretch instead of asking the window to fit the buttons.
        ui::arranged(&responsive.stack, &ui::view(self.mtm), false);
        ui::arranged(parent, &responsive.stack, true);
        self.content.actions.push(responsive);
    }

    fn populate(&mut self, view: &machines::View) {
        let mtm = self.mtm;
        let intro = ui::stack(true, 9.0, mtm);
        let title = if view.working {
            "Checking virtual machines..."
        } else {
            "Local virtual machines"
        };
        self.label(&intro, &tr(title), TextStyle::Heading);
        if let Some(limits) = &view.limits {
            let setup = tr_format(
                "Run a guest on this {arch} Mac. Choose a local installer or open an existing machine.",
                &[("arch", &limits.arch)],
            );
            self.label(&intro, &setup, TextStyle::Body);
        }
        if let Some(error) = &view.error {
            let label = self.content.label(&tr(error), TextStyle::Body, mtm);
            unsafe {
                label.setTextColor(Some(&NSColor::systemRedColor()));
            }
            ui::arranged(&intro, &label, true);
        }
        let mut actions = Vec::new();
        if view.limits.is_some() {
            actions.push(("New Virtual Machine", Action::Create));
        }
        actions.push(("Open Existing...", Action::Import));
        self.buttons(&intro, actions, !view.working);
        ui::arranged(&self.content.body, &intro, true);
        for row in &view.rows {
            self.machine(row, view);
        }
        if view.rows.iter().any(|r| !r.entry.spec.provider.windows()) {
            let note = self.content.label(
                &tr("Linux and macOS keep running when you close the console. Reopen it from the menu bar."),
                TextStyle::Caption,
                mtm,
            );
            ui::arranged(&self.content.body, &note, true);
        }
    }

    fn machine(&mut self, row: &Row, view: &machines::View) {
        let entry = &row.entry;
        let spec = &entry.spec;
        let mtm = self.mtm;
        let body = ui::stack(true, 9.0, mtm);
        let heading = ui::stack(false, 8.0, mtm);
        let icon = ui::symbol("desktopcomputer", &spec.name, mtm);
        ui::arranged(&heading, &icon, false);
        let name = ui::single_line(&spec.name, TextStyle::Heading, mtm);
        let (label, color) = unsafe {
            if row.busy {
                ("In use", NSColor::systemOrangeColor())
            } else if !row.active()
                && (row.allocated.is_none() || (view.limits.is_some() && !view.supports(entry)))
            {
                ("Unavailable", NSColor::systemOrangeColor())
            } else {
                match row.state {
                    State::Running => ("Running", NSColor::systemGreenColor()),
                    State::Paused => ("Paused", NSColor::systemOrangeColor()),
                    State::Stopped => ("Stopped", NSColor::secondaryLabelColor()),
                    State::Failed => ("Failed", NSColor::systemRedColor()),
                    State::Starting => ("Starting", NSColor::systemBlueColor()),
                    State::Installing => ("Installing", NSColor::systemBlueColor()),
                    State::Stopping => ("Stopping", NSColor::systemOrangeColor()),
                    State::Pausing => ("Pausing", NSColor::systemOrangeColor()),
                    State::Resuming => ("Resuming", NSColor::systemBlueColor()),
                }
            }
        };
        let mut label = tr(label).into_owned();
        if let Some(percent) = row.install_percent {
            label.push_str(&format!("  {percent}%"));
        }
        let status = ui::single_line(&label, TextStyle::Caption, mtm);
        unsafe {
            status.setTextColor(Some(&color));
        }
        let title = ui::toolbar(&name, &status, mtm);
        ui::arranged(&heading, &title, false);
        ui::arranged(&body, &heading, true);
        self.label(
            &body,
            &format!(
                "{}  {}   ·   {} vCPU   ·   {} MiB RAM   ·   {} GiB {}",
                spec.provider.label(spec.translation),
                spec.arch,
                spec.cpus,
                spec.memory_mib,
                spec.disk_gib,
                tr("Disk")
            ),
            TextStyle::Body,
        );
        let size = row
            .allocated
            .map(|bytes| {
                tr_format(
                    "{size} GiB on disk",
                    &[("size", &format!("{:.2}", bytes as f64 / 1073741824.0))],
                )
            })
            .unwrap_or_default();
        let directory = entry.bundle.display().to_string();
        self.label(
            &body,
            &if size.is_empty() {
                directory
            } else {
                format!("{size}   ·   {directory}")
            },
            TextStyle::Caption,
        );
        if let Some(limits) = &view.limits {
            if !row.active() && !view.supports(entry) {
                self.label(
                    &body,
                    &unavailable(limits, spec.provider, spec.translation),
                    TextStyle::Body,
                );
            }
        }
        if spec.provider.windows() {
            self.label(
                &body,
                &tr("Experimental QEMU console. Closing its window may stop the guest."),
                TextStyle::Caption,
            );
        }
        if row.installer && spec.provider == Provider::MacOS {
            self.label(&body, &tr("Keep Cocoa-Way open during installation. Once stopped, choose Start to finish setup."), TextStyle::Body);
        } else if row.installer {
            let hint = tr(
                "Installer attached. Shut down after installation. The next start uses the disk only.",
            );
            self.label(&body, &hint, TextStyle::Body);
        }
        if row.shutdown_requested {
            let hint = tr(
                "Shutdown requested. If the guest stays on, save your work and shut down in the console.",
            );
            self.label(&body, &hint, TextStyle::Body);
        }
        if let Some(problem) = &row.issue {
            let label = self.content.label(&tr(problem), TextStyle::Body, mtm);
            unsafe {
                label.setTextColor(Some(&NSColor::systemOrangeColor()));
            }
            ui::arranged(&body, &label, true);
        }
        if let Some(catalog) = row.guest_catalog.as_deref() {
            let status = catalog_status(catalog);
            if let Some(source) = row.catalog_source()
                && matches!(catalog, GuestCatalog::Ready { names, .. } if !names.is_empty())
            {
                let label = self.content.label(&status, TextStyle::Caption, mtm);
                let button = self.button(
                    "View Guest Apps...",
                    Action::GuestApps(source),
                    !view.working,
                );
                ui::arranged(&body, &ui::toolbar(&label, &button, mtm), true);
            } else {
                self.label(&body, &status, TextStyle::Caption);
            }
        }
        if let Some(phase) = row.viewer_phase() {
            let media = view.limits.as_ref().is_some_and(|caps| caps.bridge_media);
            self.viewer(&body, row, phase, !view.working, media);
        }
        let kit = view.viewer_available();
        let mut items = actions(row, view.supports(entry), kit);
        // Keep disk boot choices together, separate from removal actions.
        if items.len() > 3
            && entry.spec.provider == Provider::Linux
            && let Some(index) = items.iter().position(|(_, action)| {
                matches!(action, Action::Confirm(_, _, _, Request::Forget(_)))
            })
        {
            let maintenance = items.split_off(index);
            self.buttons(&body, items, !view.working);
            items = maintenance;
        }
        self.buttons(&body, items, !view.working);
        let card = ui::card(&body, mtm);
        ui::arranged(&self.content.body, &card, true);
    }

    fn viewer(
        &mut self,
        body: &NSStackView,
        row: &Row,
        phase: ViewerPhase,
        enabled: bool,
        media: bool,
    ) {
        use ViewerAction::*;
        use ViewerPhase::*;
        let (hint, choices): (&str, &[(&str, ViewerAction)]) = match phase {
            Waiting if media => (
                "Open Console. In Linux, copy the bridge from the read-only COCOA_WAY disk, then run an installed app, for example:\n./cocoa-way-bridge app /usr/bin/foot",
                &[],
            ),
            Waiting => (
                "Open Console. In Linux, use the kit bridge with an installed app, for example:\n./cocoa-way-bridge app /usr/bin/foot",
                &[],
            ),
            Offered => (
                "Allow this Linux app to open windows and receive input while focused? Only accept a request you started.",
                &[("Allow Once", Accept), ("Skip Request", Skip)],
            ),
            Accepted => ("Window access granted for this Linux app only.", &[]),
            Draining => ("Closing the app connection. Linux stays on.", &[]),
            Released => (
                "App disconnected. Linux is still running.",
                &[("Receive Next App", Rearm)],
            ),
        };
        self.label(body, &tr(hint), TextStyle::Body);
        let buttons = choices
            .iter()
            .filter_map(|&(caption, decision)| {
                row.viewer_request(decision)
                    .map(|req| (caption, Action::Send(req)))
            })
            .collect();
        self.buttons(body, buttons, enabled);
    }
}

fn catalog_status(catalog: &GuestCatalog) -> String {
    match catalog {
        GuestCatalog::Waiting => tr("Waiting for the read-only app list. Run as a regular user in Linux:\ncocoa-way-guest --publish-apps").into_owned(),
        GuestCatalog::Failed => tr("Could not read the Linux app list.").into_owned(),
        GuestCatalog::Ready { names, truncated } => tr_format(
            if *truncated {
                "Guest apps (read-only): {count} shown, list truncated"
            } else {
                "Guest apps (read-only): {count}"
            },
            &[("count", &names.len().to_string())],
        ),
    }
}

fn show_guest_apps(source: (ProfileId, u64)) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let view = machines::snapshot();
    let Some(catalog @ GuestCatalog::Ready { names, .. }) = view.guest_catalog(source) else {
        return;
    };
    let mut list = ScrollStack::new(6.0, mtm);
    unsafe {
        list.scroll.setFrame(rect(
            0.,
            0.,
            380.,
            (names.len() as f64 * 26.).clamp(80., 280.),
        ));
        list.body.setSpacing(7.0);
        for name in names {
            let label = list.label(name, TextStyle::Body, mtm);
            let _: () = msg_send![&*label, setLineBreakMode: 1isize]; // Wrap even unbroken names.
            ui::arranged(&list.body, &label, true);
        }
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&catalog_status(catalog)));
        alert.setAccessoryView(Some(&list.scroll));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Close")));
        let _: () = msg_send![&*alert, layout];
        list.reflow();
        list.restore(0.);
        alert.runModal();
    }
}

fn actions(row: &Row, supported: bool, viewer: bool) -> Vec<(&'static str, Action)> {
    let entry = &row.entry;
    let name = &entry.spec.name;
    let mut items = Vec::new();
    if row.active() {
        if entry.spec.provider == Provider::MacOS && row.installer {
            if row.state == State::Installing {
                items.push((
                    "Cancel Installation",
                    Action::Confirm(
                        "Cancel macOS installation?",
                        format!(
                            "{name}\n{}",
                            tr("An incomplete installation may need to be started again.")
                        ),
                        "Cancel Installation",
                        row.command(Op::CancelInstall),
                    ),
                ));
            }
            if matches!(row.state, State::Installing | State::Starting) {
                return items;
            }
        }
        if matches!(row.state, State::Running | State::Paused) {
            if !entry.spec.provider.windows() {
                items.push((
                    if row.console {
                        "Show Console"
                    } else {
                        "Open Console"
                    },
                    Action::Send(row.command(Op::Show)),
                ));
            }
            if row.state == State::Running {
                items.push(("Pause", Action::Send(row.command(Op::Pause))));
                items.push(("Shut Down", Action::Send(row.command(Op::Shutdown))));
            } else {
                items.push(("Resume", Action::Send(row.command(Op::Resume))));
            }
        }
        if !matches!(row.state, State::Failed | State::Stopped) {
            items.push((
                "Force Stop",
                Action::Confirm(
                    "Force stop this machine?",
                    format!("{name}\n{}", tr("Unsaved changes may be lost.")),
                    "Force Stop",
                    row.command(Op::Force),
                ),
            ));
        }
    } else if !row.busy {
        if row.allocated.is_none() {
            items.push(("Locate...", Action::Locate(entry.clone())));
        } else if supported {
            items.push((
                "Start",
                Action::Send(Request::Start(entry.clone(), Boot::Disk)),
            ));
            if entry.spec.provider == Provider::Linux {
                items.push((
                    "Start + Guest Tools",
                    Action::Send(Request::Start(entry.clone(), Boot::GuestTools)),
                ));
                if viewer && entry.spec.arch == "arm64" {
                    items.push((
                        "Start + App Windows",
                        Action::Send(Request::Start(entry.clone(), Boot::Viewer)),
                    ));
                }
            }
            if row.can_install && entry.spec.provider == Provider::MacOS {
                items.push((
                    "Reinstall macOS...",
                    Action::Confirm(
                        "Install macOS from the restore image?",
                        format!(
                            "{name}\n{}",
                            tr("This may erase the virtual disk. Back up the guest first.")
                        ),
                        "Install macOS",
                        Request::Start(entry.clone(), Boot::Installer),
                    ),
                ));
            } else if row.can_install {
                items.push((
                    if entry.spec.provider.windows() {
                        "Boot installer"
                    } else {
                        "Boot from ISO"
                    },
                    Action::Send(Request::Start(entry.clone(), Boot::Installer)),
                ));
            }
        }
        items.push((
            "Remove from List",
            Action::Confirm(
                "Remove from List",
                format!(
                    "{name}\n{}",
                    tr("The machine and its disks will stay on this Mac.")
                ),
                "Remove from List",
                Request::Forget(entry.clone()),
            ),
        ));
        if row.owned {
            let warning =
                tr("Includes the virtual disk and guest data. The installer will not be moved.");
            items.push((
                "Move to Trash",
                Action::Confirm(
                    "Move this machine to the Trash?",
                    format!("{name}\n{}\n{warning}", entry.bundle.display()),
                    "Move to Trash",
                    Request::Trash(entry.clone()),
                ),
            ));
        }
    }
    items
}

fn send(req: Request) {
    if let Err(err) = machines::request(req) {
        show_error_alert(&tr(&err));
    }
}

pub(super) fn refresh() {
    send(Request::Refresh);
}
pub(super) fn inspect() {
    send(Request::Inspect);
}

pub(super) fn dispatch(tag: usize) {
    let Some(action) = PAGE.with(|p| p.borrow().as_ref()?.actions.get(&tag).cloned()) else {
        return;
    };
    // Never hold a page borrow across a modal AppKit event loop.
    match action {
        Action::Create => create(),
        Action::GuestApps(source) => show_guest_apps(source),
        Action::Send(request) => send(request),
        Action::Confirm(title, text, button, request) => {
            if confirm(title, &text, button) {
                send(request);
            }
        }
        Action::Import | Action::Locate(_) => {
            if let Some(path) = choose("Select a Cocoa-Way machine folder", None, None) {
                let previous = if let Action::Locate(entry) = action {
                    Some(entry)
                } else {
                    None
                };
                send(Request::Register(path, previous));
            }
        }
    }
}

pub(super) fn confirm(title: &str, text: &str, button: &str) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    unsafe {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&tr(title)));
        alert.setInformativeText(&NSString::from_str(text));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Cancel")));
        alert.addButtonWithTitle(&NSString::from_str(&tr(button)));
        alert.runModal() == 1001
    }
}

fn choose(title: &str, media: Option<&[&str]>, initial: Option<&Path>) -> Option<PathBuf> {
    let mtm = MainThreadMarker::new()?;
    let directory = media.is_none();
    unsafe {
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setCanChooseFiles(!directory);
        panel.setCanChooseDirectories(directory);
        panel.setAllowsMultipleSelection(false);
        panel.setCanCreateDirectories(directory);
        let _: () = msg_send![&*panel,setTitle:&*NSString::from_str(&tr(title))];
        if let Some(path) = initial.and_then(Path::to_str) {
            let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(path), true);
            let _: () = msg_send![&*panel,setDirectoryURL:&*url];
        }
        if let Some(media) = media {
            let list = NSArray::from_vec(media.iter().map(|ext| NSString::from_str(ext)).collect());
            let _: () = msg_send![&*panel,setAllowedFileTypes:&*list];
        }
        if panel.runModal() != NSModalResponseOK {
            return None;
        }
        Some(PathBuf::from(panel.URL()?.path()?.to_string()))
    }
}

fn unavailable(host: &machines::Limits, provider: Provider, translation: Translation) -> String {
    let reason = host
        .availability(provider, translation)
        .filter(|c| !c.available)
        .and_then(|c| c.reason.as_deref())
        .unwrap_or("The guest architecture does not match this Mac.");
    tr(reason).into_owned()
}

fn select_guest(host: &machines::Limits, mtm: MainThreadMarker) -> Option<(Provider, Translation)> {
    use Provider::*;
    use Translation::*;
    let options = [
        (Linux, Native),
        (Linux, Rosetta),
        (MacOS, Native),
        (WindowsHvf, Native),
        (WindowsTcg, Native),
    ];
    let names = options.map(|(p, t)| {
        let suffix = if !host.supports(p, t) {
            format!("  ·  {}", tr("Unavailable"))
        } else if p.windows() {
            format!("  ·  {}", tr("Experimental"))
        } else {
            String::new()
        };
        format!("{}  ({}){suffix}", p.label(t), p.guest_arch(&host.arch))
    });
    let view = unsafe { NSView::initWithFrame(mtm.alloc(), rect(0., 0., 420., 42.)) };
    let popup = add_popup(
        &view,
        rect(0., 6., 420., 30.),
        &names.each_ref().map(String::as_str),
        0,
        mtm,
    );
    let alert = unsafe { NSAlert::new(mtm) };
    unsafe {
        alert.setMessageText(&NSString::from_str(&tr("Choose a guest system")));
        alert.setInformativeText(&NSString::from_str(&tr("Linux: ISO. Windows: ISO or a bootable FAT32 setup disk (.raw). macOS: IPSW. No automatic downloads.")));
        alert.setAccessoryView(Some(&view));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Continue")));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Cancel")));
    }
    while unsafe { alert.runModal() } == 1000 {
        let &(provider, translation) = options.get(popup_index(&popup) as usize)?;
        if host.supports(provider, translation) {
            return Some((provider, translation));
        }
        show_error_alert(&unavailable(host, provider, translation));
    }
    None
}

pub(super) fn create() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let view = machines::snapshot();
    let Some(host) = view.limits else {
        show_error_alert(&tr(view
            .error
            .as_deref()
            .unwrap_or("Checking virtual machines...")));
        refresh();
        return;
    };
    if view.working {
        return;
    }
    let Some((provider, translation)) = select_guest(&host, mtm) else {
        return;
    };
    let arch = provider.guest_arch(&host.arch);
    let prompt = match provider {
        Provider::MacOS => tr("Choose a macOS restore image (.ipsw)").into_owned(),
        Provider::Linux => tr_format("Choose a Linux installer ISO for {arch}", &[("arch", arch)]),
        _ => tr_format(
            "Choose a Windows installer for {arch} (.iso or .raw)",
            &[("arch", arch)],
        ),
    };
    let Some(installer) = choose(&prompt, Some(provider.media()), None) else {
        return;
    };
    let Some(library) = choose(
        "Choose where to store the virtual machine",
        None,
        view.folder.as_deref(),
    ) else {
        return;
    };
    let label = provider.label(translation);
    let default_name = installer
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(label)
        .chars()
        .take(60)
        .collect::<String>();
    let view = unsafe { NSView::initWithFrame(mtm.alloc(), rect(0., 0., 448., 132.)) };
    add_label(
        &view,
        &tr("Name"),
        rect(0., 110., 448., 18.),
        mtm,
        TextStyle::Caption,
    );
    let name = add_text_field(&view, rect(0., 80., 448., 25.), label, &default_name, mtm);
    let field = |column: f64, caption: &str, value: &str| {
        let x = column * 154.;
        add_label(
            &view,
            caption,
            rect(x, 48., 140., 18.),
            mtm,
            TextStyle::Caption,
        );
        add_text_field(&view, rect(x, 18., 140., 25.), "", value, mtm)
    };
    let cpu = field(
        0.,
        "vCPU",
        &2u32.clamp(host.min_cpus, host.max_cpus).to_string(),
    );
    let ram = field(
        1.,
        "RAM (MiB)",
        &4096u64
            .clamp(host.min_memory_mib, host.max_memory_mib)
            .to_string(),
    );
    let disk = field(
        2.,
        &format!("{} (GiB)", tr("Disk")),
        if provider == Provider::Linux {
            "32"
        } else {
            "64"
        },
    );
    let alert = unsafe { NSAlert::new(mtm) };
    let mut info = format!(
        "{label}   ·   {arch}   ·   {}\n{}\n{}\n{}",
        if provider.windows() {
            tr("Offline")
        } else {
            "NAT".into()
        },
        installer.file_name().unwrap_or_default().to_string_lossy(),
        library.display(),
        tr("The disk grows as needed. No host folders are shared.")
    );
    if provider.windows() {
        info.push_str(&format!("\n\n{}", tr("Experimental. No TPM 2.0 or Secure Boot. This backend does not meet Windows 11 requirements.")));
    } else if translation == Translation::Rosetta {
        info.push_str(&format!("\n\n{}", tr("Linux must mount the rosetta share and configure x86_64 execution inside the guest.")));
    }
    unsafe {
        alert.setMessageText(&NSString::from_str(&tr("New Virtual Machine")));
        alert.setInformativeText(&NSString::from_str(&info));
        alert.setAccessoryView(Some(&view));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Create & Start")));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Cancel")));
        let _: () = msg_send![&*alert, layout];
    }
    while unsafe { alert.runModal() } == 1000 {
        let name = field_string(&name);
        if let (Ok(cpus), Ok(memory_mib), Ok(disk_gib)) = (
            field_string(&cpu).parse::<u32>(),
            field_string(&ram).parse::<u64>(),
            field_string(&disk).parse::<u64>(),
        ) {
            if !name.is_empty()
                && name.chars().count() <= 60
                && (host.min_cpus..=host.max_cpus).contains(&cpus)
                && (host.min_memory_mib.max(512)..=host.max_memory_mib).contains(&memory_mib)
                && (1..=16_384).contains(&disk_gib)
            {
                send(Request::Create(Draft {
                    provider,
                    translation,
                    name,
                    cpus,
                    memory_mib,
                    disk_gib,
                    installer,
                    library,
                }));
                return;
            }
        }
        show_error_alert(&format!(
            "{}\nvCPU: {}–{}   RAM: {}–{} MiB   {}: 1–16384 GiB",
            tr("Check the name and resource limits."),
            host.min_cpus,
            host.max_cpus,
            host.min_memory_mib.max(512),
            host.max_memory_mib,
            tr("Disk")
        ));
    }
}
