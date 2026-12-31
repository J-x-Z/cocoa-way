use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

use objc2_app_kit::{NSImageSymbolConfiguration, NSStackView, NSTextView};
use objc2_foundation::{NSArray, NSURL};

use super::native_layout::{self as ui, ResponsiveActions, ScrollStack};
use super::*;
use crate::game_session::windows_payload::{Graphics, ImportHints, PackProgress};
use crate::machines::{
    self, Boot, Draft, Entry, GuestCatalog, Op, Provider, Request, Row, State, Translation,
};
use crate::machines::{ViewerAction, ViewerPhase, x86_data_allowed};

thread_local! {
    static PAGE: RefCell<Option<Page>> = const {RefCell::new(None)};
    static NEXT: Cell<usize> = const {Cell::new(1)};
    static LAYOUT: Cell<bool> = const {Cell::new(false)};
    // The page is rebuilt for every worker report. Keep only the last submitted
    // form, never a request to replay or a reference to a previous page.
    static LAST_SETUP: RefCell<Option<Draft>> = const {RefCell::new(None)};
    // Explicit opt-in, one selection for this process only. Never retain the
    // open file, inject a launch request or expose the contents to the panel.
    static LAST_APP: RefCell<Option<machines::AppReview>> = const {RefCell::new(None)};
    static HAD_ERROR: Cell<bool> = const {Cell::new(false)};
    static HAD_APP_ERROR: Cell<bool> = const {Cell::new(false)};
}

#[derive(Clone)]
enum Action {
    Create,
    PreviewGuide,
    ChooseAppLibrary,
    RestoreAppLibrary,
    ReloadAppLibrary,
    ChooseLocalApp,
    ReviewLocalApp,
    ForgetLocalApp,
    ChooseHeaven,
    StopLocal(Arc<machines::PreviewToken>),
    DataIso(Entry),
    WindowsDiagnosticsIso(Entry),
    InstallerOnce(Entry),
    ViewerOptions(Entry),
    ViewerGuide {
        media: bool,
        clipboard: bool,
        playback: bool,
    },
    EditSetup,
    EditResources(Entry),
    Import,
    Locate(Entry),
    GuestApps((ProfileId, u64)),
    Send(Request),
    Confirm(&'static str, String, &'static str, Request),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Secondary {
    Boot,
    Network,
    Maintenance,
}

impl Action {
    fn secondary(&self) -> Option<Secondary> {
        use Request::*;
        match self {
            Self::DataIso(_)
            | Self::WindowsDiagnosticsIso(_)
            | Self::InstallerOnce(_)
            | Self::ViewerOptions(_)
            | Self::Send(Start(_, Boot::GuestTools | Boot::WindowsDiagnostics))
            | Self::Confirm(_, _, _, Start(_, Boot::ViewerClipboard)) => Some(Secondary::Boot),
            Self::Confirm(_, _, _, Start(entry, Boot::Installer))
                if entry.spec.provider == Provider::MacOS =>
            {
                Some(Secondary::Boot)
            }
            Self::Send(SetOffline(..)) | Self::Confirm(_, _, _, SetOffline(..)) => {
                Some(Secondary::Network)
            }
            Self::EditResources(_)
            | Self::Confirm(_, _, _, Forget(_) | Trash(_) | Control(_, _, Op::Force)) => {
                Some(Secondary::Maintenance)
            }
            _ => None,
        }
    }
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
    nav: usize,
    handler: *mut AnyObject,
    mtm: MainThreadMarker,
) {
    let mut layout = panel_shell::WidePage::new(window, count, nav, handler, mtm);
    let mut actions = HashMap::new();
    let view = machines::snapshot();
    // A manager error appears above the cards, possibly off screen. Reveal it
    // once, without pulling the user back on subsequent progress reports.
    let apps = nav == NAV_WINDOWS_APPS;
    let reveal_error = if apps {
        let error = view.local_app_error.is_some() || view.app_library_error.is_some();
        !HAD_APP_ERROR.replace(error) && error
    } else {
        !HAD_ERROR.replace(view.error.is_some()) && view.error.is_some()
    };
    let mut cards = Cards {
        content: &mut layout.content,
        actions: &mut actions,
        handler,
        mtm,
    };
    if apps {
        cards.windows_apps(&view);
    } else {
        cards.populate(&view);
    }
    let key = format!("list:{nav}");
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
            page.layout
                .content
                .restore(if reveal_error { 0.0 } else { distance });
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

    fn register(&mut self, action: Action) -> usize {
        let tag = NEXT.get();
        NEXT.set(tag.wrapping_add(1));
        self.actions.insert(tag, action);
        tag
    }

    fn button(&mut self, caption: &str, action: Action, enabled: bool) -> Retained<NSButton> {
        let tag = self.register(action);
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
        self.button_row(parent, &buttons);
    }

    fn action_menu<G: PartialEq>(
        &mut self,
        caption: &str,
        choices: Vec<(G, String, Action)>,
        enabled: bool,
    ) -> Option<Retained<NSButton>> {
        use objc2_app_kit::{NSLayoutConstraintOrientation as Axis, NSMenuItem};

        if choices.is_empty() {
            return None;
        }
        unsafe {
            let popup = NSPopUpButton::initWithFrame_pullsDown(
                self.mtm.alloc(),
                rect(0., 0., 0., 0.),
                true,
            );
            popup.setAutoenablesItems(false);
            popup.addItemWithTitle(&NSString::from_str(caption));
            let menu = popup.menu()?;
            let mut previous = None;
            for (group, title, action) in choices {
                if previous.is_some_and(|old| old != group) {
                    menu.addItem(&NSMenuItem::separatorItem(self.mtm));
                }
                previous = Some(group);
                // Dispatch by the unique page tag, never by a label or current list index.
                let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                    self.mtm.alloc(),
                    &NSString::from_str(&title),
                    Some(sel!(virtualMachineAction:)),
                    &NSString::from_str(""),
                );
                item.setTarget(Some(&*self.handler));
                item.setTag(self.register(action) as isize);
                item.setEnabled(enabled);
                menu.addItem(&item);
            }
            popup.setEnabled(enabled);
            popup.setTranslatesAutoresizingMaskIntoConstraints(false);
            popup.setContentHuggingPriority_forOrientation(1000., Axis::Horizontal);
            popup.setContentCompressionResistancePriority_forOrientation(1000., Axis::Horizontal);
            Some(Retained::into_super(popup))
        }
    }

    fn machine_actions(&mut self, parent: &NSStackView, row: &Row, view: &machines::View) {
        let enabled = !view.working;
        let mut primary = Vec::new();
        let mut more = Vec::new();
        for (title, action) in actions(row, view) {
            let retry = match &action {
                Action::InstallerOnce(_) => !row.can_install || row.state == State::Failed,
                Action::Confirm(_, _, _, Request::Start(_, Boot::Installer)) => {
                    row.saved_installer_failed
                }
                _ => false,
            };
            if !retry && let Some(group) = action.secondary() {
                more.push((group, tr(title).into_owned(), action));
            } else {
                primary.push(self.button(title, action, enabled));
            }
        }
        primary.extend(self.action_menu(&tr("More…"), more, enabled));
        if !primary.is_empty() {
            self.button_row(parent, &primary);
        }
    }

    fn button_row(&mut self, parent: &NSStackView, buttons: &[Retained<NSButton>]) {
        let responsive = ResponsiveActions::new(buttons, self.mtm);
        // Buttons keep their intrinsic width. Leave room for the rest of the
        // document to stretch instead of asking the window to fit the buttons.
        ui::arranged(&responsive.stack, &ui::view(self.mtm), false);
        ui::arranged(parent, &responsive.stack, true);
        self.content.actions.push(responsive);
    }

    fn populate(&mut self, view: &machines::View) {
        let mtm = self.mtm;
        let title = if view.working {
            "Checking virtual machines..."
        } else {
            "Local virtual machines"
        };
        let intro = self.preview_card(title, "desktopcomputer");
        if view.rows.is_empty()
            && let Some(limits) = &view.limits
        {
            let setup = tr_format(
                "Run a guest on this {arch} Mac. Choose a local installer or open an existing machine.",
                &[("arch", &limits.arch)],
            );
            self.label(&intro, &setup, TextStyle::Body);
        }
        if let Some(error) = &view.error {
            let label = self
                .content
                .label(&machine_error(error), TextStyle::Body, mtm);
            unsafe {
                label.setTextColor(Some(&NSColor::systemRedColor()));
            }
            ui::arranged(&intro, &label, true);
        }
        let mut actions = Vec::new();
        if recoverable_setup(view).is_some() {
            actions.push(("Edit Last Setup...", Action::EditSetup));
        }
        if view.limits.is_some() {
            actions.push(("New Virtual Machine", Action::Create));
        }
        actions.push(("Open Existing...", Action::Import));
        self.buttons(&intro, actions, !view.working);
        #[cfg(feature = "desktop-seat-lab")]
        for (text, style) in desktop_seat_rows(crate::i18n::current_language()) {
            self.label(&intro, text, style);
        }
        ui::arranged(&self.content.body, &ui::card(&intro, mtm), true);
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

        let can_play = !view.working && !view.preview_busy();
        if let Some(state) = view.libre {
            self.libre_preview(state, can_play, crate::game_session::Game::LibreQuake);
        }
        if let Some(state) = view.scene12 {
            self.scene12_preview(state, can_play);
        }
        if let Some((kit, state)) = view.fte {
            self.libre_preview(state, can_play, crate::game_session::Game::Fte(kit));
        }
        if let Some(state) = view.fte_sustain {
            self.libre_preview(
                state,
                can_play,
                crate::game_session::Game::Fte(crate::game_preview::FteKit::Sustain92),
            );
        }
        if let Some(state) = view.preview {
            self.preview(state, &view.preview_kits, can_play);
        }
        if let Some((kit, state)) = view.proton_qa {
            self.proton_check(kit, state, can_play);
        }
        if view.windows_game.is_some()
            || view.windows_ready.is_some()
            || view.windows_direct.is_some()
        {
            self.windows_game(view, can_play);
        }
    }

    fn windows_apps(&mut self, view: &machines::View) {
        let mtm = self.mtm;
        if let Some(error) = &view.local_app_error {
            let notice = self.preview_card(
                app_text("App needs attention", "应用需要处理"),
                "exclamationmark.triangle",
            );
            self.label(&notice, &machine_error(error), TextStyle::Body);
            ui::arranged(&self.content.body, &ui::card(&notice, mtm), true);
        }
        let can_play = !view.working && !view.preview_busy();
        if view.local_apps.iter().any(Option::is_some)
            || view.x86.is_some()
            || view.heaven.is_some()
            || view.local_run.is_some()
        {
            self.local_app_preview(view, can_play && view.app_storage_error.is_none());
        }
        if let Some(mode) = LAST_APP.with_borrow(|last| last.as_ref().map(|app| app.mode)) {
            let label = app_text("Review last selection…", "复核上次选择…");
            let available = if mode.x86 {
                view.can_pick_app(machines::LocalMode::X86)
            } else {
                can_play
                    && view.app_storage_error.is_none()
                    && view.local_modes.iter().any(|m| m.session || m.preview)
            };
            let review = self.button(label, Action::ReviewLocalApp, available);
            let forget = self.button(app_text("Forget", "清除记录"), Action::ForgetLocalApp, true);
            self.button_row(&self.content.body.clone(), &[review, forget]);
        }
        let library = self.preview_card(
            app_text("Proton runtime", "Proton 运行库"),
            "externaldrive.fill",
        );
        let needs_pair = cfg!(feature = "vm-preview")
            && !view.app_library_selected
            && !view.local_apps.iter().any(Option::is_some)
            && view.x86.is_none()
            && view.heaven.is_none();
        let description = if needs_pair {
            app_text(
                "This download includes virtual machines and Linux app windows. Running an EXE directly needs a separate build of Cocoa-Way paired with its Proton runtime. A Windows installer is not a runtime.",
                "此安装包提供虚拟机和 Linux 独立窗口。直接运行 EXE 需要另行构建配套的 Cocoa-Way 和 Proton 运行库。Windows 安装镜像不能用作运行库。",
            )
        } else {
            app_text(
                "Runs in a temporary Linux guest. No Windows installation or existing VM required.",
                "使用临时 Linux 环境运行，无需安装 Windows 或预先创建虚拟机。",
            )
        };
        self.label(&library, description, TextStyle::Body);
        if needs_pair {
            self.buttons(
                &library,
                vec![("Developer Preview Guide...", Action::PreviewGuide)],
                true,
            );
        } else {
            self.app_library(&library, view);
        }
        ui::arranged(&self.content.body, &ui::card(&library, mtm), true);
    }

    fn app_library(&mut self, parent: &NSStackView, view: &machines::View) {
        let arch = machines::architecture();
        self.label(parent, app_library_notice(view, arch), TextStyle::Caption);
        if let Some(error) = view.app_library_error {
            self.label(parent, app_library_error(error), TextStyle::Body);
        }
        let mut actions = Vec::new();
        if arch == "arm64" {
            actions.push((
                app_text("Choose Library…", "选择运行库…"),
                Action::ChooseAppLibrary,
            ));
        }
        if view.app_library_selected {
            actions.push((
                app_text("Restore Default", "恢复默认"),
                Action::RestoreAppLibrary,
            ));
        }
        if arch == "arm64" {
            actions.push((
                app_text("Reload Library", "重载运行库"),
                Action::ReloadAppLibrary,
            ));
        }
        self.buttons(parent, actions, view.can_change_app_library());
    }

    fn game_card(&mut self, title: &str) -> Retained<NSStackView> {
        self.preview_card(title, "gamecontroller")
    }

    fn preview_card(&mut self, title: &str, symbol: &str) -> Retained<NSStackView> {
        let body = ui::stack(true, 9.0, self.mtm);
        let heading = ui::stack(false, 8.0, self.mtm);
        let icon = ui::symbol(symbol, "", self.mtm);
        unsafe {
            let color = match symbol {
                "gamecontroller.fill" => NSColor::systemTealColor(),
                "externaldrive.fill" => NSColor::secondaryLabelColor(),
                _ => NSColor::controlAccentColor(),
            };
            icon.setContentTintColor(Some(&color));
            icon.setSymbolConfiguration(Some(
                &NSImageSymbolConfiguration::configurationWithPointSize_weight(16.0, 0.1),
            ));
        }
        ui::arranged(&heading, &icon, false);
        // A horizontal stack must leave space for the fixed symbol and gap.
        let label = self.content.label(&tr(title), TextStyle::Heading, self.mtm);
        ui::arranged(&heading, &label, false);
        ui::arranged(&body, &heading, true);
        body
    }

    fn local_app_preview(&mut self, view: &machines::View, enabled: bool) {
        use machines::{AppStage, LocalPhase, LocalTarget, Preview};
        let body = self.preview_card(
            app_text("Windows apps & games", "Windows 应用与游戏"),
            "gamecontroller.fill",
        );
        if let Some((target, phase)) = &view.local_run {
            let (api, kind, limits) = match target {
                LocalTarget::App(mode) => (
                    app_api(*mode),
                    app_mode_name(mode.continuous),
                    session_note(!mode.continuous, mode.continuous),
                ),
                LocalTarget::Heaven => (
                    HEAVEN_TITLE,
                    app_text("Experimental", "实验性"),
                    app_text(
                        "Temporary offline Linux VM. Changes are discarded on exit.",
                        "临时离线 Linux 虚拟机，退出不保存。",
                    ),
                ),
            };
            let progress;
            let label = match phase {
                LocalPhase::Preparing(token, _) if token.cancelled() => {
                    app_text("Cancelling preparation…", "正在取消打包并清理临时文件…")
                }
                LocalPhase::Preparing(_, None) => {
                    app_text("Checking and packaging files…", "正在检查并打包文件…")
                }
                LocalPhase::Preparing(_, Some(step)) => {
                    let (stage, percent) = match step {
                        PackProgress::Copying(p) => {
                            (app_text("Packaging files", "正在打包文件"), p)
                        }
                        PackProgress::Verifying(p) => {
                            (app_text("Checking package", "正在校验数据包"), p)
                        }
                    };
                    progress = format!("{stage} · {percent}%");
                    progress.as_str()
                }
                LocalPhase::Controller(_, Some(AppStage::Validate)) => {
                    app_text("Checking the runtime…", "正在校验运行库…")
                }
                LocalPhase::Controller(_, Some(AppStage::Disk(p))) => {
                    let stage = app_text("Verifying the base disk", "正在校验基础镜像");
                    progress = format!("{stage} · {p}%");
                    &progress
                }
                LocalPhase::Controller(_, Some(AppStage::Stage)) => {
                    app_text("Preparing read-only files…", "正在准备只读文件…")
                }
                LocalPhase::Controller(_, Some(AppStage::Provider)) => {
                    app_text("Checking graphics…", "正在检查图形后端…")
                }
                LocalPhase::Controller(_, Some(AppStage::Boot)) => {
                    app_text("Starting the guest and app…", "正在启动虚拟机和应用…")
                }
                LocalPhase::Controller(_, Some(AppStage::Active)) => app_text("Running", "运行中"),
                LocalPhase::Controller(_, Some(AppStage::Closing)) => {
                    app_text("Closing and cleaning up…", "正在退出并清理…")
                }
                // Older controllers do not distinguish validation from execution.
                LocalPhase::Controller(_, None) => {
                    app_text("Starting or running…", "启动或运行中…")
                }
                LocalPhase::Stopping => {
                    app_text("Stopping… Waiting for cleanup.", "正在停止，等待清理完成…")
                }
                LocalPhase::Stopped => app_text(
                    "Stopped by request. No verified result.",
                    "已按请求停止，未记录为验证成功。",
                ),
            };
            self.label(&body, &format!("{api} · {kind} · {label}"), TextStyle::Body);
            if !matches!(phase, LocalPhase::Stopped) {
                self.label(&body, limits, TextStyle::Caption);
                if let LocalPhase::Preparing(token, _) | LocalPhase::Controller(token, _) = phase
                    && !token.cancelled()
                {
                    if matches!(target, LocalTarget::App(mode) if mode.continuous)
                        && matches!(
                            phase,
                            LocalPhase::Controller(_, None | Some(AppStage::Active))
                        )
                    {
                        let hint = app_text(
                            "Press F8 when prompted in the game title bar. Check the title for confirmation. Esc or loss of focus releases the pointer.",
                            "游戏标题栏提示时按 F8，确认已显示“指针已锁定”。按 Esc 或切换窗口即解锁。",
                        );
                        self.label(&body, hint, TextStyle::Caption);
                        self.label(&body, app_text(
                            "Gamepad off by default. Choose Gamepad > Connect Gamepad in the game window. Focus loss disconnects it.",
                            "手柄默认关闭。在游戏窗口菜单中选择“手柄 > 连接手柄”，切换到其他窗口时会断开。",
                        ), TextStyle::Caption);
                        self.label(&body, app_text(
                            "View > Enter Full Screen keeps the game resolution. For windowed play, use View > Keep Game Resolution When Resizing.",
                            "在“显示”菜单中进入全屏，游戏分辨率保持不变。窗口模式下可勾选“调整窗口时保持游戏分辨率”。",
                        ), TextStyle::Caption);
                    }
                    let stop = app_text("Stop app…", "停止应用…");
                    self.buttons(&body, vec![(stop, Action::StopLocal(token.clone()))], true);
                }
                ui::arranged(&self.content.body, &ui::card(&body, self.mtm), true);
                return;
            }
        }
        let api = match view.local_modes.map(|m| m.preview || m.session) {
            [true, true] => Some("DX11 / DX12"),
            [true, false] => Some("DX11"),
            [false, true] => Some("DX12"),
            [false, false] => None,
        };
        if let Some(api) = api {
            self.label(&body, &format!("Windows x64 · {api}"), TextStyle::Body);
            let long = view.local_modes.iter().any(|m| m.session);
            let short = view.local_modes.iter().any(|m| m.preview);
            self.label(&body, session_note(short, long), TextStyle::Caption);
            if view.local_modes[1].session && view.dx12_opaque_root {
                self.label(&body, app_text(
                    "DX12 long session: DirectComposition is limited to one opaque root window.",
                    "DX12 长会话：DirectComposition 仅支持单个不透明根窗口。",
                ), TextStyle::Caption);
            }
        }
        for (label, slot) in ["DX11", "DX12"].into_iter().zip(&view.local_apps) {
            if let Some(Preview::Finished(stats)) = slot {
                self.local_app_result(&body, label, stats);
            }
        }
        if let Some(state) = &view.x86 {
            self.label(
                &body,
                &format!("Windows {X86_API} · {}", app_mode_name(true)),
                TextStyle::Body,
            );
            if !view.local_modes.iter().any(|m| m.session) {
                self.label(&body, session_note(false, true), TextStyle::Caption);
            }
            self.label(&body, x86_limits(), TextStyle::Caption);
            if let Preview::Finished(stats) = state {
                self.local_app_result(&body, X86_API, stats);
            }
        }
        let has_apps = api.is_some() || view.x86.is_some();
        if has_apps {
            let choose = app_text("Choose Windows .exe…", "选择 Windows .exe…");
            self.buttons(&body, vec![(choose, Action::ChooseLocalApp)], enabled);
        }
        if let Some(state) = &view.heaven {
            let limits = if has_apps {
                app_text(
                    "Experimental WoW64 (DX11). Choose the original Windows installation.",
                    "实验性 WoW64（DX11），请选择原版 Windows 安装目录。",
                )
            } else {
                heaven_limits()
            };
            self.label(&body, limits, TextStyle::Caption);
            if let Preview::Finished(stats) = state {
                self.local_app_result(&body, HEAVEN_TITLE, stats);
            }
            let choose = app_text(
                "Choose Heaven 4.0 Basic folder…",
                "选择 Heaven 4.0 Basic 目录…",
            );
            self.buttons(&body, vec![(choose, Action::ChooseHeaven)], enabled);
        }
        ui::arranged(&self.content.body, &ui::card(&body, self.mtm), true);
    }

    fn local_app_result(
        &mut self,
        body: &NSStackView,
        api: &str,
        stats: &crate::game_session::local_app::Stats,
    ) {
        let gpu = app_text("Frames submitted to Metal", "Metal 已提交帧数");
        let shown = if stats.presented_frames == 0 {
            app_text("No presentation timestamps", "未收到呈现时间戳").to_owned()
        } else {
            let label = app_text("Frames with presentation timestamps", "带呈现时间戳的帧数");
            format!("{label}: {}", stats.presented_frames)
        };
        let last = app_text("Last run", "上次运行");
        let kind = app_mode_name(stats.continuous);
        let counts = format!(
            "{last} · {api} · {kind} · {gpu}: {} · {shown}",
            stats.gpu_frames
        );
        self.label(body, &counts, TextStyle::Caption);
        if stats.local_saves {
            self.label(
                body,
                app_text("Local saves verified", "已验证本地存档"),
                TextStyle::Caption,
            );
        }
        if let Some(rate) = stats.observed_cadence {
            self.label(body, &session_cadence(rate), TextStyle::Caption);
        }
        if let Some(time) = stats.rx_to_presented {
            let label = app_text("Mac frame receipt to presentation", "Mac 收帧到呈现");
            let sample = if time.truncated {
                app_text("samples, capped", "个样本，已截断")
            } else {
                app_text("samples", "个样本")
            };
            let ms = |ns: u64| ns as f64 / 1_000_000.;
            let detail = format!(
                "{label} ({} {sample})\nP50 {:.1} ms   P95 {:.1} ms   P99 {:.1} ms",
                time.samples,
                ms(time.p50_ns),
                ms(time.p95_ns),
                ms(time.p99_ns)
            );
            self.label(body, &detail, TextStyle::Caption);
        }
        if let Some(audio) = stats.playback {
            let issue = if audio.unavailable != 0 {
                Some(app_text(
                    "Audio output was unavailable.",
                    "音频输出设备不可用。",
                ))
            } else if audio.transport_error != 0 || audio.rejected_packets != 0 {
                Some(app_text(
                    "Audio stream was interrupted.",
                    "音频传输出现中断。",
                ))
            } else if audio.busy_frames != 0
                || audio.guest_drops != 0
                || audio.callback_frames < audio.queued_frames
            {
                Some(app_text("Some audio was skipped.", "部分音频未能播放。"))
            } else {
                None
            };
            if let Some(issue) = issue {
                self.label(body, issue, TextStyle::Caption);
            }
        }
    }

    fn scene12_preview(
        &mut self,
        state: machines::Preview<crate::game_session::libre::LibreStats>,
        enabled: bool,
    ) {
        use machines::Preview;
        let body = self.preview_card("Scene12 (D3D12)", "cube");
        self.label(
            &body,
            &tr(match state {
                Preview::Ready => {
                    "Interactive Windows x64 demo on ARM64 Linux using UMU11, FEX and VKD3D-Proton."
                }
                Preview::Active => "Preparing or running Scene12. Keep the demo window visible.",
                Preview::Finished(_) => "Demo complete. Frame timing is measured on this Mac.",
            }),
            TextStyle::Body,
        );
        if let Preview::Finished(stats) = &state {
            self.preview_stats(&body, stats, false);
        } else {
            self.label(
                &body,
                &tr(
                    "Click the window to focus it. The demo closes automatically after four views.",
                ),
                TextStyle::Caption,
            );
        }
        if state != Preview::Active {
            let title = "Run Scene12";
            self.buttons(&body, vec![(title, Action::Confirm(
                "Run the Scene12 demo?",
                tr("Starts a temporary offline ARM64 Linux guest with 4 GiB of memory and a read-only system disk. Scene12 closes automatically after four views.").into_owned(),
                title,
                Request::Play(crate::game_session::Game::Scene12),
            ))], enabled);
        }
        ui::arranged(&self.content.body, &ui::card(&body, self.mtm), true);
    }

    fn libre_preview(
        &mut self,
        state: machines::Preview<crate::game_session::libre::LibreStats>,
        enabled: bool,
        game: crate::game_session::Game,
    ) {
        use crate::game_preview::FteKit::Sustain92;
        use crate::game_session::Game;
        use machines::Preview;
        let x64 = matches!(game, Game::Fte(_));
        let sustain = matches!(game, Game::Fte(Sustain92));
        let body = self.game_card(match game {
            Game::Fte(Sustain92) => "LibreQuake x64 frame pacing",
            Game::Fte(_) => "LibreQuake x64 preview",
            _ => "LibreQuake preview",
        });
        self.label(&body, &tr(match state {
            Preview::Ready if sustain => "92 scripted steps test movement, aiming and firing. No keyboard or mouse required.",
            Preview::Active if sustain => "Running the test. Leave the game visible until it closes.",
            Preview::Finished(_) if sustain => "Test complete. Frame rates cover the sustained movement sequence only.",
            Preview::Ready if x64 => "Windows x64 via Proton 11 and DXVK. Up to 78 seconds offline, without audio or saved progress.",
            Preview::Active if x64 => "Preparing or playing LibreQuake x64. Press and release F10 to quit.",
            Preview::Ready => "Vulkan on Linux. Play offline for up to 90 seconds without audio or saved progress.",
            Preview::Active => "Preparing or playing LibreQuake. Use the game menu to quit.",
            Preview::Finished(_) => "Level loaded. The temporary Linux disk was removed.",
        }), TextStyle::Body);
        if let Preview::Finished(stats) = &state {
            self.preview_stats(&body, stats, sustain);
        }
        self.label(&body, &tr(if sustain {
            "Presentation timing is measured on the Mac, not inside the game."
        } else if x64 {
            "Click inside the game and move the mouse. F8 captures it, Esc releases it. WASD moves, left click fires, right click jumps. F10 quits. Hold Fn for media keys."
        } else {
            "Focus the window. Move with WASD, aim with the mouse, click to fire and press Space to jump."
        }), TextStyle::Caption);
        if state != Preview::Active {
            let (title, question) = match game {
                Game::Fte(Sustain92) => ("Run pacing test", "Run the 92-step test?"),
                Game::Fte(_) => ("Play LibreQuake x64", "Start LibreQuake x64?"),
                _ => ("Play LibreQuake", "Start LibreQuake?"),
            };
            self.buttons(&body, vec![(title, Action::Confirm(
                question,
                tr(if sustain {
                    "Starts a temporary offline Linux guest with 4 GiB of memory. The game closes automatically."
                } else if x64 {
                    "Checks the local files and starts a temporary offline Linux guest with 4 GiB of memory. Quit with F10 or Fn-F10."
                } else {
                    "Checks the local files and starts a temporary offline Linux guest with 2 GiB of memory. Use the game menu to quit."
                }).into_owned(),
                title,
                Request::Play(game),
            ))], enabled);
        }
        ui::arranged(&self.content.body, &ui::card(&body, self.mtm), true);
    }

    fn preview_stats(
        &mut self,
        body: &NSStackView,
        stats: &crate::game_session::libre::LibreStats,
        sustain: bool,
    ) {
        let line = tr_format(
            "Input packets: {packets}   Frames shown: {unique}   Missing timestamps: {missing}",
            &[
                ("packets", &stats.input_packets.to_string()),
                ("unique", &stats.unique_presented.to_string()),
                ("missing", &stats.display.unreported.to_string()),
            ],
        );
        self.label(body, &line, TextStyle::Caption);
        if stats.rx_to_presented_samples > 0 {
            let ms = |ns: u64| format!("{:.2}", ns as f64 / 1_000_000.0);
            let timing = tr_format(
                "Host receipt to display (ms)   P50 {mid}   P95 {tail}   P99 {high}",
                &[
                    ("mid", &ms(stats.rx_to_presented_p50_ns)),
                    ("tail", &ms(stats.rx_to_presented_p95_ns)),
                    ("high", &ms(stats.rx_to_presented_p99_ns)),
                ],
            );
            self.label(body, &timing, TextStyle::Caption);
        }
        if sustain && let Some(ns) = stats.cadence.and_then(|c| c.first_fire_gap_ns) {
            let line = tr_format(
                "First shot: longest frame interval {gap} ms",
                &[("gap", &format!("{:.2}", ns as f64 / 1_000_000.0))],
            );
            self.label(body, &line, TextStyle::Caption);
        }
        let rate = stats.cadence.and_then(|c| {
            if sustain {
                c.scripted_play
            } else {
                Some(c.observed)
            }
        });
        if let Some(rate) = rate
            && let Some(low) = rate.low_1pct_millifps
        {
            let fps = |v: u64| format!("{:.1}", v as f64 / 1000.0);
            let line = tr_format(
                "Presented: {avg} FPS   1% low: {low} FPS",
                &[("avg", &fps(rate.average_millifps)), ("low", &fps(low))],
            );
            self.label(body, &line, TextStyle::Caption);
            if let Some(pair) = rate.longest_gap_endpoints {
                let ms = |ns: u64| format!("{:.2}", ns as f64 / 1_000_000.0);
                let line = tr_format(
                    "Longest frame: {gap} ms apart on screen, {rx} ms apart on arrival",
                    &[
                        ("gap", &ms(rate.longest_gap_ns)),
                        ("rx", &ms(pair.rx_interval_ns)),
                    ],
                );
                self.label(body, &line, TextStyle::Caption);
            }
        } else if sustain {
            self.label(
                body,
                &tr("Not enough verified timestamps for frame pacing."),
                TextStyle::Caption,
            );
        }
    }

    fn proton_check(
        &mut self,
        kit: crate::game_preview::ProtonKit,
        state: machines::Preview<crate::game_session::proton::Stats>,
        enabled: bool,
    ) {
        use machines::Preview;
        let body = self.game_card("Sopwith · DirectX 12");
        let title = "Run Proton check";
        match state {
            Preview::Ready => {
                self.label(
                    &body,
                    &tr("Windows x64 via Proton 11 on Linux. Automated test only."),
                    TextStyle::Body,
                );
                if kit == crate::game_preview::ProtonKit::R26 {
                    self.label(
                        &body,
                        &tr("Includes the D3D12 to Vulkan topology check."),
                        TextStyle::Caption,
                    );
                }
            }
            Preview::Active => self.label(
                &body,
                &tr("Testing game input and display. Keep the game visible. No clicks needed."),
                TextStyle::Body,
            ),
            Preview::Finished(stats) => {
                let result = tr_format(
                    "Game frames: {shown}/301   Actions: {actions}/3   Readbacks: {reads}/6",
                    &[
                        ("shown", &stats.game_presented.to_string()),
                        ("actions", &stats.input_pairs.to_string()),
                        ("reads", &stats.readbacks.to_string()),
                    ],
                );
                self.label(&body, &result, TextStyle::Body);
                if stats.experiment == crate::game_preview::ProtonKit::R26 {
                    self.label(
                        &body,
                        &tr("D3D12 to Vulkan topology verified for Sopwith."),
                        TextStyle::Caption,
                    );
                }
                if !stats.diagnostic_free {
                    self.label(
                        &body,
                        &tr("The game ran, but the runtime logged diagnostics."),
                        TextStyle::Caption,
                    );
                }
            }
        }
        if state != Preview::Active {
            self.buttons(&body, vec![(title, Action::Confirm(
                "Run the DirectX 12 check?",
                tr("Starts an offline Linux guest with 2 GiB of memory. It runs 301 frames and shuts down automatically.").into_owned(),
                title,
                Request::Play(crate::game_session::Game::ProtonQa(kit)),
            ))], enabled);
        }
        ui::arranged(&self.content.body, &ui::card(&body, self.mtm), true);
    }

    fn windows_game(&mut self, view: &machines::View, enabled: bool) {
        use crate::game_session::Game;
        use machines::Preview;
        let body = self.game_card("Sopwith on Windows ARM");
        let classic = view.windows_game;
        let warm = view.windows_ready;
        let direct = view.windows_direct;
        let playing = direct == Some(Preview::Active);
        let console = classic == Some(Preview::Active) || warm == Some(Preview::Active);
        if playing || console {
            let hint = if playing {
                "Run D:\\QA.CMD on the guest desktop. Approve once, then click the game to play. Use the green button for full screen."
            } else {
                "Leave the console open. Once the desktop is ready, choose Win+R, Type D:\\QA.CMD, then Enter."
            };
            self.label(&body, &tr(hint), TextStyle::Body);
            let hint = if playing {
                "After the game, shut down the guest from the console. Closing the game does not shut Windows down."
            } else {
                "Play in the game window. After it closes, dismiss the pause prompt. In the console choose Win+R, Type shutdown, then Enter."
            };
            self.label(&body, &tr(hint), TextStyle::Caption);
        } else {
            let completed = matches!(direct, Some(Preview::Finished(_)))
                || matches!(classic, Some(Preview::Finished(_)))
                || matches!(warm, Some(Preview::Finished(_)));
            let text = if completed {
                "Windows shut down. The temporary disk was removed."
            } else {
                "Developer preview. Boots a temporary Windows copy with a separate game window."
            };
            self.label(&body, &tr(text), TextStyle::Body);
            if let Some(Preview::Finished(stats)) = direct {
                self.label(&body, &tr_format("Direct: {visible} of {total} frames with display times. Inputs on timed frames: {inputs} of {used}.",
                    &[("visible", &stats.display.presented_timestamps.to_string()), ("total", &stats.display.gpu_frames.to_string()),
                      ("inputs", &stats.consumed_on_timed_frames.to_string()), ("used", &stats.consumed.to_string())]), TextStyle::Caption);
                if !stats.joint_accepted {
                    self.label(
                        &body,
                        &tr("The input and display check was incomplete."),
                        TextStyle::Caption,
                    );
                }
            }
            let warmed = matches!(warm, Some(Preview::Finished(_)));
            if let Some(Preview::Finished(stats)) = if warmed { warm } else { classic } {
                if warmed {
                    self.label(&body, &tr("The first game frame received a display timestamp. The warm-up frame is not counted."), TextStyle::Caption);
                }
                let line = tr_format(
                    "GPU frames: {gpu}   Presented: {shown}   Missing timestamps: {missing}",
                    &[
                        ("gpu", &stats.display.gpu_frames.to_string()),
                        ("shown", &stats.display.presented_timestamps.to_string()),
                        ("missing", &stats.display.unreported.to_string()),
                    ],
                );
                self.label(&body, &line, TextStyle::Caption);
                if stats.display.presented_timestamps == 0 {
                    self.label(
                        &body,
                        &tr(crate::game_session::NO_DISPLAY_TIMES),
                        TextStyle::Caption,
                    );
                }
            }
            let mut buttons = Vec::new();
            if direct.is_some() {
                let button = "Direct presentation";
                buttons.push((button, Action::Confirm(
                    "Start the direct game preview?",
                    tr("This offline Windows copy needs your approval in the console. Click inside the game to start. Shut down Windows afterwards. Progress is not saved.").into_owned(),
                    button, Request::Play(Game::WindowsScanout),
                )));
            }
            if warm.is_some() {
                let button = "Prewarm window";
                buttons.push((button, Action::Confirm(
                    "Prepare the window before play?",
                    tr("Starts a temporary Windows guest. Run D:\\QA.CMD in its console. The game waits for the window to be ready. Shut down Windows afterwards. Progress is not saved.").into_owned(),
                    button, Request::Play(Game::WindowsReady),
                )));
            }
            if classic.is_some() {
                let button = if direct.is_some() || warm.is_some() {
                    "Compatibility window"
                } else {
                    "Play on Windows"
                };
                buttons.push((button, Action::Confirm(
                    "Start the Windows preview?",
                    tr("Boots a copy of the prepared Windows guest. Use the console controls to start the game and shut down Windows afterwards. Progress is not saved.").into_owned(),
                    button, Request::Play(Game::WindowsSopwith),
                )));
            }
            self.buttons(&body, buttons, enabled);
        }
        ui::arranged(&self.content.body, &ui::card(&body, self.mtm), true);
    }

    fn preview(
        &mut self,
        state: machines::Preview,
        kits: &[crate::game_preview::Kit],
        enabled: bool,
    ) {
        use crate::game_preview::Kit;
        use machines::Preview;
        let body = self.game_card("Sopwith preview");
        let status = match state {
            Preview::Ready => "20 seconds in a temporary Linux guest. No network or saved disk.",
            Preview::Active => "Game preview in progress. Press Escape in the game to finish.",
            Preview::Finished(stats) if stats.input_pairs == 0 => {
                "No input recorded. Click the game window before playing."
            }
            Preview::Finished(_) => "Game input verified. The temporary guest has stopped.",
        };
        self.label(&body, &tr(status), TextStyle::Body);
        if let Preview::Finished(stats) = state {
            let metrics = tr_format(
                "Key pairs: {keys}   GPU frames: {gpu}   Display timestamps: {shown}",
                &[
                    ("keys", &stats.input_pairs.to_string()),
                    ("gpu", &stats.display.gpu_frames.to_string()),
                    ("shown", &stats.display.presented_timestamps.to_string()),
                ],
            );
            self.label(&body, &metrics, TextStyle::Caption);
            if stats.display.presented_timestamps == 0 {
                self.label(
                    &body,
                    &tr(crate::game_session::NO_DISPLAY_TIMES),
                    TextStyle::Caption,
                );
            }
            if let Some(bytes) = stats.transfer_bytes {
                self.label(
                    &body,
                    &tr_format(
                        "Delta transfer: {bytes} bytes across the VM boundary",
                        &[("bytes", &bytes.to_string())],
                    ),
                    TextStyle::Caption,
                );
            }
        }
        self.label(
            &body,
            &tr("Arrow keys, X, Space, B, H and F. Escape to exit."),
            TextStyle::Caption,
        );
        if kits.contains(&Kit::Gamepad) {
            self.label(&body, &tr("Controller mode: P cycles paired controllers, Return selects, 0 switches back to keyboard."), TextStyle::Caption);
        }
        if state != Preview::Active {
            let choices = kits.iter().map(|&kit| {
                let title = match kit {
                    Kit::Portable => "Play Sopwith",
                    Kit::Delta => "Play with Delta Transfer",
                    Kit::Gamepad => "Play with Controller",
                };
                (title, Action::Confirm(
                    "Start Sopwith?",
                    tr("This starts an offline 512 MiB guest and opens a game window for up to 20 seconds.").into_owned(),
                    title,
                    Request::Play(crate::game_session::Game::Sopwith(kit)),
                ))
            }).collect();
            self.buttons(&body, choices, enabled);
        }
        ui::arranged(&self.content.body, &ui::card(&body, self.mtm), true);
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
                "{}  {}   ·   {} vCPU   ·   {} MiB RAM   ·   {} GiB {}   ·   {}",
                spec.provider.label(spec.translation),
                spec.arch,
                spec.cpus,
                spec.memory_mib,
                spec.disk_gib,
                tr("Disk"),
                tr(network_label(spec.provider, entry.offline))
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
            if !row.active() && entry.offline && !limits.linux_offline {
                self.label(&body, &tr(OFFLINE_UNAVAILABLE), TextStyle::Body);
            } else if !row.active() && !view.supports(entry) {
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
        if view.offer_replacement(row) {
            self.label(&body, &tr("The original installer is unavailable. Start the installed system from disk, or choose another installer for this boot only."), TextStyle::Caption);
        } else if !row.active()
            && !row.busy
            && !view.working
            && row.allocated.is_some()
            && view.supports(entry)
            && !row.can_install
            && let Some(image) = &spec.installer
        {
            let hint = tr(
                "To reinstall, reconnect the original installer and recheck it. Disk startup does not require the installer.",
            );
            self.label(
                &body,
                &format!("{hint}\n{}", image.display()),
                TextStyle::Caption,
            );
        } else if row.saved_installer_failed && row.can_install {
            self.label(&body, &tr("The installer could not start. Retry it on this machine instead of creating another disk."), TextStyle::Body);
        }
        if row.data_iso_attached {
            self.label(
                &body,
                &tr("Read-only data ISO attached for this session only."),
                TextStyle::Body,
            );
        } else if row.installer && spec.provider == Provider::MacOS {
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
        if let Some(report) = row.windows_graphics {
            use machines::WindowsGraphics::*;
            let text = match report.d3d11 {
                Waiting => {
                    "Windows: run cocoa-way-guest-windows-arm64.exe --virtio-diagnostics in the guest."
                }
                Unavailable => {
                    "No valid Windows report. Check the ARM64 serial driver and Guest Tools."
                }
                Unsupported => "This version of Guest Tools does not support graphics reports.",
                NoCandidate => "Windows reported no eligible D3D11 adapter.",
                Untested => "Windows could not test a D3D11 device.",
                Failed => "D3D11 device creation failed in Windows.",
                Level110 => {
                    "Windows reported D3D11 feature level 11.0. Host acceleration is unverified."
                }
                Level111 => {
                    "Windows reported D3D11 feature level 11.1. Host acceleration is unverified."
                }
            };
            self.label(&body, &tr(text), TextStyle::Caption);
            if report.d3d11 == Waiting {
                self.label(
                    &body,
                    &tr("To also test D3D12, use --virtio-diagnostics-d3d12 instead."),
                    TextStyle::Caption,
                );
            } else if let Some(test) = report.d3d12 {
                use machines::WindowsD3D12 as D12;
                let text = match test {
                    D12::MissingRuntime => "Windows did not expose the D3D12 device creation API.",
                    D12::NoCandidate => "Windows reported no eligible D3D12 adapter.",
                    D12::Untested => "Windows could not test a D3D12 device.",
                    D12::Failed => "D3D12 device creation failed in Windows.",
                    D12::Created => {
                        "Windows created a D3D12 device. Rendering and host acceleration are unverified."
                    }
                };
                self.label(&body, &tr(text), TextStyle::Caption);
            }
        }
        if row.viewer_playback() {
            self.label(
                &body,
                app_text(
                    "VM audio output requested · Requires Linux support · No microphone",
                    "已请求虚拟机声音输出 · 需 Linux 支持 · 无麦克风",
                ),
                TextStyle::Caption,
            );
        }
        if let Some(phase) = row.viewer_phase() {
            self.viewer(&body, row, phase, view);
        }
        self.machine_actions(&body, row, view);
        let card = ui::card(&body, mtm);
        ui::arranged(&self.content.body, &card, true);
    }

    fn viewer(&mut self, body: &NSStackView, row: &Row, phase: ViewerPhase, view: &machines::View) {
        use ViewerAction::*;
        use ViewerPhase::*;
        let enabled = !view.working;
        let caps = view.limits.as_ref();
        let media = caps.is_some_and(|caps| caps.bridge_media);
        let clipboard = row.viewer_clipboard();
        if clipboard && matches!(phase, Offered | Accepted) {
            self.label(body, app_text(
                "Manual clipboard only for apps started with --clipboard. Cmd+Shift+V to Linux, Cmd+Shift+C to Mac. Add Option for PNG. Paste in the destination app.",
                "仅对带 --clipboard 启动的应用有效。Cmd+Shift+V 传至 Linux，Cmd+Shift+C 传至 Mac，加按 Option 传 PNG。在目标应用中另行粘贴。",
            ), TextStyle::Caption);
        }
        if phase == Offered
            && let Some(names) = row.viewer_choices()
        {
            let hint = app_text(
                "Choose only an app you offered in Linux. Linux supplies the names. The selected app can open windows and receive input while focused.",
                "只选择你刚在 Linux 中提供的应用。名称由客体提供，选中的应用可以打开窗口，并在聚焦时接收键鼠输入。",
            );
            self.label(body, hint, TextStyle::Body);
            let mut buttons = Vec::new();
            // The command retains the original offer, even if the machine list changes mid-menu.
            let choices = names
                .iter()
                .enumerate()
                .filter_map(|(index, name)| {
                    let req = row.viewer_request(Pick(u8::try_from(index).ok()?))?;
                    Some(((), name.clone(), Action::Send(req)))
                })
                .collect();
            let title = app_text("Choose and Allow Once…", "选择并允许一次…");
            buttons.extend(self.action_menu(title, choices, enabled));
            if let Some(request) = row.viewer_request(Skip) {
                buttons.push(self.button("Skip Request", Action::Send(request), enabled));
            }
            self.button_row(body, &buttons);
            return;
        }
        let (hint, choices): (&str, &[(&str, ViewerAction)]) = match phase {
            Waiting => {
                let hint = app_text(
                    "Run in the bridge folder as a regular Linux user:",
                    "在 Linux 中，用普通用户进入桥接程序所在目录后运行：",
                );
                let label = self.content.label(hint, TextStyle::Body, self.mtm);
                let guide = self.button(
                    app_text("Setup & Troubleshooting…", "准备与排查…"),
                    Action::ViewerGuide {
                        media,
                        clipboard,
                        playback: row.viewer_playback(),
                    },
                    enabled,
                );
                ui::arranged(body, &ui::toolbar(&label, &guide, self.mtm), true);
                let flag = if clipboard { " --clipboard" } else { "" };
                self.label(
                    body,
                    &format!("./cocoa-way-bridge app{flag} /usr/bin/foot"),
                    TextStyle::Mono,
                );
                if caps.is_some_and(|caps| caps.viewer_choices) {
                    let tip = app_text(
                        "Or choose one on this Mac (up to 8 apps, no arguments):",
                        "也可在 Mac 上选一个（最多 8 个应用，不带参数）：",
                    );
                    self.label(
                        body,
                        &format!(
                            "{tip}\n./cocoa-way-bridge offer{flag} /usr/bin/foot /usr/bin/firefox"
                        ),
                        TextStyle::Caption,
                    );
                }
                return;
            }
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

#[cfg(feature = "desktop-seat-lab")]
fn desktop_seat_rows(language: Language) -> [(&'static str, TextStyle); 2] {
    let note = match language {
        Language::SimplifiedChinese => "Plyra 开发者窗口说明：不检查或启动虚拟机。",
        Language::TraditionalChinese => "Plyra 開發者視窗說明：不檢查或啟動虛擬機器。",
        Language::Japanese => {
            "Plyra 開発者ウインドウの説明のみ。仮想マシンの確認や起動は行いません。"
        }
        Language::Korean => "Plyra 개발자 창 안내입니다. 가상 머신을 확인하거나 시작하지 않습니다.",
        Language::German => {
            "Plyra-Entwicklerfenster: nur Anleitung, keine VM-Prüfung und kein Start."
        }
        Language::French => {
            "Guide de la fenêtre de développement Plyra. Aucune vérification ni aucun démarrage de VM."
        }
        Language::Spanish => {
            "Guía de la ventana de desarrollo de Plyra. No comprueba ni inicia máquinas virtuales."
        }
        Language::Portuguese => {
            "Guia da janela de desenvolvimento do Plyra. Não verifica nem inicia máquinas virtuais."
        }
        Language::Russian => {
            "Справка об окне разработчика Plyra. Виртуальная машина не проверяется и не запускается."
        }
        _ => "Plyra developer window guide only. No VM check or launch.",
    };
    // Separate wrapping labels: Mono permits character breaks on narrow panels.
    [
        (note, TextStyle::Caption),
        ("cocoa-wayctl desktop-seat info", TextStyle::Mono),
    ]
}

#[cfg(all(test, feature = "desktop-seat-lab"))]
#[test]
fn desktop_seat_narrow_rows() {
    for language in Language::ALL {
        let [(note, style), (command, code)] = desktop_seat_rows(language);
        assert!(matches!(
            (style, code),
            (TextStyle::Caption, TextStyle::Mono)
        ));
        assert_eq!(command, "cocoa-wayctl desktop-seat info");
        assert!(!note.contains(command));
        match language {
            Language::SimplifiedChinese => assert!(note.contains("不检查或启动虚拟机")),
            Language::TraditionalChinese => assert!(note.contains("不檢查或啟動虛擬機器")),
            _ => assert!(note.contains("Plyra")),
        }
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

const OFFLINE_UNAVAILABLE: &str =
    "Offline mode needs a newer VM helper. Update Cocoa-Way or explicitly restore shared NAT.";
const OFFLINE_SCOPE: &str = "Offline mode is saved only in this list. Removing and re-adding the machine restores shared NAT.";
const RESTORE_NAT: &str = "Restore Shared NAT";
const RESTORE_NAT_TITLE: &str = "Restore shared NAT?";
const RESTORE_NAT_NOTICE: &str =
    "From the next start, the guest can use this Mac's network connection.";

fn network_label(provider: Provider, offline: bool) -> &'static str {
    if provider.windows() || (provider == Provider::Linux && offline) {
        "Network: Offline"
    } else {
        "Network: Shared NAT"
    }
}

fn offline_available(provider: Provider, host: Option<&machines::Limits>) -> bool {
    provider == Provider::Linux && host.is_some_and(|limits| limits.linux_offline)
}

fn network_action(entry: &Entry, view: &machines::View) -> Option<(&'static str, Action)> {
    if entry.spec.provider != Provider::Linux || view.working {
        return None;
    }
    // Older helpers cannot boot offline, but a local preference can still be cleared.
    if entry.offline {
        return Some((
            "Restore Shared NAT…",
            Action::Confirm(
                RESTORE_NAT_TITLE,
                format!("{}\n{}", entry.spec.name, tr(RESTORE_NAT_NOTICE)),
                RESTORE_NAT,
                Request::SetOffline(entry.clone(), false),
            ),
        ));
    }
    (offline_available(entry.spec.provider, view.limits.as_ref()) && view.supports(entry)).then(
        || {
            (
                "Use Offline Mode",
                Action::Send(Request::SetOffline(entry.clone(), true)),
            )
        },
    )
}

fn installer_warning(entry: &Entry, image: &Path, label: &str) -> String {
    format!(
        "{}\n\n{}\n{}\n\n{}\n{}",
        tr(
            "Installation can erase this virtual disk and all guest data. Back up the guest before proceeding. The next normal start uses the disk only."
        ),
        entry.spec.name,
        entry.bundle.join("Disk.raw").display(),
        tr(label),
        image.display()
    )
}

fn boot_actions(
    entry: &Entry,
    can_install: bool,
    retry: bool,
    once: bool,
) -> Vec<(&'static str, Action)> {
    let mut items = Vec::new();
    let mac = entry.spec.provider == Provider::MacOS;
    let start = if retry || once || entry.spec.installer.is_some() && (!mac || !can_install) {
        "Start from Disk"
    } else {
        "Start"
    };
    items.push((
        start,
        Action::Send(Request::Start(entry.clone(), Boot::Disk)),
    ));
    if let Some(image) = &entry.spec.installer {
        if can_install {
            let (title, question, button) = if mac {
                (
                    if retry {
                        "Retry macOS installation…"
                    } else {
                        "Reinstall macOS..."
                    },
                    "Install macOS from the restore image?",
                    "Install macOS",
                )
            } else {
                let title = if retry {
                    "Retry Installer"
                } else if entry.spec.provider.windows() {
                    "Boot installer"
                } else {
                    "Boot from ISO"
                };
                (title, "Boot from the saved installer?", "Boot installer")
            };
            let action = Action::Confirm(
                question,
                installer_warning(entry, image, "Saved installer:"),
                button,
                Request::Start(entry.clone(), Boot::Installer),
            );
            items.insert(if retry { 0 } else { 1 }, (title, action));
        } else if !once {
            // An IPSW (or an older helper) needs the original path. Rescan only;
            // never replay the failed boot when the volume comes back.
            items.push(("Recheck Installer", Action::Send(Request::Refresh)));
        }
    }
    if once {
        let title = if can_install {
            "Boot from Another Installer…"
        } else {
            "Choose Boot Installer…"
        };
        items.push((title, Action::InstallerOnce(entry.clone())));
    }
    items
}

fn actions(row: &Row, view: &machines::View) -> Vec<(&'static str, Action)> {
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
                if !row.shutdown_requested {
                    items.push(("Shut Down", Action::Send(row.command(Op::Shutdown))));
                }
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
        } else if view.supports(entry) {
            items = boot_actions(
                entry,
                row.can_install,
                row.saved_installer_failed,
                view.installer_once_available(row),
            );
            if view.limits.as_ref().is_some_and(|caps| caps.data_iso)
                && entry.spec.provider != Provider::MacOS
            {
                items.push(("Start + Data ISO…", Action::DataIso(entry.clone())));
            }
            if entry.spec.provider == Provider::WindowsHvf && entry.spec.arch == "arm64" {
                items.push((
                    "Start + Diagnostics",
                    Action::Send(Request::Start(entry.clone(), Boot::WindowsDiagnostics)),
                ));
            }
            if view.windows_diagnostics_iso_available(row) {
                items.push((
                    app_text(
                        "Start + Diagnostics & Tools ISO…",
                        "启动并诊断（挂载工具 ISO）…",
                    ),
                    Action::WindowsDiagnosticsIso(entry.clone()),
                ));
            }
            if entry.spec.provider == Provider::Linux {
                items.push((
                    "Start + Guest Tools",
                    Action::Send(Request::Start(entry.clone(), Boot::GuestTools)),
                ));
                if view.viewer_available() && entry.spec.arch == "arm64" {
                    items.push((
                        "Start + App Windows",
                        Action::Send(Request::Start(entry.clone(), Boot::Viewer)),
                    ));
                    if view.viewer_playback_available(row) {
                        items.push((
                            app_text("App Windows Startup Options…", "应用窗口启动选项…"),
                            Action::ViewerOptions(entry.clone()),
                        ));
                    } else if view.viewer_clipboard_available(row) {
                        items.push(("Start + Manual Clipboard…", Action::Confirm(
                            "Enable manual clipboard transfers for this boot?",
                            format!("{name}\n\n{}", tr("Allow transfers for trusted Linux apps only. In a focused app window, Cmd+Shift+V sends Mac text to Linux. Cmd+Shift+C replaces the Mac clipboard with the Linux selection. Add Option for PNG. Nothing syncs automatically.")),
                            "Start", Request::Start(entry.clone(), Boot::ViewerClipboard),
                        )));
                    }
                }
            }
        }
        if row.allocated.is_some() && matches!(row.state, State::Stopped | State::Failed) {
            items.extend(network_action(entry, view));
        }
        if !view.working && row.can_edit_resources() && view.supports(entry) {
            items.push((
                app_text("Edit CPU & Memory…", "编辑 CPU 和内存…"),
                Action::EditResources(entry.clone()),
            ));
        }
        let mut notice = format!(
            "{name}\n{}",
            tr("The machine and its disks will stay on this Mac.")
        );
        if entry.offline {
            notice.push_str(&format!("\n{}", tr(OFFLINE_SCOPE)));
        }
        items.push((
            "Remove from List",
            Action::Confirm(
                "Remove from List",
                notice,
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

fn app_text(en: &'static str, zh: &'static str) -> &'static str {
    if crate::i18n::current_language() == Language::SimplifiedChinese {
        zh
    } else {
        en
    }
}

fn session_cadence(rate: crate::game_session::cadence::Rate) -> String {
    let fps = |value: u64| {
        let hz = value as f64 / 1000.;
        if value < 1000 {
            format!("{hz:.3}")
        } else {
            format!("{hz:.1}")
        }
    };
    let elapsed = |ns: u64| {
        if ns < 1_000_000_000 {
            format!("{:.1} ms", ns as f64 / 1_000_000.)
        } else {
            format!("{:.2} s", ns as f64 / 1_000_000_000.)
        }
    };
    let avg = app_text("Session average (including pauses)", "全程平均（含停顿）");
    let span = app_text("Observed", "观测时长");
    let gap = app_text("Longest presentation gap", "最长呈现间隔");
    let mut line = format!("{avg}: {} FPS", fps(rate.average_millifps));
    if let Some(low) = rate.low_1pct_millifps {
        line.push_str(&format!("   1% low: {} FPS", fps(low)));
    }
    format!(
        "{line}\n{span}: {}   {gap}: {}",
        elapsed(rate.span_ns),
        elapsed(rate.longest_gap_ns)
    )
}

fn choose_windows_diagnostics_iso(entry: Entry) {
    // A modal picker can outlive the row or a change in helper capabilities.
    let ready = || {
        if crate::lifecycle_producers::GLOBAL.closing()
            || !panel_is_visible()
            || *SELECTED_NAV.lock().unwrap() != NAV_MACHINES
        {
            return false;
        }
        let view = machines::snapshot();
        if view
            .rows
            .iter()
            .any(|row| row.entry == entry && view.windows_diagnostics_iso_available(row))
        {
            return true;
        }
        show_error_alert(&tr("The machine state changed. Reload and try again."));
        false
    };
    if !ready() {
        return;
    }
    let title = format!(
        "{} · {}",
        entry.spec.name,
        app_text("Windows ARM Diagnostics", "Windows ARM 诊断",)
    );
    if let Some((path, pin)) = crate::game_preview::library::windows_tools() {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let choice = unsafe {
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&NSString::from_str(&title));
            alert.setInformativeText(&NSString::from_str(app_text(
                "Attach the read-only disc for this boot. In Windows, run Graphics.cmd to check D3D11 and D3D12 locally, or Diagnostics.cmd to send results here via a signed VirtIO serial driver. Neither installs drivers.",
                "仅本次挂载只读光盘。进入 Windows 后，双击 Graphics.cmd 在虚拟机内查看 D3D11 和 D3D12 检测结果。要将结果传回此处，请运行 Diagnostics.cmd（需要已签名的 VirtIO 串口驱动）。两者都不会安装驱动。",
            )));
            alert.addButtonWithTitle(&NSString::from_str(&tr("Cancel")));
            alert.addButtonWithTitle(&NSString::from_str(app_text(
                "Start with Included Disc",
                "使用随附工具盘启动",
            )));
            alert.addButtonWithTitle(&NSString::from_str(app_text(
                "Choose Another ISO…",
                "选择其他 ISO…",
            )));
            alert.runModal()
        };
        if !ready() {
            return;
        }
        match choice {
            1001 => {
                if let Err(err) = machines::start_with_diagnostics_iso(entry, &path, Some(pin)) {
                    show_error_alert(&tr(&err));
                }
                return;
            }
            1002 => {}
            _ => return,
        }
    }
    let notice = app_text(
        "Choose a trusted local tools ISO (non-bootable ISO 9660, up to 8 GiB). Installed Windows starts from disk with diagnostics and read-only access to all ISO files for this session. Cocoa-Way does not boot from the ISO or install drivers.",
        "请选择可信的本地工具光盘（不可引导的 ISO 9660，最大 8 GiB）。从系统盘启动已安装的 Windows 并启用诊断。仅本次以只读方式挂载，虚拟机可读取光盘全部文件。不会从光盘启动或安装驱动。",
    );
    if let Some(path) = choose_panel(&title, Some(&["iso"]), None, Some((notice, "Start")))
        && ready()
        && let Err(err) = machines::start_with_diagnostics_iso(entry, &path, None)
    {
        show_error_alert(&tr(&err));
    }
}

fn viewer_guide_rows(
    media: bool,
    clipboard: bool,
    playback: bool,
) -> Vec<(&'static str, TextStyle)> {
    use TextStyle::{Body, Mono, Section};
    let mut rows = vec![(
        app_text(
            "1. Prepare the bridge in Linux",
            "1. 在 Linux 中准备桥接程序",
        ),
        Section,
    )];
    if media {
        rows.extend([
            (app_text(
                "Open the read-only COCOA_WAY disk in Linux. If it contains install.sh, open a terminal there as a regular user, never root:",
                "在 Linux 中打开 COCOA_WAY 只读盘。如有 install.sh，请在该目录用普通用户打开终端，切勿使用 root：",
            ), Body),
            ("sh ./install.sh", Mono),
            (app_text(
                "Optional shortcut: check sh ./install.sh --help for --menu. Choose 1–8 installed ELF programs. If the help lists /usr/bin, a name like foot works there. Otherwise use full paths such as /usr/bin/foot.",
                "如 sh ./install.sh --help 列出 --menu，可改为设置 1 至 8 个已安装程序的快捷入口（仅 ELF 文件）。帮助中有 /usr/bin 时可直接写程序名，否则请写完整路径，如 /usr/bin/foot。",
            ), Body),
            ("sh ./install.sh --menu foot", Mono),
            (app_text(
                "Next time, open Cocoa-Way App Windows in the Linux menu and choose one app on the Mac. No saved approval or clipboard access.",
                "以后在 Linux 菜单打开“Cocoa-Way 应用窗口”，再到 Mac 选择一个应用。不会保存授权，也不启用剪贴板。",
            ), Body),
            (app_text(
                "After success, change to the installed folder. No existing version is replaced.",
                "安装成功后进入下方目录。安装程序不会覆盖其他版本。",
            ), Body),
            ("cd \"$HOME/.local/bin\"", Mono),
            (app_text(
                "Without install.sh, copy cocoa-way-bridge from this disk to a folder you own. Open a terminal there and use chmod u+x ./cocoa-way-bridge if needed.",
                "如无 install.sh，请将盘内的 cocoa-way-bridge 复制到自己的目录，在该目录打开终端，必要时运行 chmod u+x ./cocoa-way-bridge。",
            ), Body),
        ]);
    } else {
        rows.extend([
            (app_text(
                "Copy cocoa-way-bridge from the matching kit to a folder you own that allows execution. Open a terminal there as a regular user, never root. If needed, run:",
                "将配套工具包中的 cocoa-way-bridge 复制到自己拥有且允许执行程序的目录。在该目录用普通用户打开终端，切勿使用 root。必要时运行：",
            ), Body),
            ("chmod u+x ./cocoa-way-bridge", Mono),
        ]);
    }
    rows.extend([
        (app_text("2. Check access without launching", "2. 检查权限，不启动应用"), Section),
        (app_text(
            "Replace /absolute/program with the full path to an installed Wayland app. This checks local access, not app compatibility.",
            "将 /absolute/program 换成已安装的 Wayland 应用的绝对路径。此检查只核对本地访问权限，不验证应用兼容性。",
        ), Body),
        ("./cocoa-way-bridge check /absolute/program", Mono),
    ]);
    if clipboard {
        // The bridge in Linux, not the Mac's clipboard toggle, determines check support.
        rows.push((app_text(
            "For manual clipboard, use the five-port check below only if ./cocoa-way-bridge --capabilities shows \"panel_clipboard_check\":true. Older bridges only check four ports with the command above.",
            "需要手动剪贴板时，仅当 ./cocoa-way-bridge --capabilities 显示 \"panel_clipboard_check\":true 才用下方命令检查五个端口。旧版只用上方命令检查四个端口。",
        ), Body));
        rows.push((
            "./cocoa-way-bridge check --clipboard /absolute/program",
            Mono,
        ));
    }
    rows.extend([
        (app_text("3. If access is denied", "3. 如果权限不足"), Section),
        (app_text(
            "Ask the Linux administrator for read/write access for this boot only. Limit it to /dev nodes whose names in /sys/class/virtio-ports match these port names exactly:",
            "请 Linux 管理员仅为本次启动授予当前用户读写权限。只限 /sys/class/virtio-ports 中端口名与下列名称完全匹配的 /dev 设备节点：",
        ), Body),
        ("org.cocoaway.surface.control.v1\norg.cocoaway.surface.input.v1\norg.cocoaway.surface.graphics.v1\norg.cocoaway.surface.cursor.v1", Mono),
    ]);
    if clipboard {
        rows.push((
            app_text("Only with --clipboard:", "仅使用 --clipboard 时另需："),
            Body,
        ));
        rows.push(("org.cocoaway.surface.clipboard.v1", Mono));
    }
    if playback {
        rows.push((app_text("Audio output", "声音输出"), Section));
        rows.push((app_text(
            "Linux needs the virtio_snd driver. Look for playback in /proc/asound/pcm. Requesting output on the Mac does not guarantee sound.",
            "Linux 需要 virtio_snd 驱动。请检查 /proc/asound/pcm 中是否有 playback。Mac 端请求输出不代表一定有声音。",
        ), Body));
    }
    rows
}

fn show_viewer_guide(media: bool, clipboard: bool, playback: bool) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let mut list = ScrollStack::new(6., mtm);
    unsafe {
        list.scroll.setFrame(rect(0., 0., 440., 306.));
        list.body.setSpacing(7.);
        for (text, style) in viewer_guide_rows(media, clipboard, playback) {
            let label = list.label(text, style, mtm);
            ui::arranged(&list.body, &label, true);
        }
        let alert = NSAlert::new(mtm);
        let title = app_text(
            "Linux App Windows · Setup & Troubleshooting",
            "Linux 应用窗口 · 准备与排查",
        );
        alert.setMessageText(&NSString::from_str(title));
        alert.setAccessoryView(Some(&list.scroll));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Close")));
        let _: () = msg_send![&*alert, layout];
        list.reflow();
        list.restore(0.);
        alert.runModal();
    }
}

fn viewer_boot(audio: bool, clipboard: bool) -> Boot {
    match (audio, clipboard) {
        (true, clipboard) => Boot::ViewerAudio { clipboard },
        (false, true) => Boot::ViewerClipboard,
        (false, false) => Boot::Viewer,
    }
}

fn start_viewer_options(entry: Entry) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    // AppKit can process navigation and worker updates during the modal loop.
    let available = || {
        if crate::lifecycle_producers::GLOBAL.closing()
            || !panel_is_visible()
            || *SELECTED_NAV.lock().unwrap() != NAV_MACHINES
        {
            return None;
        }
        let view = machines::snapshot();
        let row = view.rows.iter().find(|r| r.entry == entry)?;
        view.viewer_playback_available(row)
            .then(|| view.viewer_clipboard_available(row))
    };
    let Some(offer_clipboard) = available() else {
        return;
    };
    let title = format!(
        "{} · {}",
        entry.spec.name,
        app_text("App Windows for This Boot", "应用窗口 · 仅本次启动",)
    );
    let boot = unsafe {
        let options = ui::stack(true, 12., mtm);
        let width = 380.0_f64;
        ui::constrain(
            &options,
            objc2_app_kit::NSLayoutAttribute::Width,
            None,
            width,
        );
        let option = |name: &str, detail: &str| {
            let group = ui::stack(true, 2., mtm);
            let check = NSButton::checkboxWithTitle_target_action(
                &NSString::from_str(name),
                None,
                None,
                mtm,
            );
            check.setState(0);
            let note = ui::wrapping_label(detail, TextStyle::Caption, mtm);
            let _: () = msg_send![&*note, setPreferredMaxLayoutWidth: width - 4.0];
            ui::arranged(&group, &check, false);
            ui::arranged(&group, &note, true);
            ui::arranged(&options, &group, true);
            check
        };
        let audio = option(
            app_text("Audio Output", "声音输出"),
            app_text(
                "Request audio output for the whole VM until shutdown. Requires Linux support. No microphone access.",
                "为整台虚拟机请求声音输出，直到关机。需 Linux 支持，不使用麦克风。",
            ),
        );
        let clipboard = offer_clipboard.then(|| option(
            app_text("Manual Clipboard", "手动剪贴板"),
            app_text(
                "Only for trusted apps started with --clipboard. In the focused window, Cmd+Shift+V sends Mac text to Linux. Cmd+Shift+C replaces the Mac clipboard with the Linux selection. Add Option for PNG. No automatic sync.",
                "仅限用 --clipboard 启动的可信应用。窗口聚焦时，Cmd+Shift+V 将 Mac 文本传到 Linux，Cmd+Shift+C 用 Linux 选中的内容替换 Mac 剪贴板。加按 Option 传 PNG，不会自动同步。",
            ),
        ));
        options.setFrame(rect(0., 0., width, options.fittingSize().height.ceil()));
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&title));
        alert.setAccessoryView(Some(&options));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Cancel")));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Start")));
        if alert.runModal() != 1001 {
            return;
        }
        viewer_boot(
            audio.state() == 1,
            clipboard.is_some_and(|check| check.state() == 1),
        )
    };
    if available() == Some(offer_clipboard) {
        send(Request::Start(entry, boot));
    }
}

const HEAVEN_TITLE: &str = "Heaven 4.0 Basic · WoW64 · DX11";

fn heaven_limits() -> &'static str {
    app_text(
        "Experimental WoW64 · DX11. Original Windows Heaven 4.0 Basic only. Temporary offline Linux VM; changes are discarded on exit.",
        "实验性 WoW64 · DX11，仅限 Windows 原版 Heaven 4.0 Basic。在临时离线 Linux 虚拟机中运行，退出不保存。",
    )
}

fn app_library_notice(view: &machines::View, arch: &str) -> &'static str {
    if arch != "arm64" {
        return app_text(
            "Windows app library · Requires ARM64 Cocoa-Way on an Apple silicon Mac.",
            "Windows 应用运行库 · 需要在搭载 Apple 芯片的 Mac 上使用 ARM64 版 Cocoa-Way。",
        );
    }
    if view.working {
        return app_text(
            "Windows app library · Checking…",
            "Windows 应用运行库 · 正在检查…",
        );
    }
    if !view.can_change_app_library() {
        return app_text(
            "Windows app library · Wait for the current session to finish before switching.",
            "Windows 应用运行库 · 当前会话结束后可更换。",
        );
    }
    if let Some(kind) = view.app_storage_error {
        return match kind {
            std::io::ErrorKind::StorageFull => app_text(
                "Free up space on the disk containing the Windows runtime, then try again.",
                "请在 Windows 应用运行包所在的磁盘上腾出空间，然后重试。",
            ),
            _ => app_text(
                "Windows runtime found, but its storage is unavailable. Check the local APFS folder and reload the library.",
                "已找到 Windows 应用运行包，但存储不可用。请检查本机 APFS 文件夹后重载运行库。",
            ),
        };
    }
    let detected =
        view.heaven.is_some() || view.x86.is_some() || view.local_apps.iter().any(Option::is_some);
    match (view.app_library_selected, detected) {
        (false, false) => app_text(
            "Windows apps · No matching runtime. Choose the matching offline Proton library on local APFS storage. No automatic download.",
            "Windows 应用 · 未找到匹配的运行包。请选择本机 APFS 磁盘上配套的离线 Proton 运行库，不会自动下载。",
        ),
        (true, false) => app_text(
            "Windows apps · Selected library offline or incompatible. Check the folder and reload, or choose another library.",
            "Windows 应用 · 已选运行库离线或不匹配。请检查目录并重载，或选择其他运行库。",
        ),
        (false, true) => app_text(
            "A compatible runtime is available in the default library.",
            "已在默认位置找到兼容的运行库。",
        ),
        (true, true) => app_text(
            "Using the selected runtime. Keep its folder available during play.",
            "已使用所选运行库。运行期间请保持目录可用。",
        ),
    }
}

fn app_library_layout(portable: bool) -> &'static str {
    if portable {
        app_text(
            "On local APFS storage, select the parent of LocalSession-*, LocalX86-*, LocalWow64-* or LocalProton-*. Self-contained kits use their own assets/runtime. Other kits also need FTEPayload3 beside them. No copying, installation or launch.",
            "请选择本机 APFS 磁盘上 LocalSession-*、LocalX86-*、LocalWow64-* 或 LocalProton-* 的上级目录。独立包自带 assets/runtime，其他包还需同级的 FTEPayload3。不会复制、安装或启动。",
        )
    } else {
        app_text(
            "Choose the folder containing FTEPayload3 and a matching LocalSession-*, LocalProton-* or LocalWow64-* folder on the original external APFS drive. No copying, installation or launch.",
            "请选择原外置 APFS 盘上的运行库目录，内含 FTEPayload3 及匹配的 LocalSession-*、LocalProton-* 或 LocalWow64-* 子目录。不会复制、安装或启动。",
        )
    }
}

fn app_library_error(kind: std::io::ErrorKind) -> &'static str {
    use std::io::ErrorKind;
    match kind {
        ErrorKind::NotFound => app_text(
            "Library or required files not found. Check the drive and the selected folder.",
            "找不到运行库或所需文件。请检查所选磁盘与目录。",
        ),
        ErrorKind::InvalidInput | ErrorKind::InvalidData | ErrorKind::Unsupported => app_text(
            "Invalid library. Select the folder containing the matching runtime folders on local APFS storage, not an individual runtime.",
            "运行库无效。请选择本机 APFS 磁盘上包含匹配运行包的上级目录，不要选择单个运行包。",
        ),
        ErrorKind::StorageFull => app_text(
            "Not enough free space on that drive. Free up space and choose the library again.",
            "所选磁盘可用空间不足。请腾出空间后重新选择运行库。",
        ),
        ErrorKind::WouldBlock => app_text(
            "The library is busy. Try again after the session ends.",
            "运行库正被使用。请在会话结束后重试。",
        ),
        _ => app_text(
            "Could not change the library. Check the drive, folder and permissions.",
            "未能更改运行库，请检查磁盘、目录和访问权限。",
        ),
    }
}

fn app_requirements(x64: bool, x86: bool) -> &'static str {
    if x86 && !x64 {
        return app_text(
            "Choose a standalone Windows x86 (32-bit) .exe, not an installer. DX11 long sessions only.",
            "请选择独立运行的 Windows x86（32 位）.exe，不要选择安装程序。仅支持 DX11 长会话。",
        );
    }
    if x86 {
        return app_text(
            "Choose a standalone Windows x64 or x86 .exe, not an installer. The next step shows modes for that architecture.",
            "请选择独立运行的 Windows x64 或 x86 .exe，不要选择安装程序。下一步仅显示对应架构的模式。",
        );
    }
    app_text(
        "Choose a standalone Windows x64 .exe, not an installer. Next, choose a mode and optionally add data or arguments.",
        "请选择独立运行的 Windows x64 .exe，不要选择安装程序。下一步选择运行模式，可按需添加数据和参数。",
    )
}

const X86_API: &str = "x86 · DX11";

fn app_api(mode: machines::LocalMode) -> &'static str {
    if mode.x86 {
        X86_API
    } else if mode.dx12 {
        "DX12"
    } else {
        "DX11"
    }
}

fn x86_limits() -> &'static str {
    app_text(
        "x86: DX11 only. Add data files only, no DLLs. Up to 512 MiB including the EXE.",
        "x86：仅限 DX11。只可添加数据文件，不可添加 DLL。含 EXE 共限 512 MiB。",
    )
}

fn session_note(preview: bool, session: bool) -> &'static str {
    match (preview, session) {
        (false, true) => app_text(
            "Offline Linux session with audio and optional gamepad. Temporary by default.",
            "离线 Linux 长会话，支持音频和可选手柄。默认不保留更改。",
        ),
        (true, false) => app_text(
            "Silent preview in an offline Linux VM, up to 78 seconds. Changes are discarded on exit.",
            "离线 Linux 虚拟机静音预览，最长约 78 秒，退出不保存。",
        ),
        _ => app_text(
            "Offline Linux VM, not Windows. Temporary by default.\nPreview: silent, up to 78 s. Long session: audio output and optional gamepad.",
            "离线 Linux 虚拟机，非原生 Windows，默认不保留更改。\n短预览静音，最长约 78 秒。长会话支持音频和可选手柄。",
        ),
    }
}

fn app_mode_name(continuous: bool) -> &'static str {
    if continuous {
        app_text("Long session", "长会话")
    } else {
        app_text("Preview", "短预览")
    }
}

fn app_modes(installed: [machines::LocalModes; 2]) -> Vec<machines::LocalMode> {
    let mut modes = Vec::with_capacity(4);
    for (dx12, kits) in [false, true].into_iter().zip(installed) {
        for continuous in [false, true] {
            if kits.supports(continuous) {
                modes.push(machines::LocalMode {
                    x86: false,
                    dx12,
                    continuous,
                });
            }
        }
    }
    modes
}

// Architecture is mandatory. Only the graphics API is a user-selectable hint.
fn modes_for_exe(
    x64: &[machines::LocalMode],
    has_x86: bool,
    imports: ImportHints,
) -> Result<&[machines::LocalMode], &'static str> {
    if imports.x86 {
        if !has_x86 {
            return Err(machines::LOCAL_APP_X86_UNAVAILABLE);
        }
        return Ok(&[machines::LocalMode::X86]);
    }
    if x64.is_empty() {
        return Err(app_text(
            "This EXE needs an x64 runtime. Choose a library with x64 support.",
            "此 EXE 需要 x64 运行包。请选择支持 x64 的运行库。",
        ));
    }
    Ok(x64)
}

// An explicit import is a hint, never a compatibility check or an API fallback.
fn app_mode_hint(
    graphics: Graphics,
    modes: &[machines::LocalMode],
) -> (Option<usize>, &'static str) {
    let selected = modes.iter().position(|m| {
        matches!(
            (graphics, m.dx12),
            (Graphics::Dx11, false) | (Graphics::Dx12, true)
        )
    });
    let hint = match graphics {
        Graphics::Dx12 | Graphics::Both if modes.first().is_some_and(|m| m.x86) => app_text(
            "DX12 import detected. Choose DX11 only if the x86 app can run without DX12.",
            "检测到 DX12 导入。仅当此 x86 应用无需 DX12 也可运行时，才选择 DX11。",
        ),
        Graphics::Both => app_text(
            "The EXE imports both DX11 and DX12. Choose a mode.",
            "EXE 同时导入 DX11 和 DX12，请手动选择模式。",
        ),
        Graphics::Unknown => app_text(
            "Could not determine the graphics API from this EXE. Choose a mode.",
            "无法从此 EXE 判断图形接口，请手动选择模式。",
        ),
        Graphics::Dx11 if selected.is_none() => app_text(
            "The EXE imports DX11, but no DX11 runtime is available. Choose manually or cancel.",
            "EXE 导入了 DX11，但没有可用的 DX11 运行包。请手动选择或取消。",
        ),
        Graphics::Dx12 if selected.is_none() => app_text(
            "The EXE imports DX12, but no DX12 runtime is available. Choose manually or cancel.",
            "EXE 导入了 DX12，但没有可用的 DX12 运行包。请手动选择或取消。",
        ),
        Graphics::Dx11 => app_text(
            "DX11 import detected. Compatibility not verified.",
            "检测到 DX11 导入，未验证兼容性。",
        ),
        Graphics::Dx12 => app_text(
            "DX12 import detected. Compatibility not verified.",
            "检测到 DX12 导入，未验证兼容性。",
        ),
    };
    (selected, hint)
}

fn app_import_note<'a>(
    imports: ImportHints,
    assets: impl Iterator<Item = &'a Path>,
    dx12_opaque_root: bool,
) -> String {
    if imports.x86 {
        return format!("\n{}", x86_limits());
    }
    let mut note = String::new();
    if imports.dcomp {
        note.push_str(if dx12_opaque_root {
            app_text(
                "\ndcomp.dll import: if needed, choose DX12 long session (one opaque root window only).",
                "\n导入了 dcomp.dll。如需使用，请选 DX12 长会话（仅单个不透明根窗口）。",
            )
        } else {
            app_text(
                "\ndcomp.dll import: no installed DX12 session supports DirectComposition.",
                "\n导入了 dcomp.dll。当前没有支持 DirectComposition 的 DX12 长会话。",
            )
        });
    }
    // Match only the frozen, EXE-relative selection. The packer checks the DLL pins.
    let (mut sdl2, mut sdl3) = (imports.sdl2, imports.sdl3);
    for path in assets {
        if !sdl2 && !sdl3 {
            break;
        }
        sdl2 &= !path.as_os_str().eq_ignore_ascii_case("SDL2.dll");
        sdl3 &= !path.as_os_str().eq_ignore_ascii_case("SDL3.dll");
    }
    let missing = match (sdl2, sdl3) {
        (true, true) => "SDL2.dll 2.32.10 + SDL3.dll 3.4.22",
        (true, false) => "SDL2.dll 2.32.10",
        (false, true) => "SDL3.dll 3.4.22",
        (false, false) => return note,
    };
    note.push_str(app_text(
        "\nSDL not selected. If needed, use Add Data… for official x64 ",
        "\nSDL 未选。如需使用，请用“添加数据…”选择同目录的官方 x64 版：",
    ));
    note.push_str(missing);
    note
}

fn app_mode_items(
    modes: &[machines::LocalMode],
    manual: bool,
    slots: [bool; 3],
) -> Vec<(Option<machines::LocalMode>, String, bool)> {
    let mut items = Vec::with_capacity(2 * modes.len() + 1);
    if manual {
        items.push((
            None,
            app_text("Choose a mode…", "选择运行模式…").to_owned(),
            false,
        ));
    }
    for &mode in modes {
        let api = app_api(mode);
        items.push((
            Some(mode),
            format!("{api} · {}", app_mode_name(mode.continuous)),
            false,
        ));
    }
    // Keep detected and remembered indices on the original, temporary choices.
    for &mode in modes {
        if mode.supports_saves(slots) {
            let label = app_text("Long session with local saves", "长会话 · 本地存档");
            items.push((Some(mode), format!("{} · {label}", app_api(mode)), true));
        }
    }
    items
}

fn machine_error(error: &str) -> std::borrow::Cow<'_, str> {
    use crate::game_session::local_app::{
        SAVES_EMPTY, SAVES_FAILED, SAVES_UNAVAILABLE, SAVES_UNREADABLE,
    };
    if crate::i18n::current_language() == Language::SimplifiedChinese {
        match error {
            SAVES_UNAVAILABLE => return "当前运行库不支持本地存档。请更换运行库或选择普通长会话。".into(),
            SAVES_UNREADABLE => return "无法读取存档，请检查运行库中的 Local Saves 及备份，或选择普通长会话。".into(),
            SAVES_FAILED => return "存档导出失败，原存档已保留。请检查运行库中的 Local Saves。".into(),
            SAVES_EMPTY => return "未找到受支持的存档文件，已有存档未更改。".into(),
            machines::LOCAL_APP_SELECTION => return "请选择本地 x64 或 x86 .exe 和普通数据文件。不能使用链接，选择后请勿更改文件。".into(),
            machines::LOCAL_APP_DATA => return "请选择 .exe 所在目录内的数据文件或非空子目录，最多 2,047 个不同文件。名称仅限 ASCII，不能包含链接、程序或替换用运行库。".into(),
            machines::LOCAL_APP_SIZE => return "总计最多 8 GiB。除最大的 64 个数据文件外，其余文件连同 EXE 和 SDL 不得超过 512 MiB。".into(),
            machines::LOCAL_APP_ARGS => return "参数最多 64 行，仅限可打印的 ASCII 字符，不留空行。每行最多 512 个字符，含分隔符总计不超过 8192。".into(),
            machines::LOCAL_APP_GODOT_DX12 => return "请选择 x64 DX12 模式并移除冲突的图形参数，或选用不指定驱动的资源包选项。".into(),
            machines::LOCAL_APP_PACK => return "请选择单个 Godot 资源包，或手动填写 --main-pack，不要同时使用。".into(),
            machines::LOCAL_APP_UNAVAILABLE => return "所选 DirectX 运行环境已不可用，请刷新虚拟机页面。".into(),
            machines::LOCAL_APP_X86_UNAVAILABLE => return "没有可用的 x86 DX11 长会话运行包。请选择支持 x86 的运行库。".into(),
            machines::LOCAL_APP_X86_DATA => return "x86 仅可添加普通数据文件，不可添加 DLL。含 EXE 共限 512 MiB。".into(),
            machines::LOCAL_APP_BAD_PE => return "请选择独立运行的 Windows x64 或 x86 EXE。此入口不支持 ARM64 应用。".into(),
            machines::LOCAL_APP_START => return "无法启动应用。请检查 .exe 和数据文件（数据路径仅限 ASCII，不支持替换运行库）。".into(),
            machines::LOCAL_APP_FAILED => return "应用已结束，未能验证运行结果。".into(),
            machines::LOCAL_APP_STOP_FAILED => return "无法请求停止。请重试或关闭应用窗口。".into(),
            machines::HEAVEN_SELECTION => return "请选择 Windows 原版 Heaven 4.0 Basic 安装目录（含 bin 和 data），不支持链接，选择后请勿改动。".into(),
            machines::HEAVEN_START => return "无法启动 Heaven 4.0。请检查原版 Basic 安装目录和对应的 WoW64 运行包。".into(),
            machines::HEAVEN_MISMATCH => return "安装文件与 Heaven 4.0 Basic 不匹配。请选择未修改的 Windows 原版 Basic 目录。".into(),
            _ => {}
        }
    }
    tr(error)
}

#[derive(Default)]
struct AppDataPick {
    files: Vec<PathBuf>,
    folders: Vec<PathBuf>,
}

fn app_data_message(issue: machines::AppDataIssue, x86: bool) -> String {
    use crate::game_session::windows_payload::assets::Issue;
    use machines::AppDataIssue::*;

    let hint = match &issue {
        Outside => app_text(
            "Choose files beside the EXE or inside its subfolders, not the EXE folder itself.",
            "请选择 EXE 同目录下的文件或子目录，不要选整个 EXE 所在目录。",
        ),
        Data(Issue::Empty) => app_text(
            "An empty folder was selected. Choose a folder with visible data files.",
            "所选目录中没有可见数据文件。请选择含数据的子目录。",
        ),
        Data(Issue::Limit) => app_text(
            "Too many entries. Choose smaller subfolders or individual files (2,047 files total).",
            "目录项过多。请改选更小的子目录或单个文件，数据文件总数最多 2,047 个。",
        ),
        Data(Issue::Name(_)) => app_text(
            "Unsupported name or path. Choose data with short, Windows-safe ASCII names.",
            "名称或路径不受支持。请选择路径较短、名称只用 ASCII 字符且符合 Windows 命名规则的文件。",
        ),
        Data(Issue::Blocked(_)) => app_text(
            "Unsupported item. Select regular data files without links, executable files or runtime overrides.",
            "包含不支持的项目。请单独选择普通数据文件，不要选择链接、可执行文件或替换用运行库。",
        ),
        Data(Issue::Conflict) => app_text(
            "Conflicting or excessive paths. Avoid overlapping selections and names differing only by case.",
            "路径冲突或过多。请勿重复选择文件和包含它的目录，也请检查仅大小写不同的名称。",
        ),
        Data(Issue::Access) => app_text(
            "Cannot check the selection. Choose readable local files and folders without links.",
            "无法检查所选内容。请选择可读的本地文件和目录，不要选择链接。",
        ),
        Selection | Data(Issue::Changed) => app_text(
            "Files changed during review. Wait for updates to finish, clear any previous selection and try again.",
            "所选内容已变化。请等文件更新结束，清除之前的选择后重试。",
        ),
        Total | Scratch if x86 => x86_limits(),
        Total => app_text(
            "Over 8 GiB including the EXE. Select fewer data files.",
            "含 EXE 的总量超过 8 GiB。请减少所选数据文件。",
        ),
        Scratch => app_text(
            "Too much small-file data. Excluding the 64 largest data files, the EXE, SDL and remaining files must fit in 512 MiB.",
            "其余文件过大。除最大的 64 个数据文件外，EXE、SDL 和其余文件合计不得超过 512 MiB。",
        ),
    };
    let mut message = format!("{} {hint}", app_text("Nothing added.", "本批未添加。"));
    if let Data(Issue::Name(label) | Issue::Blocked(label)) = issue {
        message.push_str(&format!("\n\n\"{label}\""));
    }
    message
}

fn pick_app_data(
    app: &machines::SelectedApp,
    x86: bool,
    mtm: MainThreadMarker,
) -> Result<AppDataPick, machines::AppDataIssue> {
    use crate::game_session::windows_payload::assets::Issue;
    use machines::AppDataIssue::{Data, Outside};
    let root = app
        .exe()
        .parent()
        .and_then(Path::to_str)
        .ok_or(Data(Issue::Access))?;
    let notice = if x86 {
        app_text(
            "Choose data files or subfolders next to the EXE (all visible files). Up to 2,047 files, 512 MiB including the EXE. No DLLs.",
            "选择 EXE 目录内的数据文件或子目录（包含各层可见文件），最多 2,047 个，含应用共限 512 MiB。不可添加 DLL。",
        )
    } else {
        app_text(
            "Choose data files or subfolders next to the EXE (all visible files). Up to 2,047 files, 8 GiB total. Only official x64 SDL2.dll (2.32.10) or SDL3.dll (3.4.22) may be added separately.",
            "选择 EXE 目录内的数据文件或子目录（包含各层可见文件），最多 2,047 个，含应用共 8 GiB。仅可另选同目录的官方 x64 版 SDL2.dll（2.32.10）或 SDL3.dll（3.4.22）。",
        )
    };
    unsafe {
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(true);
        panel.setCanCreateDirectories(false);
        panel.setAllowsMultipleSelection(true);
        panel.setResolvesAliases(false);
        let _: () = msg_send![&*panel, setCanDownloadUbiquitousContents: false];
        let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(root), true);
        let _: () = msg_send![&*panel, setDirectoryURL: &*url];
        let _: () = msg_send![&*panel, setMessage: &*NSString::from_str(notice)];
        let _: () = msg_send![&*panel, setPrompt: &*NSString::from_str(app_text("Add", "添加"))];
        if panel.runModal() != NSModalResponseOK {
            return Ok(AppDataPick::default());
        }
        let urls: Retained<NSArray<NSURL>> = msg_send_id![&*panel, URLs];
        let count: usize = msg_send![&*urls, count];
        if count > machines::LOCAL_APP_MAX_DATA.saturating_sub(app.assets().len()) {
            return Err(Data(Issue::Limit));
        }
        let mut pick = AppDataPick::default();
        for i in 0..count {
            let url: Retained<NSURL> = msg_send_id![&*urls, objectAtIndex: i];
            if !url.isFileURL() {
                return Err(Outside);
            }
            let path = PathBuf::from(url.path().ok_or(Outside)?.to_string());
            // Only an explicitly selected directory URL may trigger enumeration.
            let directory: bool = msg_send![&*url, hasDirectoryPath];
            if directory {
                pick.folders.push(path);
            } else {
                pick.files.push(path);
            }
        }
        Ok(pick)
    }
}

fn check_app_data(
    app: &machines::SelectedApp,
    pick: AppDataPick,
    mtm: MainThreadMarker,
) -> Result<Option<machines::SelectedApp>, machines::AppDataIssue> {
    use crate::game_session::windows_payload::assets::Issue;
    use crate::lifecycle_producers::GLOBAL;
    use machines::AppDataIssue::Data;
    use objc2_app_kit::NSApplication;
    use objc2_foundation::NSTimer;

    // NSRunLoop bindings are feature-disabled. Use AppKit's actual modal mode.
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {
        static NSModalPanelRunLoopMode: &'static NSString;
    }
    let run_loop = AnyClass::get("NSRunLoop").ok_or(Data(Issue::Access))?;
    let Some(producer) = GLOBAL.begin() else {
        return Ok(None);
    };
    let mut candidate = app.clone();
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = cancel.clone();
    let (send, receive) = std::sync::mpsc::channel();
    let worker = std::thread::Builder::new()
        .name("cw-app-data".into())
        .spawn(move || {
            let _producer = producer;
            let checked = candidate.review_assets_while(pick.files, pick.folders, || {
                !stop.load(Ordering::Acquire) && !GLOBAL.closing()
            });
            let _ = send.send(checked.map(|()| candidate));
        })
        .map_err(|_| Data(Issue::Access))?;

    // Keep AppKit processing events. Never wait on the worker or close a nested
    // modal (e.g. a quit confirmation). Only this dialog can take its result.
    let reply = unsafe {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(app_text(
            "Checking data files…",
            "正在检查数据文件…",
        )));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Cancel")));
        let window: *mut AnyObject = msg_send![&*alert, window];
        let application = NSApplication::sharedApplication(mtm);
        let tick = block2::RcBlock::new(move |_: *mut AnyObject| {
            if worker.is_finished() || GLOBAL.closing() {
                let modal: *mut AnyObject = msg_send![&*application, modalWindow];
                if !modal.is_null() && modal == window {
                    let _: () = msg_send![&*application, stopModalWithCode: NSModalResponseOK];
                }
            }
        });
        let timer: Retained<NSTimer> = msg_send_id![NSTimer::class(),
            timerWithTimeInterval: 0.05_f64 repeats: true block: &*tick];
        let current: Retained<AnyObject> = msg_send_id![run_loop, currentRunLoop];
        let _: () = msg_send![&*current, addTimer: &*timer forMode: NSModalPanelRunLoopMode];
        let reply = alert.runModal();
        timer.invalidate();
        reply
    };
    cancel.store(true, Ordering::Release);
    if reply == NSModalResponseOK && !GLOBAL.closing() {
        return receive
            .try_recv()
            .map_err(|_| Data(Issue::Access))?
            .map(Some);
    }
    Ok(None)
}

fn app_text_box(
    parent: &NSView,
    frame: NSRect,
    value: &str,
    editable: bool,
    mtm: MainThreadMarker,
) -> Retained<NSTextView> {
    unsafe {
        let scroll = NSScrollView::initWithFrame(mtm.alloc::<NSScrollView>(), frame);
        scroll.setHasVerticalScroller(true);
        scroll.setHasHorizontalScroller(false);
        scroll.setAutohidesScrollers(true);
        let size = scroll.contentSize();
        let text: Retained<NSTextView> = msg_send_id![mtm.alloc::<NSTextView>(),
            initWithFrame: rect(0., 0., size.width, size.height)];
        text.setRichText(false);
        text.setEditable(editable);
        text.setSelectable(true);
        text.setFont(Some(&label_font(TextStyle::Mono)));
        text.setHorizontallyResizable(false);
        text.setVerticallyResizable(true);
        text.setAutoresizingMask(NSAutoresizingMaskOptions::NSViewWidthSizable);
        text.setMaxSize(NSSize {
            width: f64::MAX,
            height: f64::MAX,
        });
        if !editable {
            // Lay out the visible part of the frozen list, not a view per file.
            let layout: *mut AnyObject = msg_send![&*text, layoutManager];
            if !layout.is_null() {
                let _: () = msg_send![layout, setAllowsNonContiguousLayout: true];
            }
            let container: *mut AnyObject = msg_send![&*text, textContainer];
            if !container.is_null() {
                let _: () = msg_send![container, setWidthTracksTextView: true];
                let _: () = msg_send![container, setContainerSize: NSSize {
                    width: size.width, height: f64::MAX
                }];
            }
        }
        // Preserve pasted quotes, dashes and whitespace as argument bytes.
        let _: () = msg_send![&*text, setAutomaticQuoteSubstitutionEnabled: false];
        let _: () = msg_send![&*text, setAutomaticDashSubstitutionEnabled: false];
        let _: () = msg_send![&*text, setAutomaticTextReplacementEnabled: false];
        let _: () = msg_send![&*text, setAutomaticSpellingCorrectionEnabled: false];
        let _: () = msg_send![&*text, setSmartInsertDeleteEnabled: false];
        text.setString(&NSString::from_str(value));
        scroll.setDocumentView(Some(&text));
        parent.addSubview(&scroll);
        text
    }
}

fn confirm_local_app(
    app: &mut machines::SelectedApp,
    previous: Option<machines::LocalMode>,
    imports: ImportHints,
    modes: &[machines::LocalMode],
    dx12_opaque_root: bool,
    save_slots: [bool; 3],
    available: impl Fn() -> bool,
    mtm: MainThreadMarker,
) -> Option<(machines::LocalMode, bool)> {
    let (detected, hint) = app_mode_hint(imports.graphics, modes);
    let preferred = match previous {
        Some(mode) => modes.iter().position(|m| *m == mode),
        None => detected,
    };
    let limits = session_note(
        modes.iter().any(|m| !m.continuous),
        modes.iter().any(|m| m.continuous),
    );
    let intro = format!("{:?}\n{hint}", app.exe().file_name()?);
    let items = app_mode_items(modes, preferred.is_none(), save_slots);
    let labels: Vec<_> = items.iter().map(|(_, text, _)| text.as_str()).collect();
    let save_note = if items.iter().any(|item| item.2) {
        app_text(
            "\nLocal saves: restore supported files and keep them in this library on clean exit (up to 8 MiB).",
            "\n选择本地存档时，从当前运行库恢复支持的文件，在正常退出后保存（最多 8 MiB）。",
        )
    } else {
        ""
    };
    let mut selected = preferred.unwrap_or(0);
    let mut needs_mode = false;
    let (mut args, mut selected_pack) = app.review_arguments();
    let mut keep = previous.is_some();
    use machines::GodotArgs;
    // One prior frozen list, local to this approval. Never rescan on undo.
    let mut undo = None;
    while available() {
        let note = app_import_note(
            imports,
            app.assets().map(PathBuf::as_path),
            dx12_opaque_root,
        );
        let gap = if note.is_empty() { "\n\n" } else { "\n" };
        let details = format!("{intro}{note}{gap}{limits}{save_note}");
        let count = app.assets().len();
        let list_height = if count > 4 { 120. } else { 62. };
        let fields = if count == 0 { 86. } else { 118. + list_height };
        let pack = app.godot_pack(&args).filter(|_| !imports.x86);
        let controls_y = if pack.is_some() { 60. } else { 26. };
        let view = unsafe {
            NSView::initWithFrame(mtm.alloc(), rect(0., 0., 440., controls_y + fields + 40.))
        };
        let remember = unsafe {
            let title = app_text(
                "Keep files, mode and arguments in memory until quit",
                "退出前记住所选文件、模式和参数（仅内存）",
            );
            let check = NSButton::checkboxWithTitle_target_action(
                &NSString::from_str(title),
                None,
                None,
                mtm,
            );
            check.setState(if keep { 1 } else { 0 });
            check.setFrame(rect(0., 0., 440., 22.));
            view.addSubview(&check);
            check
        };
        let pack_picker = pack.map(|name| {
            let mut choices = vec![GodotArgs::Manual, GodotArgs::Pack];
            let short = if name.chars().count() > 20 {
                format!("{}…", name.chars().take(18).collect::<String>())
            } else {
                name.to_string()
            };
            let plain = format!(
                "{} · {short}",
                app_text("Use Godot pack", "使用 Godot 资源包")
            );
            let driver = format!("{plain} + DX12");
            let mut labels = vec![
                app_text("Godot · Keep my arguments only", "Godot · 仅使用手填参数"),
                &plain,
            ];
            if modes.iter().any(|m| m.dx12 && !m.x86) && app.godot_dx12_available(&args) {
                choices.push(GodotArgs::PackDx12);
                labels.push(&driver);
            }
            let initial = selected_pack
                .as_ref()
                .filter(|(n, _)| n == name)
                .and_then(|(_, choice)| choices.iter().position(|v| v == choice))
                .unwrap_or(0);
            let popup = add_popup(&view, rect(0., 26., 440., 30.), &labels, initial, mtm);
            let hint = if choices.len() == 3 {
                "\n+ DX12: --rendering-driver d3d12"
            } else {
                ""
            };
            unsafe {
                popup.setToolTip(Some(&NSString::from_str(&format!(
                    "--main-pack\n{name}{hint}"
                ))))
            };
            (name, popup, choices)
        });
        let fields = fields + controls_y;
        let picker = add_popup(
            &view,
            rect(0., fields + 8., 440., 30.),
            &labels,
            selected,
            mtm,
        );
        if count != 0 {
            let label = app_text("Data files", "数据文件");
            let total = app_text("total", "合计");
            let mib = app.total_bytes() as f64 / 1048576.;
            let heading = if app.total_bytes() > crate::game_session::windows_payload::MAX_BYTES {
                let mode = app_text("Read-only assets", "只读资源");
                format!(
                    "{label} ({count}/{})  ·  {total} {:.2} GiB  ·  {mode}",
                    machines::LOCAL_APP_MAX_DATA,
                    mib / 1024.
                )
            } else {
                format!(
                    "{label} ({count}/{})  ·  {total} {mib:.1} MiB",
                    machines::LOCAL_APP_MAX_DATA
                )
            };
            add_label(
                &view,
                &heading,
                rect(0., fields - 20., 440., 20.),
                mtm,
                TextStyle::Caption,
            );
            let files = app
                .assets()
                .map(|p| p.to_string_lossy())
                .collect::<Vec<_>>()
                .join("\n");
            app_text_box(
                &view,
                rect(0., controls_y + 94., 440., list_height),
                &files,
                false,
                mtm,
            );
        }
        let label = app_text(
            "Optional arguments · one ASCII value per line, no shell",
            "可选参数 · 每行一个 ASCII 参数，原样传入，不经 shell 解析",
        );
        add_label(
            &view,
            label,
            rect(0., controls_y + 66., 440., 20.),
            mtm,
            TextStyle::Caption,
        );
        let editor = app_text_box(&view, rect(0., controls_y, 440., 62.), &args, true, mtm);
        let question = if needs_mode {
            app_text("Choose a mode before running", "请先选择运行模式")
        } else {
            app_text(
                "Trust this selection and run once?",
                "信任所选内容并运行一次？",
            )
        };
        let reply = unsafe {
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&NSString::from_str(question));
            alert.setInformativeText(&NSString::from_str(&details));
            alert.setAccessoryView(Some(&view));
            alert.addButtonWithTitle(&NSString::from_str(&tr("Cancel")));
            alert.addButtonWithTitle(&NSString::from_str(app_text(
                "Trust and Run Once",
                "信任并运行一次",
            )));
            let add =
                alert.addButtonWithTitle(&NSString::from_str(app_text("Add Data…", "添加数据…")));
            add.setEnabled(count < machines::LOCAL_APP_MAX_DATA);
            if count != 0 {
                alert.addButtonWithTitle(&NSString::from_str(app_text("Clear List", "清空列表")));
                if undo.is_some() {
                    alert.addButtonWithTitle(&NSString::from_str(app_text(
                        "Undo Last Add",
                        "撤销上次添加",
                    )));
                }
            }
            alert.runModal()
        };
        if !available() || !matches!(reply, 1001..=1004) {
            return None;
        }
        // Keep the mode and arguments across edits and validation retries.
        selected = usize::try_from(popup_index(&picker)).ok()?;
        let mode = items.get(selected)?.0;
        let input = unsafe { editor.string() };
        let length: usize = unsafe { msg_send![&*input, length] };
        if length > 8192 + 64 {
            show_error_alert(&machine_error(machines::LOCAL_APP_ARGS));
            return None;
        }
        args = input.to_string();
        keep = unsafe { remember.state() } == 1;
        let choice = if let Some((name, popup, choices)) = pack_picker {
            let choice = *choices.get(usize::try_from(popup_index(&popup)).ok()?)?;
            selected_pack = Some((name.to_string(), choice));
            choice
        } else {
            selected_pack = None;
            GodotArgs::Manual
        };
        needs_mode = reply == 1001 && mode.is_none();
        if needs_mode {
            continue;
        }
        match reply {
            1001 => match app.approve_arguments(&args, choice, mode?) {
                Ok(()) => {
                    app.local_saves = items.get(selected)?.2;
                    return mode.filter(|_| available()).map(|m| (m, keep));
                }
                Err(error) => show_error_alert(&machine_error(error)),
            },
            1002 => {
                let result = pick_app_data(app, imports.x86, mtm).and_then(|pick| {
                    if !available() || (pick.files.is_empty() && pick.folders.is_empty()) {
                        return Ok(None);
                    }
                    check_app_data(app, pick, mtm)
                });
                if !available() {
                    return None;
                }
                match result {
                    Ok(Some(candidate))
                        if imports.x86
                            && !x86_data_allowed(
                                candidate.total_bytes(),
                                candidate.assets().map(PathBuf::as_path),
                            ) =>
                    {
                        show_error_alert(&machine_error(machines::LOCAL_APP_X86_DATA))
                    }
                    Ok(Some(candidate)) => {
                        let previous = std::mem::replace(app, candidate);
                        undo = (count != 0).then_some(previous);
                    }
                    Ok(None) => {}
                    Err(issue) => show_error_alert(&app_data_message(issue, imports.x86)),
                }
            }
            1003 => {
                app.clear_assets();
                selected_pack = None;
                undo = None;
            }
            1004 => *app = undo.take()?,
            _ => return None,
        }
    }
    None
}

fn change_app_library(action: Action) {
    let available = || {
        !crate::lifecycle_producers::GLOBAL.closing()
            && panel_is_visible()
            && *SELECTED_NAV.lock().unwrap() == NAV_WINDOWS_APPS
            && machines::snapshot().can_change_app_library()
    };
    if !available() {
        return;
    }
    let command = match action {
        Action::ChooseAppLibrary => {
            let title = app_text("Choose Windows App Library", "选择 Windows 应用运行库");
            use crate::game_preview::AppRoute;
            let note = app_library_layout(
                AppRoute::Session.portable()
                    || AppRoute::Wow64.portable()
                    || AppRoute::X86.portable(),
            );
            let prompt = app_text("Use Library", "使用运行库");
            let Some(path) = choose_panel(title, None, None, Some((note, prompt))) else {
                return;
            };
            if !available() {
                return;
            }
            machines::AppLibrary::Choose(path)
        }
        Action::RestoreAppLibrary => machines::AppLibrary::RestoreDefault,
        Action::ReloadAppLibrary => machines::AppLibrary::Reload,
        _ => return,
    };
    if let Err(error) = machines::app_library(command) {
        show_error_alert(&machine_error(&error));
    }
}

fn choose_heaven() {
    let available = || {
        !crate::lifecycle_producers::GLOBAL.closing()
            && panel_is_visible()
            && *SELECTED_NAV.lock().unwrap() == NAV_WINDOWS_APPS
            && machines::snapshot().can_pick_heaven()
    };
    if !available() {
        return;
    }
    let title = app_text(
        "Choose the Heaven 4.0 Basic installation",
        "选择 Heaven 4.0 Basic 安装目录",
    );
    let note = app_text(
        "Choose the original Windows Basic folder containing bin and data. The listed files must match the built-in catalog exactly.",
        "请选择包含 bin 和 data 的 Windows 原版 Basic 安装目录。所需文件必须与内置清单完全匹配。",
    );
    let Some(path) = choose_panel(title, None, None, Some((note, "Continue"))) else {
        return;
    };
    if !available() {
        return;
    }
    let result = machines::choose_heaven(path, |root| {
        let Some(name) = root.file_name() else {
            return false;
        };
        available()
            && confirm(
                app_text(
                    "Trust this installation and run Heaven 4.0 Basic once?",
                    "信任此安装目录并运行一次 Heaven 4.0 Basic？",
                ),
                &format!("{name:?}\n\n{}", heaven_limits()),
                app_text("Trust and Run Once", "信任并运行一次"),
            )
            && available()
    });
    if let Err(error) = result
        && !crate::lifecycle_producers::GLOBAL.closing()
    {
        show_error_alert(&machine_error(&error));
    }
}

fn choose_local_app(reuse: bool) {
    // Every modal loop can deliver shutdown, navigation and worker events.
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let view = machines::snapshot();
    let (installed, has_x86, save_slots) =
        (view.local_modes, view.x86.is_some(), view.local_save_slots);
    let library_id = view.app_library_id;
    let dx12_opaque_root = view.local_modes[1].session && view.dx12_opaque_root;
    let x64 = app_modes(installed);
    if x64.is_empty() && !has_x86 {
        return;
    }
    let available = || {
        let current = machines::snapshot();
        !crate::lifecycle_producers::GLOBAL.closing()
            && panel_is_visible()
            && *SELECTED_NAV.lock().unwrap() == NAV_WINDOWS_APPS
            && current.local_modes == installed
            && current.app_library_id == library_id
            && current.local_save_slots == save_slots
            && current.x86.is_some() == has_x86
            && (!has_x86 || current.can_pick_app(machines::LocalMode::X86))
            && x64.iter().all(|&mode| current.can_pick_app(mode))
    };
    if !available() {
        return;
    }
    let title = app_text("Choose Windows .exe…", "选择 Windows .exe…");
    let previous = if reuse {
        let Some(review) = LAST_APP.with(|last| last.borrow().clone()) else {
            return;
        };
        Some(review)
    } else {
        None
    };
    let previous_mode = previous.as_ref().map(|last| last.mode);
    let result = machines::choose_local_app(
        previous,
        || {
            let path = choose_panel(
                title,
                Some(&["exe"]),
                None,
                Some((app_requirements(!x64.is_empty(), has_x86), "Continue")),
            )?;
            available().then_some(path)
        },
        |app, imports| {
            if !available() {
                return None;
            }
            let modes = match modes_for_exe(&x64, has_x86, imports) {
                Ok(modes) => modes,
                Err(error) => {
                    show_error_alert(&machine_error(error));
                    return None;
                }
            };
            if imports.x86
                && !x86_data_allowed(app.total_bytes(), app.assets().map(PathBuf::as_path))
            {
                show_error_alert(&machine_error(machines::LOCAL_APP_X86_DATA));
                return None;
            }
            let (mode, keep) = confirm_local_app(
                app,
                previous_mode,
                imports,
                modes,
                dx12_opaque_root,
                save_slots,
                available,
                mtm,
            )?;
            LAST_APP.with(|last| last.replace(keep.then(|| app.review(mode))));
            Some(mode)
        },
    );
    if let Err(error) = result
        && !crate::lifecycle_producers::GLOBAL.closing()
    {
        show_error_alert(&machine_error(&error));
    }
}

pub(super) fn refresh() {
    send(Request::Refresh);
}
pub(super) fn reload_apps() {
    change_app_library(Action::ReloadAppLibrary);
}

pub(super) fn inspect_page(nav: usize) {
    match nav {
        NAV_MACHINES => send(Request::Inspect),
        NAV_WINDOWS_APPS => {
            // A Proton library is independent of any registered VM or helper.
            // Opening this page never opens a picker or starts a guest.
            let _ = machines::app_library(machines::AppLibrary::Reload);
        }
        _ => {}
    }
}

pub(super) fn dispatch(tag: usize) {
    let Some(action) = PAGE.with(|p| p.borrow().as_ref()?.actions.get(&tag).cloned()) else {
        return;
    };
    // Never hold a page borrow across a modal AppKit event loop.
    match action {
        Action::Create => create(),
        Action::PreviewGuide => {
            if let Some(mtm) = MainThreadMarker::new() {
                crate::menu_bar::show_preview_guide(mtm);
            }
        }
        Action::ChooseAppLibrary | Action::RestoreAppLibrary | Action::ReloadAppLibrary => {
            change_app_library(action)
        }
        Action::ChooseLocalApp => choose_local_app(false),
        Action::ReviewLocalApp => choose_local_app(true),
        Action::ForgetLocalApp => {
            LAST_APP.with(|last| last.take());
            super::machines_changed();
        }
        Action::ChooseHeaven => choose_heaven(),
        Action::ViewerOptions(entry) => start_viewer_options(entry),
        Action::ViewerGuide {
            media,
            clipboard,
            playback,
        } => show_viewer_guide(media, clipboard, playback),
        Action::StopLocal(token) => {
            if confirm(
                app_text("Stop this app?", "停止此应用？"),
                app_text(
                    "All changes in this session will be discarded.",
                    "本次会话中的所有更改都将丢弃。",
                ),
                app_text("Stop app", "停止应用"),
            ) && !crate::lifecycle_producers::GLOBAL.closing()
            {
                match machines::stop_local(token.clone()) {
                    Err(error) => show_error_alert(&machine_error(&error)),
                    Ok(()) if token.cancelled() => super::machines_changed(),
                    Ok(()) => {}
                }
            }
        }
        Action::WindowsDiagnosticsIso(entry) => choose_windows_diagnostics_iso(entry),
        Action::DataIso(entry) => {
            let title = tr_format(
                "Start {name} with a data ISO",
                &[("name", &entry.spec.name)],
            );
            let notice = tr(
                "Choose a local, non-bootable ISO 9660 image (up to 8 GiB). The guest can read all its files for this session only.",
            );
            if let Some(path) = choose_panel(&title, Some(&["iso"]), None, Some((&notice, "Start")))
                && let Err(err) = machines::start_with_data_iso(entry, &path)
            {
                show_error_alert(&tr(&err));
            }
        }
        Action::InstallerOnce(entry) => {
            let notice = tr(
                "Choose a matching bootable installer for this session only. The saved installer will not change.",
            );
            let Some(path) = choose_panel(
                &installer_title(entry.spec.provider, &entry.spec.arch),
                Some(entry.spec.provider.media()),
                None,
                Some((&notice, "Continue")),
            ) else {
                return;
            };
            let warning = installer_warning(&entry, &path, "One-time installer:");
            if let Err(err) = machines::start_with_installer_once(entry, &path, || {
                confirm(
                    "Boot once from this installer?",
                    &warning,
                    "Boot Installer Once",
                )
            }) {
                show_error_alert(&tr(&err));
            }
        }
        Action::EditSetup => {
            if let Some(draft) = recoverable_setup(&machines::snapshot()) {
                edit_setup(draft);
            }
        }
        Action::EditResources(entry) => edit_resources(entry),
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
    choose_panel(title, media, initial, None)
}

fn choose_panel(
    title: &str,
    media: Option<&[&str]>,
    initial: Option<&Path>,
    notice: Option<(&str, &str)>,
) -> Option<PathBuf> {
    let mtm = MainThreadMarker::new()?;
    let directory = media.is_none();
    unsafe {
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setCanChooseFiles(!directory);
        panel.setCanChooseDirectories(directory);
        panel.setAllowsMultipleSelection(false);
        panel.setCanCreateDirectories(directory && notice.is_none());
        let _: () = msg_send![&*panel,setTitle:&*NSString::from_str(&tr(title))];
        if let Some((notice, prompt)) = notice {
            panel.setResolvesAliases(false);
            if directory {
                let _: () = msg_send![&*panel, setCanDownloadUbiquitousContents: false];
            }
            let _: () = msg_send![&*panel, setMessage:&*NSString::from_str(notice)];
            let _: () = msg_send![&*panel, setPrompt:&*NSString::from_str(&tr(prompt))];
        }
        if let Some(path) = initial.and_then(Path::to_str) {
            let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(path), true);
            let _: () = msg_send![&*panel,setDirectoryURL:&*url];
        }
        if let Some(media) = media {
            if media == ["exe"] {
                let _: () = msg_send![&*panel, setCanDownloadUbiquitousContents: false];
            }
            let list = NSArray::from_vec(media.iter().map(|ext| NSString::from_str(ext)).collect());
            let _: () = msg_send![&*panel,setAllowedFileTypes:&*list];
        }
        if panel.runModal() != NSModalResponseOK {
            return None;
        }
        let url = panel.URL()?;
        if !url.isFileURL() {
            return None;
        }
        Some(PathBuf::from(url.path()?.to_string()))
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
    let options = machines::Limits::GUESTS;
    let selected = host.first_supported()?;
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
        selected,
        mtm,
    );
    let mut notice = tr("Linux: ISO. Windows: ISO or a bootable FAT32 setup disk (.raw). macOS: IPSW. No automatic downloads.").into_owned();
    if host.vz.as_ref().is_some_and(|vz| !vz.available) {
        notice.push_str("\n\n");
        notice.push_str(&unavailable(host, Provider::Linux, Translation::Native));
        unsafe {
            let _: () = msg_send![&*popup, setAutoenablesItems: false];
            for (index, (provider, _)) in options.iter().enumerate() {
                if !provider.windows() {
                    let item: *mut AnyObject = msg_send![&*popup, itemAtIndex: index as isize];
                    let _: () = msg_send![item, setEnabled: false];
                }
            }
        }
    }
    let alert = unsafe { NSAlert::new(mtm) };
    unsafe {
        alert.setMessageText(&NSString::from_str(&tr("Choose a guest system")));
        alert.setInformativeText(&NSString::from_str(&notice));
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

fn registered_names(view: &machines::View) -> impl Iterator<Item = &str> {
    view.rows.iter().map(|row| row.entry.spec.name.as_str())
}

fn check_name<'a>(
    name: &str,
    mut names: impl Iterator<Item = &'a str>,
) -> Result<(), &'static str> {
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
        return Err("Choose a name with 1 to 60 characters.");
    }
    // Library::insert compares Unicode lowercase, not just ASCII.
    let key = name.to_lowercase();
    if names.any(|other| other.to_lowercase() == key) {
        return Err("A machine with this name is already registered.");
    }
    Ok(())
}

fn recoverable_setup(view: &machines::View) -> Option<Draft> {
    LAST_SETUP.with_borrow_mut(|last| {
        let draft = last.as_ref()?;
        // Create registers the bundle before boot. A boot error must not
        // suggest creating another machine in place of the registered one.
        if check_name(&draft.name, registered_names(view)).is_err() {
            *last = None;
            return None;
        }
        let host = view.limits.as_ref()?;
        (!view.working && view.error.is_some() && host.supports(draft.provider, draft.translation))
            .then(|| draft.clone())
    })
}

fn installer_title(provider: Provider, arch: &str) -> String {
    match provider {
        Provider::MacOS => tr("Choose a macOS restore image (.ipsw)").into_owned(),
        Provider::Linux => tr_format("Choose a Linux installer ISO for {arch}", &[("arch", arch)]),
        _ => tr_format(
            "Choose a Windows installer for {arch} (.iso or .raw)",
            &[("arch", arch)],
        ),
    }
}

fn choose_installer(provider: Provider, arch: &str, initial: Option<&Path>) -> Option<PathBuf> {
    choose(
        &installer_title(provider, arch),
        Some(provider.media()),
        initial,
    )
}

fn choose_library(initial: Option<&Path>) -> Option<PathBuf> {
    choose("Choose where to store the virtual machine", None, initial)
}

pub(super) fn create() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let view = machines::snapshot();
    if view.working {
        show_error_alert(&tr("Checking virtual machines..."));
        return;
    }
    let Some(host) = view.limits else {
        show_error_alert(&tr(view
            .error
            .as_deref()
            .unwrap_or("Checking virtual machines...")));
        refresh();
        return;
    };
    let Some((provider, translation)) = select_guest(&host, mtm) else {
        return;
    };
    let arch = provider.guest_arch(&host.arch);
    let Some(installer) = choose_installer(provider, arch, None) else {
        return;
    };
    let Some(library) = choose_library(view.folder.as_deref()) else {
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
    edit_setup(Draft {
        provider,
        translation,
        offline: false,
        name: default_name,
        cpus: 2u32.clamp(host.min_cpus, host.max_cpus),
        memory_mib: 4096u64.clamp(host.min_memory_mib, host.max_memory_mib),
        disk_gib: if provider == Provider::Linux { 32 } else { 64 },
        installer,
        library,
    });
}

fn space_caption(disk: &str) -> String {
    let Some(gib) = disk
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|g| (1..=16_384).contains(g))
    else {
        return tr("Disk capacity: 1 to 16,384 GiB.").into_owned();
    };
    let required = (gib + machines::CREATION_MARGIN_GIB).to_string();
    tr_format(
        "Free space needed: {size} GiB (disk + 1 GiB).",
        &[("size", &required)],
    )
}

declare_class!(
    struct SpaceCaption;

    unsafe impl ClassType for SpaceCaption {
        type Super = NSObject;
        type Mutability = MainThreadOnly;
        const NAME: &'static str = "CocoaWayVMSpaceCaption";
    }

    impl DeclaredClass for SpaceCaption {
        type Ivars = Retained<NSTextField>;
    }

    unsafe impl SpaceCaption {
        #[method(controlTextDidChange:)]
        fn disk_changed(&self, notification: &AnyObject) {
            // Only the disk field has this delegate. Never stat a volume on the UI thread.
            let field: Retained<NSTextField> = unsafe { msg_send_id![notification, object] };
            let text = NSString::from_str(&space_caption(&field_string(&field)));
            unsafe { let _: () = msg_send![&**self.ivars(), setStringValue: &*text]; }
        }
    }
);

fn checked_resources(host: &machines::Limits, cpu: &str, ram: &str) -> Option<machines::Resources> {
    let cpus = cpu.parse::<u32>().ok()?;
    let memory_mib = ram.parse::<u64>().ok()?;
    ((host.min_cpus..=host.max_cpus).contains(&cpus)
        && (host.min_memory_mib.max(512)..=host.max_memory_mib).contains(&memory_mib))
    .then_some(machines::Resources { cpus, memory_mib })
}

fn edit_resources(entry: Entry) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let current = || {
        if crate::lifecycle_producers::GLOBAL.closing()
            || !panel_is_visible()
            || *SELECTED_NAV.lock().unwrap() != NAV_MACHINES
        {
            return None;
        }
        let view = machines::snapshot();
        if !view.working
            && view.supports(&entry)
            && view
                .rows
                .iter()
                .any(|row| row.entry == entry && row.can_edit_resources())
        {
            return view.limits;
        }
        show_error_alert(&tr("The machine state changed. Reload and try again."));
        None
    };
    let Some(host) = current() else { return };
    let view = unsafe { NSView::initWithFrame(mtm.alloc(), rect(0., 0., 320., 54.)) };
    let field = |x: f64, caption: &str, value: &str| {
        add_label(
            &view,
            caption,
            rect(x, 32., 150., 18.),
            mtm,
            TextStyle::Caption,
        );
        add_text_field(&view, rect(x, 2., 150., 25.), "", value, mtm)
    };
    let cpu = field(0., "vCPU", &entry.spec.cpus.to_string());
    let ram = field(170., "RAM (MiB)", &entry.spec.memory_mib.to_string());
    let ranges = |limits: &machines::Limits| {
        format!(
            "vCPU: {}–{}   RAM: {}–{} MiB",
            limits.min_cpus,
            limits.max_cpus,
            limits.min_memory_mib.max(512),
            limits.max_memory_mib,
        )
    };
    let title = format!(
        "{} · {}",
        entry.spec.name,
        app_text("CPU & Memory", "CPU 和内存")
    );
    let info = format!(
        "{}\n{}",
        app_text(
            "Applies at next start. Disk size stays unchanged.",
            "下次启动时生效，磁盘大小不变。",
        ),
        ranges(&host)
    );
    let alert = unsafe { NSAlert::new(mtm) };
    unsafe {
        alert.setMessageText(&NSString::from_str(&title));
        alert.setInformativeText(&NSString::from_str(&info));
        alert.setAccessoryView(Some(&view));
        alert.addButtonWithTitle(&NSString::from_str(app_text("Save", "保存")));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Cancel")));
    }
    while unsafe { alert.runModal() } == 1000 {
        let Some(host) = current() else { return };
        if let Some(values) = checked_resources(&host, &field_string(&cpu), &field_string(&ram)) {
            if (values.cpus, values.memory_mib) != (entry.spec.cpus, entry.spec.memory_mib) {
                send(Request::SetResources(entry, values));
            }
            return;
        }
        let error = format!(
            "{}\n{}",
            app_text(
                "Enter whole numbers within these limits:",
                "请输入以下范围内的整数：",
            ),
            ranges(&host)
        );
        unsafe { alert.setInformativeText(&NSString::from_str(&error)) };
    }
}

fn edit_setup(mut draft: Draft) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let provider = draft.provider;
    let translation = draft.translation;
    let label = provider.label(translation);
    let arch = provider.guest_arch(machines::architecture());
    let can_choose = offline_available(provider, machines::snapshot().limits.as_ref());
    // A retry can outlive the helper that originally offered offline mode.
    if draft.offline && !can_choose {
        let warning = format!("{}\n\n{}", tr(OFFLINE_UNAVAILABLE), tr(RESTORE_NAT_NOTICE));
        if !confirm(RESTORE_NAT_TITLE, &warning, RESTORE_NAT) {
            return;
        }
        draft.offline = false;
    }
    let height = if can_choose { 228. } else { 192. };
    let view = unsafe { NSView::initWithFrame(mtm.alloc(), rect(0., 0., 448., height)) };
    let network = can_choose.then(|| {
        add_popup(
            &view,
            rect(0., 194., 448., 30.),
            &[
                &tr(network_label(provider, false)),
                &tr(network_label(provider, true)),
            ],
            usize::from(draft.offline),
            mtm,
        )
    });
    let image = add_label(&view, "", rect(0., 170., 448., 18.), mtm, TextStyle::Body);
    let location = add_label(&view, "", rect(0., 148., 448., 18.), mtm, TextStyle::Body);
    add_label(
        &view,
        &tr("Name"),
        rect(0., 122., 448., 18.),
        mtm,
        TextStyle::Caption,
    );
    let name = add_text_field(&view, rect(0., 92., 448., 25.), label, &draft.name, mtm);
    let field = |column: f64, caption: &str, value: &str| {
        let x = column * 154.;
        add_label(
            &view,
            caption,
            rect(x, 60., 140., 18.),
            mtm,
            TextStyle::Caption,
        );
        add_text_field(&view, rect(x, 30., 140., 25.), "", value, mtm)
    };
    let cpu = field(0., "vCPU", &draft.cpus.to_string());
    let ram = field(1., "RAM (MiB)", &draft.memory_mib.to_string());
    let disk = field(
        2.,
        &format!("{} (GiB)", tr("Disk")),
        &draft.disk_gib.to_string(),
    );
    let hint = add_label(
        &view,
        &space_caption(&draft.disk_gib.to_string()),
        rect(0., 5., 448., 19.),
        mtm,
        TextStyle::Caption,
    );
    // AppKit keeps a weak delegate, so retain it for the whole modal session.
    let caption: Retained<SpaceCaption> = unsafe {
        let this = mtm.alloc::<SpaceCaption>().set_ivars(hint);
        msg_send_id![super(this), init]
    };
    unsafe {
        let _: () = msg_send![&*disk, setDelegate: &*caption];
    }
    let alert = unsafe { NSAlert::new(mtm) };
    let mut info = format!("{label}   ·   {arch}");
    if network.is_none() {
        info.push_str(&format!(
            "   ·   {}",
            tr(network_label(provider, draft.offline))
        ));
    }
    info.push_str(&format!(
        "\n{}",
        tr("The disk grows as needed. No host folders are shared.")
    ));
    if network.is_some() {
        info.push_str(&format!("\n{}", tr(OFFLINE_SCOPE)));
    }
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
        alert.addButtonWithTitle(&NSString::from_str(&tr("Change Installer...")));
        alert.addButtonWithTitle(&NSString::from_str(&tr("Change Location...")));
        let _: () = msg_send![&*alert, layout];
    }
    loop {
        for (field, caption, path) in [
            (&image, "Image", &draft.installer),
            (&location, "Storage", &draft.library),
        ] {
            let text = NSString::from_str(&format!("{}: {}", tr(caption), path.display()));
            unsafe {
                let _: () = msg_send![&**field, setStringValue: &*text];
                let _: () = msg_send![&**field, setLineBreakMode: 5isize]; // Truncate the middle.
                let _: () = msg_send![&**field, setToolTip: &*text];
            }
        }
        match unsafe { alert.runModal() } {
            1000 => {}
            1002 => {
                if let Some(path) = choose_installer(provider, arch, draft.installer.parent()) {
                    draft.installer = path;
                }
                continue;
            }
            1003 => {
                if let Some(path) = choose_library(Some(&draft.library)) {
                    draft.library = path;
                }
                continue;
            }
            _ => return,
        }
        if let Some(popup) = &network {
            let offline = match popup_index(popup) {
                0 => false,
                1 => true,
                _ => return,
            };
            if draft.offline
                && !offline
                && !confirm(RESTORE_NAT_TITLE, &tr(RESTORE_NAT_NOTICE), RESTORE_NAT)
            {
                unsafe {
                    let _: () = msg_send![&**popup, selectItemAtIndex: 1isize];
                }
                continue;
            }
            draft.offline = offline;
        }
        // A modal loop can outlive the page and the host capabilities it showed.
        let result = checked_setup(
            &machines::snapshot(),
            &draft,
            &field_string(&name),
            [
                &field_string(&cpu),
                &field_string(&ram),
                &field_string(&disk),
            ],
        );
        match result.and_then(|setup| {
            machines::request(Request::Create(setup.clone()))?;
            Ok(setup)
        }) {
            Ok(setup) => {
                LAST_SETUP.set(Some(setup));
                HAD_ERROR.set(false);
                return;
            }
            Err(error) => unsafe {
                let message = format!("{}\n\n{info}", tr(&error));
                alert.setInformativeText(&NSString::from_str(&message));
                let _: () = msg_send![&*alert, layout];
            },
        }
    }
}

fn checked_setup(
    view: &machines::View,
    draft: &Draft,
    name: &str,
    [cpu, ram, disk]: [&str; 3],
) -> Result<Draft, String> {
    if view.working {
        return Err("Virtual machine manager is busy. Try again.".into());
    }
    let host = view.limits.as_ref().ok_or_else(|| {
        view.error
            .clone()
            .unwrap_or_else(|| "Checking virtual machines...".into())
    })?;
    if !host.supports(draft.provider, draft.translation) {
        return Err(unavailable(host, draft.provider, draft.translation));
    }
    if draft.offline && !offline_available(draft.provider, Some(host)) {
        return Err(OFFLINE_UNAVAILABLE.into());
    }
    let name = name.trim();
    check_name(name, registered_names(view))?;
    if let (Some(resources), Ok(disk_gib)) =
        (checked_resources(host, cpu, ram), disk.parse::<u64>())
        && (1..=16_384).contains(&disk_gib)
    {
        Ok(Draft {
            name: name.to_owned(),
            cpus: resources.cpus,
            memory_mib: resources.memory_mib,
            disk_gib,
            ..draft.clone()
        })
    } else {
        Err(format!(
            "{}\nvCPU: {}–{}   RAM: {}–{} MiB   {}: 1–16384 GiB",
            tr("Check the name and resource limits."),
            host.min_cpus,
            host.max_cpus,
            host.min_memory_mib.max(512),
            host.max_memory_mib,
            tr("Disk")
        ))
    }
}

#[cfg(test)]
mod setup_tests {
    use super::*;

    #[test]
    fn session_pacing_keeps_load_gaps_and_fractional_lows_visible() {
        let rate = crate::game_session::cadence::Rate {
            frames: 380,
            span_ns: 82_537_238_166,
            average_millifps: 4592,
            low_1pct_millifps: Some(56),
            low_01pct_millifps: None,
            gap_p50_ns: 26_676_666,
            gap_p95_ns: 40_015_083,
            gap_p99_ns: 66_691_625,
            longest_gap_ns: 61_849_576_625,
            longest_gap_endpoints: None,
        };
        let line = session_cadence(rate);
        for value in ["4.6 FPS", "0.056 FPS", "82.54 s", "61.85 s"] {
            assert!(line.contains(value), "{line}");
        }
        let short = session_cadence(crate::game_session::cadence::Rate {
            low_1pct_millifps: None,
            longest_gap_ns: 18_200_000,
            ..rate
        });
        assert!(!short.contains("1% low"));
        assert!(short.contains("18.2 ms"));
    }

    #[test]
    fn app_import_note_tracks_only_selected_sdl_and_available_composition() {
        let hints = ImportHints {
            x86: false,
            graphics: Graphics::Dx12,
            sdl2: true,
            sdl3: true,
            dcomp: true,
        };
        let note = |files: &[&str], supported| {
            app_import_note(hints, files.iter().map(|s| Path::new(*s)), supported)
        };
        let all = note(&[], true);
        assert!(all.contains("SDL2.dll") && all.contains("SDL3.dll") && all.contains("dcomp.dll"));
        let one = note(&["sdl2.DLL", "data/SDL3.dll"], true);
        assert!(!one.contains("SDL2.dll") && one.contains("SDL3.dll"));
        let both = note(&["sdl2.DLL", "SDL3.dll"], true);
        assert!(!both.contains("SDL") && both.contains("DX12"));
        assert_ne!(both, note(&["SDL2.dll", "SDL3.dll"], false));
        assert_eq!(note(&[], true), all);
        assert!(app_import_note(ImportHints::default(), std::iter::empty(), true).is_empty());
    }

    #[test]
    fn app_picker_keeps_x86_separate_from_x64_modes_and_hints() {
        use machines::{LocalMode, LocalModes};
        let x64 = app_modes(
            [LocalModes {
                preview: true,
                session: true,
            }; 2],
        );
        let imports = ImportHints {
            x86: true,
            graphics: Graphics::Dx11,
            sdl2: true,
            sdl3: true,
            dcomp: true,
        };
        for installed in [&[][..], x64.as_slice()] {
            let modes = modes_for_exe(installed, true, imports).unwrap();
            assert_eq!(modes, &[LocalMode::X86]);
            assert_eq!(app_mode_hint(imports.graphics, modes).0, Some(0));
            assert_eq!(app_mode_hint(Graphics::Dx12, modes).0, None);
            let items = app_mode_items(modes, false, [true, true, false]);
            assert_eq!(items.len(), 1);
            let opt_in = app_mode_items(modes, false, [false, false, true]);
            assert!(!opt_in[0].2 && opt_in[1].2);
            assert!(items[0].1.contains(X86_API));
        }
        assert_eq!(
            modes_for_exe(&x64, false, imports),
            Err(machines::LOCAL_APP_X86_UNAVAILABLE)
        );
        assert!(modes_for_exe(&[], true, ImportHints::default()).is_err());
        assert_eq!(
            modes_for_exe(&x64, true, ImportHints::default()).unwrap(),
            x64.as_slice()
        );
        let note = app_import_note(imports, std::iter::empty(), true);
        assert!(note.contains("512 MiB") && !note.contains("SDL") && !note.contains("dcomp.dll"));
    }

    #[test]
    fn x86_data_is_limited_to_small_packages_without_dlls() {
        use crate::game_session::windows_payload::MAX_BYTES;
        assert!(x86_data_allowed(
            MAX_BYTES,
            [Path::new("textures/a.bin")].into_iter()
        ));
        assert!(!x86_data_allowed(MAX_BYTES + 1, std::iter::empty()));
        assert!(!x86_data_allowed(1, [Path::new("SDL2.DlL")].into_iter()));
    }

    #[test]
    fn app_mode_picker_prefers_only_a_matching_import_and_installed_preview() {
        use machines::{LocalMode, LocalModes};
        let both = LocalModes {
            preview: true,
            session: true,
        };
        let session = LocalModes {
            preview: false,
            session: true,
        };
        let modes = app_modes([session, both]);
        assert_eq!(
            modes,
            [
                LocalMode {
                    x86: false,
                    dx12: false,
                    continuous: true
                },
                LocalMode {
                    x86: false,
                    dx12: true,
                    continuous: false
                },
                LocalMode {
                    x86: false,
                    dx12: true,
                    continuous: true
                },
            ]
        );
        assert_eq!(app_mode_hint(Graphics::Dx11, &modes).0, Some(0));
        assert_eq!(app_mode_hint(Graphics::Dx12, &modes).0, Some(1));
        let choices = app_mode_items(&modes, false, [true; 3]);
        assert_eq!(choices[1].0, Some(modes[1]));
        assert!(choices[..modes.len()].iter().all(|item| !item.2));
        assert_eq!(choices.len(), modes.len() + 2);
        assert!(
            choices[modes.len()..]
                .iter()
                .all(|item| item.0.unwrap().continuous && item.2)
        );

        let only = app_modes([LocalModes::default(), session]);
        for hint in [Graphics::Both, Graphics::Unknown, Graphics::Dx11] {
            assert!(app_mode_hint(hint, &only).0.is_none());
        }
        let manual = app_mode_items(&only, true, [false; 3]);
        assert_eq!(manual[0].0, None);
        assert_eq!(manual[1].0, Some(only[0]));
        assert!(app_modes([LocalModes::default(); 2]).is_empty());
    }

    #[test]
    fn app_library_distinguishes_default_missing_external_offline_and_matching() {
        let mut view = machines::View::default();
        let missing = app_library_notice(&view, "arm64");
        assert!(missing.contains("APFS") && missing.contains("Proton"));
        assert!(app_library_notice(&view, "x86_64").contains("ARM64"));
        view.working = true;
        assert_ne!(app_library_notice(&view, "arm64"), missing);
        view.working = false;
        view.app_library_selected = true;
        let offline = app_library_notice(&view, "arm64");
        assert_ne!(offline, missing);
        view.heaven = Some(machines::Preview::Ready);
        let external = app_library_notice(&view, "arm64");
        assert_ne!(external, offline);
        view.app_storage_error = Some(std::io::ErrorKind::StorageFull);
        assert_ne!(app_library_notice(&view, "arm64"), external);
        view.app_storage_error = None;
        view.heaven = None;
        view.x86 = Some(machines::Preview::Ready);
        assert_eq!(app_library_notice(&view, "arm64"), external);
        view.x86 = None;
        view.local_apps[1] = Some(machines::Preview::Ready);
        assert_eq!(app_library_notice(&view, "arm64"), external);
        view.app_library_selected = false;
        assert_ne!(app_library_notice(&view, "arm64"), external);
        assert_ne!(
            app_library_error(std::io::ErrorKind::InvalidData),
            app_library_error(std::io::ErrorKind::NotFound)
        );
    }

    #[test]
    fn app_library_layout_matches_the_supported_kits() {
        assert!(app_library_layout(true).contains("assets/runtime"));
        assert!(app_library_layout(true).contains("LocalX86-*"));
        assert!(app_library_layout(false).contains("FTEPayload3"));
        assert!(!app_library_layout(false).contains("assets/runtime"));
        assert!(heaven_limits().contains("Basic"));
    }

    fn linux_setup() -> (machines::View, Draft) {
        let limits = machines::Limits {
            arch: "arm64".into(),
            min_cpus: 1,
            max_cpus: 4,
            min_memory_mib: 256,
            max_memory_mib: 8192,
            ..Default::default()
        };
        let draft = Draft {
            provider: Provider::Linux,
            translation: Translation::Native,
            offline: false,
            name: "Linux".into(),
            cpus: 2,
            memory_mib: 4096,
            disk_gib: 32,
            installer: "/media/linux.iso".into(),
            library: "/machines".into(),
        };
        (
            machines::View {
                limits: Some(limits),
                ..Default::default()
            },
            draft,
        )
    }

    #[test]
    fn setup_names_match_library_rules() {
        assert_eq!(
            check_name("开发É", ["other", "开发é"].into_iter()),
            Err("A machine with this name is already registered.")
        );
        assert!(check_name("a\nb", std::iter::empty()).is_err());
        assert!(check_name(&"机".repeat(60), std::iter::empty()).is_ok());
        assert!(check_name(&"机".repeat(61), std::iter::empty()).is_err());
    }

    #[test]
    fn linux_offline_setup_rechecks_helper_without_downgrading_retry() {
        let (mut view, mut draft) = linux_setup();
        let fields = ["2", "4096", "32"];
        assert!(
            !checked_setup(&view, &draft, "Linux", fields)
                .unwrap()
                .offline
        );
        view.limits.as_mut().unwrap().linux_offline = true;
        draft.offline = true;
        let submitted = checked_setup(&view, &draft, "Linux", fields).unwrap();
        LAST_SETUP.set(Some(submitted));
        view.error = Some("retry".into());
        view.limits.as_mut().unwrap().linux_offline = false;
        let retry = recoverable_setup(&view).unwrap();
        LAST_SETUP.set(None);
        assert!(retry.offline);
        assert_eq!(
            checked_setup(&view, &retry, "Linux", fields).unwrap_err(),
            OFFLINE_UNAVAILABLE
        );
    }

    #[test]
    fn viewer_guide_matches_the_tools_disk_and_requested_devices() {
        for (media, clipboard, playback) in [
            (false, false, false),
            (true, false, true),
            (true, true, false),
            (true, true, true),
        ] {
            let text = viewer_guide_rows(media, clipboard, playback)
                .into_iter()
                .map(|(line, _)| line)
                .collect::<Vec<_>>()
                .join("\n");
            assert_eq!(text.contains("COCOA_WAY"), media);
            assert_eq!(text.contains("sh ./install.sh"), media);
            assert_eq!(text.contains("sh ./install.sh --menu"), media);
            assert_eq!(text.contains("sh ./install.sh --menu foot"), media);
            assert_eq!(text.contains("/usr/bin/foot"), media);
            assert_eq!(text.contains("cd \"$HOME/.local/bin\""), media);
            assert!(text.contains("chmod u+x ./cocoa-way-bridge"));
            assert!(text.contains("./cocoa-way-bridge check /absolute/program"));
            assert_eq!(text.contains("panel_clipboard_check"), clipboard);
            assert_eq!(
                text.contains("check --clipboard /absolute/program"),
                clipboard
            );
            assert_eq!(
                text.matches("org.cocoaway.surface.").count(),
                if clipboard { 5 } else { 4 }
            );
            assert_eq!(text.contains("virtio_snd"), playback);
        }
    }

    #[test]
    fn viewer_options_are_independent_and_default_to_plain_windows() {
        assert_eq!(viewer_boot(false, false), Boot::Viewer);
        assert_eq!(viewer_boot(false, true), Boot::ViewerClipboard);
        for clipboard in [false, true] {
            assert_eq!(
                viewer_boot(true, clipboard),
                Boot::ViewerAudio { clipboard }
            );
        }
    }

    #[test]
    fn disk_caption_shows_the_required_total_for_the_current_size() {
        for (size, expected) in [(" 32", "33"), ("64", "65"), ("16384", "16385")] {
            assert!(space_caption(size).contains(expected));
        }
        for bad in ["", "0", "-1", "16385", "18446744073709551615"] {
            assert_eq!(space_caption(bad), space_caption(""));
        }
    }

    #[test]
    fn machine_actions_keep_routine_boot_and_recovery_accessible() {
        let entry = linux_entry();
        let start = |boot| Action::Send(Request::Start(entry.clone(), boot)).secondary();
        assert!(start(Boot::Disk).is_none());
        assert!(start(Boot::Viewer).is_none());
        assert!(matches!(
            Action::ViewerOptions(entry.clone()).secondary(),
            Some(Secondary::Boot)
        ));
        assert!(matches!(
            Action::Confirm(
                "",
                String::new(),
                "",
                Request::Start(entry.clone(), Boot::ViewerClipboard)
            )
            .secondary(),
            Some(Secondary::Boot),
        ));
        assert!(matches!(start(Boot::GuestTools), Some(Secondary::Boot)));
        assert!(matches!(
            start(Boot::WindowsDiagnostics),
            Some(Secondary::Boot)
        ));
        assert!(matches!(
            Action::DataIso(entry.clone()).secondary(),
            Some(Secondary::Boot)
        ));
        assert!(matches!(
            Action::WindowsDiagnosticsIso(entry.clone()).secondary(),
            Some(Secondary::Boot)
        ));
        assert!(matches!(
            Action::Send(Request::SetOffline(entry.clone(), true)).secondary(),
            Some(Secondary::Network)
        ));
        for req in [Request::Forget(entry.clone()), Request::Trash(entry)] {
            let action = Action::Confirm("", String::new(), "", req);
            assert!(matches!(action.secondary(), Some(Secondary::Maintenance)));
        }
    }

    fn linux_entry() -> Entry {
        serde_json::from_value(serde_json::json!({
            "spec": {"version":1, "id":"00112233445566778899aabbccddeeff", "name":"Linux",
                     "arch":"arm64", "cpus":2, "memory_mib":4096, "disk_gib":32},
            "bundle":"/machines/linux", "seal":"test"
        }))
        .unwrap()
    }

    #[test]
    fn machine_boot_never_replays_a_missing_installer() {
        let mut entry = linux_entry();
        for image in [None, Some(PathBuf::from("/media/missing.iso"))] {
            entry.spec.installer = image;
            let choices = boot_actions(&entry, false, false, true);
            assert!(matches!(choices.as_slice(), [
                ("Start from Disk", Action::Send(Request::Start(disk, Boot::Disk))),
                (_, Action::InstallerOnce(target)),
            ] if disk == &entry && target == &entry));
        }
        for provider in [Provider::Linux, Provider::MacOS] {
            entry.spec.provider = provider;
            let choices = boot_actions(&entry, false, true, false);
            assert!(matches!(
                choices.as_slice(),
                [
                    (_, Action::Send(Request::Start(_, Boot::Disk))),
                    (_, Action::Send(Request::Refresh)),
                ]
            ));
        }
    }

    #[test]
    fn machine_boot_confirms_saved_media_and_target_even_on_retry() {
        let mut entry = linux_entry();
        for (provider, image) in [
            (Provider::Linux, "/media/linux.iso"),
            (Provider::WindowsHvf, "/media/Windows Setup.raw"),
            (Provider::WindowsTcg, "/media/setup.iso"),
            (Provider::MacOS, "/media/restore.ipsw"),
        ] {
            entry.spec.provider = provider;
            entry.spec.installer = Some(image.into());
            for retry in [false, true] {
                let choices = boot_actions(&entry, true, retry, false);
                let (_, action) = &choices[usize::from(!retry)];
                let Action::Confirm(_, text, _, Request::Start(target, Boot::Installer)) = action
                else {
                    panic!("missing saved installer confirmation");
                };
                assert_eq!(target, &entry);
                assert!(text.contains(image) && text.contains("/machines/linux/Disk.raw"));
                assert_eq!(action.secondary().is_some(), provider == Provider::MacOS);
                assert!(matches!(
                    choices[usize::from(retry)].1,
                    Action::Send(Request::Start(_, Boot::Disk))
                ));
            }
        }
    }

    #[test]
    fn linux_network_requires_confirmation_to_restore_nat_even_on_old_helpers() {
        let (mut view, _) = linux_setup();
        let mut entry = linux_entry();
        assert!(network_action(&entry, &view).is_none());
        view.limits.as_mut().unwrap().linux_offline = true;
        assert!(matches!(network_action(&entry, &view),
            Some((_, Action::Send(Request::SetOffline(old, true)))) if old == entry));
        entry.offline = true;
        view.limits.as_mut().unwrap().linux_offline = false;
        assert!(!view.supports(&entry));
        assert!(matches!(network_action(&entry, &view),
            Some((_, Action::Confirm(_, _, _, Request::SetOffline(old, false)))) if old == entry));
        view.working = true;
        assert!(network_action(&entry, &view).is_none());
        view.working = false;
        view.limits.as_mut().unwrap().linux_offline = true;
        entry.offline = false;
        for provider in [Provider::MacOS, Provider::WindowsHvf, Provider::WindowsTcg] {
            entry.spec.provider = provider;
            assert!(!offline_available(provider, view.limits.as_ref()));
            assert!(network_action(&entry, &view).is_none());
            assert_eq!(
                network_label(provider, false) == "Network: Offline",
                provider.windows()
            );
        }
    }

    #[test]
    fn stopped_resources_menu_and_integer_limits() {
        let (view, _) = linux_setup();
        let host = view.limits.unwrap();
        assert!(matches!(
            Action::EditResources(linux_entry()).secondary(),
            Some(Secondary::Maintenance)
        ));
        assert_eq!(
            checked_resources(&host, "4", "512"),
            Some(machines::Resources {
                cpus: 4,
                memory_mib: 512
            })
        );
        for (cpu, ram) in [
            ("", "512"),
            ("2", "511"),
            ("5", "512"),
            ("1.5", "4096"),
            ("2", "8193"),
        ] {
            assert!(checked_resources(&host, cpu, ram).is_none());
        }
    }

    #[test]
    fn edit_rechecks_current_limits_and_preserves_paths() {
        let (mut view, draft) = linux_setup();
        let fields = ["4", "512", "16384"];
        let edited = checked_setup(&view, &draft, "  Linux 2  ", fields).unwrap();
        assert_eq!(edited.name, "Linux 2");
        assert_eq!(
            (edited.cpus, edited.memory_mib, edited.disk_gib),
            (4, 512, 16384)
        );
        assert_eq!(edited.installer, draft.installer);
        assert_eq!(edited.library, draft.library);
        assert!(checked_setup(&view, &draft, "  ", fields).is_err());
        for bad in [["2", "511", "1"], ["2", "512", "16385"], ["", "512", "1"]] {
            assert!(checked_setup(&view, &draft, "Linux", bad).is_err());
        }
        view.limits.as_mut().unwrap().max_cpus = 2;
        assert!(checked_setup(&view, &draft, "Linux", fields).is_err());
    }

    #[test]
    fn recovery_requires_an_error_and_an_available_idle_host() {
        let (mut view, draft) = linux_setup();
        LAST_SETUP.set(Some(draft.clone()));
        assert!(recoverable_setup(&view).is_none());
        view.error = Some("offline".into());
        view.working = true;
        assert!(recoverable_setup(&view).is_none());
        assert!(checked_setup(&view, &draft, "Linux", ["1", "512", "1"]).is_err());
        view.working = false;
        assert_eq!(recoverable_setup(&view).unwrap().installer, draft.installer);
        let mut unavailable = draft.clone();
        unavailable.translation = Translation::Rosetta;
        LAST_SETUP.set(Some(unavailable.clone()));
        assert!(recoverable_setup(&view).is_none());
        assert!(checked_setup(&view, &unavailable, "Linux", ["1", "512", "1"]).is_err());
        LAST_SETUP.set(Some(draft));
        view.limits = None;
        assert!(recoverable_setup(&view).is_none());
        LAST_SETUP.set(None);
    }
}

// FVPROV1 185181 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiMGIyOTY5MWJiMjJkOTY2YWE4YWI0NmQyOGQ5MDQxZmRmOWFkYmZkODQ4OThkMzRlZTA2NTBjY2MyMzhhNjEzZiIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2Uvc3JjL2NvbnRhaW5lcl9tb2RlL21hY2hpbmVfcGFnZS5ycyJ9LCJzaWduYXR1cmVzIjpbeyJrZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwicHVibGljX2tleV9oZXgiOiJhZGIzZTE3Y2QxMmY5NTZkMDA3MGUxNjYzZjUzMTUzN2ZjZWRmNzMwOGQwMTY1OGZlYTQ1NmZlZWE4ZjdmYmM1Iiwic2lnbmF0dXJlX2hleCI6IjhhZDE1NzdhOGExNzBkNWFiZTI3NzYyYTQ4NDhhM2UyNTZiNTQxMmEyOTcwM2FlYzllYjY0ZWEyOWJmNDkzZWU0ZTA4YTYwZDczOGU4MzIwYmJiZjM2YTUxOGJjNTQ0ZTgxM2EwMmQyMzg4Njg5NWYzYWNjMDFmYWQ5OTJlZTA0In1dfV0= FVPROV1-END
