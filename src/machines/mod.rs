//! Virtual machines are independent of Apple Container and Wayland.
//! AppKit only ever reads snapshots. One background owner serializes catalog
//! transactions, child lifecycle and replies; no disk or helper polling at idle.
mod app_stage;
mod guest_catalog;
mod library;
#[cfg(test)]
mod tests;
mod viewer;
mod worker;

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::config_file::invalid;
use crate::container_sessions::ProfileId;
use crate::event_loop_signal::Sender;
use crate::game_preview::{FteKit, ProtonKit};
use crate::game_session::windows_payload::PackProgress;
use crate::game_session::{Game, GameSession, GameStats, Played, libre::LibreStats};
use crate::messages::CompositorMessage;
pub(crate) use app_stage::AppStage;
pub(crate) use guest_catalog::GuestCatalog;
use library::Library;
pub(crate) use library::{CREATION_MARGIN_GIB, architecture};
pub(crate) use library::{Draft, Entry, Provider, Resources, Translation};
pub(crate) use viewer::{ViewerAction, ViewerPhase};
pub(crate) use worker::Limits;
use worker::{Helper, Process};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum State {
    Starting,
    Installing,
    Running,
    Pausing,
    Paused,
    Resuming,
    Stopping,
    Stopped,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Boot {
    Disk,
    Installer,
    InstallerOnce,
    DataIso,
    GuestTools,
    WindowsDiagnostics,
    WindowsDiagnosticsIso,
    Viewer,
    ViewerClipboard,
    ViewerAudio { clipboard: bool },
}

impl Boot {
    fn is_viewer(self) -> bool {
        matches!(
            self,
            Self::Viewer | Self::ViewerClipboard | Self::ViewerAudio { .. }
        )
    }

    fn clipboard(self) -> bool {
        matches!(
            self,
            Self::ViewerClipboard | Self::ViewerAudio { clipboard: true }
        )
    }

    fn playback(self) -> bool {
        matches!(self, Self::ViewerAudio { .. })
    }

    fn check_options(self, limits: Option<&Limits>) -> io::Result<()> {
        if self.playback() && !limits.is_some_and(Limits::supports_viewer_playback) {
            return Err(invalid(viewer::NO_PLAYBACK));
        }
        if self.clipboard() && !limits.is_some_and(Limits::supports_viewer_clipboard) {
            return Err(invalid(viewer::NO_CLIPBOARD));
        }
        Ok(())
    }

    fn check_provider(self, entry: &Entry) -> io::Result<()> {
        match self {
            Boot::InstallerOnce if entry.spec.provider == Provider::MacOS => Err(invalid(
                "One-time installers require a Linux or Windows virtual machine.",
            )),
            Boot::DataIso
                if !matches!(
                    entry.spec.provider,
                    Provider::Linux | Provider::WindowsHvf | Provider::WindowsTcg
                ) =>
            {
                Err(invalid(
                    "Data ISO attachment requires a Linux or Windows disk boot.",
                ))
            }
            Boot::GuestTools if entry.spec.provider != Provider::Linux => {
                Err(invalid("Guest Tools require a Linux disk boot."))
            }
            Boot::WindowsDiagnostics | Boot::WindowsDiagnosticsIso
                if entry.spec.provider != Provider::WindowsHvf
                    || entry.spec.arch != "arm64"
                    || entry.spec.translation != Translation::Native =>
            {
                Err(invalid("Windows diagnostics require an ARM64 disk boot."))
            }
            _ if self.is_viewer() => viewer::check_boot(entry),
            _ => Ok(()),
        }
    }
}

/// One opted-in session only. Never expose device paths or trust an agent
/// report as evidence of host acceleration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WindowsGraphics {
    Waiting,
    Unavailable,
    Unsupported,
    Untested,
    NoCandidate,
    Failed,
    #[serde(rename = "11_0")]
    Level110,
    #[serde(rename = "11_1")]
    Level111,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WindowsD3D12 {
    MissingRuntime,
    NoCandidate,
    Untested,
    Failed,
    Created,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WindowsReport {
    pub d3d11: WindowsGraphics,
    pub d3d12: Option<WindowsD3D12>,
}

impl WindowsReport {
    const WAITING: Self = Self {
        d3d11: WindowsGraphics::Waiting,
        d3d12: None,
    };

    fn summary(self) -> serde_json::Value {
        let mut result = serde_json::json!({"source": "guest", "d3d11": self.d3d11});
        if let Some(test) = self.d3d12 {
            result["d3d12"] = serde_json::json!(test);
        }
        result
    }

    fn update(current: &mut Option<Self>, state: State, next: Option<Self>) {
        if matches!(state, State::Stopped | State::Stopping | State::Failed) {
            *current = None;
        } else if *current == Some(Self::WAITING) && next.is_some() {
            *current = next;
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Row {
    pub entry: Entry,
    pub state: State,
    pub issue: Option<String>,
    pub busy: bool,
    pub owned: bool,
    pub allocated: Option<u64>,
    pub can_install: bool,
    pub saved_installer_failed: bool,
    pub installer: bool,
    pub data_iso_attached: bool,
    pub install_percent: Option<u8>,
    pub console: bool,
    pub shutdown_requested: bool,
    pub guest_catalog: Option<Arc<GuestCatalog>>,
    pub windows_graphics: Option<WindowsReport>,
    viewer: Option<Arc<viewer::Snapshot>>,
    viewer_counters: Option<viewer::Counters>,
    viewer_clipboard: bool,
    viewer_playback: bool,
    generation: Option<u64>,
}

impl Row {
    fn attention_required(&self) -> bool {
        self.issue.is_some() || self.shutdown_requested
    }

    pub fn active(&self) -> bool {
        self.generation.is_some()
    }
    pub fn can_edit_resources(&self) -> bool {
        // On a verified, idle Failed row the issue belongs to the last run.
        // An inspection failure never carries an allocation or ownership.
        !self.active()
            && !self.busy
            && !self.shutdown_requested
            && self.owned
            && self.allocated.is_some()
            && self.entry.editable_resources()
            && matches!(
                (self.state, &self.issue),
                (State::Stopped, None) | (State::Failed, Some(_))
            )
    }

    fn inspect_after_exit(&mut self) {
        // Never reuse the pre-boot inspection when the bundle disappeared or changed.
        let inspection = self.entry.inspect();
        let info = inspection.as_ref().ok();
        self.allocated = info.map(|i| i.allocated);
        self.owned = info.is_some_and(|i| i.owned);
        self.busy = info.is_some_and(|i| i.busy);
        self.can_install = info.is_some_and(|i| i.can_install);
        if let Err(error) = inspection {
            self.issue.get_or_insert_with(|| error.to_string());
        }
    }
    fn can_choose_boot(&self) -> bool {
        // Failed is an idle recovery state only after the child has been reaped.
        !self.active()
            && !self.busy
            && self.allocated.is_some()
            && matches!(self.state, State::Stopped | State::Failed)
            && self.entry.spec.provider != Provider::MacOS
    }
    pub fn catalog_source(&self) -> Option<(ProfileId, u64)> {
        self.guest_catalog.as_ref()?;
        Some((self.entry.spec.id, self.generation?))
    }
    pub fn command(&self, op: Op) -> Request {
        Request::Control(self.entry.spec.id, self.generation.unwrap_or(0), op)
    }
    pub fn shortcut(&self, supported: bool) -> Option<Request> {
        if self.active() {
            return (!self.entry.spec.provider.windows()
                && matches!(self.state, State::Running | State::Paused))
            .then(|| self.command(Op::Show));
        }
        (supported && !self.busy && self.allocated.is_some())
            .then(|| Request::Start(self.entry.clone(), Boot::Disk))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Preview<T = GameStats> {
    Ready,
    Active,
    Finished(T),
}

impl<T: serde::Serialize> Preview<T> {
    fn summary(&self) -> serde_json::Value {
        use serde_json::json;
        match self {
            Self::Ready => json!({"state":"ready"}),
            Self::Active => json!({"state":"active"}),
            Self::Finished(stats) => {
                let mut result = json!(stats);
                result["state"] = json!("finished");
                result
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LocalModes {
    pub preview: bool,
    pub session: bool,
}

impl LocalModes {
    pub fn supports(self, continuous: bool) -> bool {
        if continuous {
            self.session
        } else {
            self.preview
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LocalMode {
    pub dx12: bool,
    pub continuous: bool,
    pub x86: bool,
}

impl LocalMode {
    pub(crate) const X86: Self = Self {
        dx12: false,
        continuous: true,
        x86: true,
    };

    pub(crate) fn supports_saves(self, slots: [bool; 3]) -> bool {
        self.continuous
            && if self.x86 {
                !self.dx12 && slots[2]
            } else {
                slots[usize::from(self.dx12)]
            }
    }

    fn installed(self) -> bool {
        use crate::game_preview::{AppRoute, library};
        let route = if self == Self::X86 {
            AppRoute::X86
        } else if self.continuous {
            AppRoute::Session
        } else {
            AppRoute::Preview
        };
        library::selection()
            .root
            .is_some_and(|dir| route.runner(&dir, self.dx12).is_some())
    }
}

// An installation selected through its catalog never shares app results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LocalTarget {
    App(LocalMode),
    Heaven,
}

impl LocalTarget {
    fn mode(self) -> LocalMode {
        match self {
            Self::App(mode) => mode,
            Self::Heaven => LocalMode::X86,
        }
    }
}

// Arc identity is private to a single launch. Old buttons and reader messages
// retain their own allocation, even when the next launch has the same mode.
#[derive(Debug, Default)]
pub(crate) struct PreviewToken(AtomicU8);

impl PreviewToken {
    const COMMITTED: u8 = 0;
    const PREPARING: u8 = 1;
    const CANCELLED: u8 = 2;

    fn preparing() -> Arc<Self> {
        Arc::new(Self(AtomicU8::new(Self::PREPARING)))
    }

    pub(crate) fn cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire) == Self::CANCELLED
    }

    // The owner is busy packaging, so enqueuing Stop alone would be too
    // late. Once committed, only the owner can stop and reap the child.
    fn cancel_preparation(&self) -> bool {
        matches!(
            self.0.compare_exchange(
                Self::PREPARING,
                Self::CANCELLED,
                Ordering::AcqRel,
                Ordering::Acquire,
            ),
            Ok(_) | Err(Self::CANCELLED)
        )
    }

    fn commit(&self) -> bool {
        self.0
            .compare_exchange(
                Self::PREPARING,
                Self::COMMITTED,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }
}

fn take_finished<T>(
    slot: &mut Option<(Arc<PreviewToken>, T)>,
    token: &Arc<PreviewToken>,
) -> Option<T> {
    slot.take_if(|(current, _)| Arc::ptr_eq(current, token))
        .map(|(_, session)| session)
}

#[derive(Clone, Debug)]
pub(crate) enum LocalPhase {
    Preparing(Arc<PreviewToken>, Option<PackProgress>),
    Controller(Arc<PreviewToken>, Option<AppStage>),
    Stopping,
    Stopped,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct View {
    pub preview_kits: Vec<crate::game_preview::Kit>,
    pub preview: Option<Preview>,
    // Cached by the owner. Never put the library path or raw errors in a view.
    pub app_library_selected: bool,
    pub app_library_id: Option<(u64, u64)>,
    pub app_library_error: Option<io::ErrorKind>,
    pub app_storage_error: Option<io::ErrorKind>,
    // Local app failures must survive VM rescans, but never mask VM errors.
    pub local_app_error: Option<String>,
    // Each API has two independent kits and one last result, never the selection.
    pub local_apps: [Option<Preview<crate::game_session::local_app::Stats>>; 2],
    pub local_modes: [LocalModes; 2],
    pub local_save_slots: [bool; 3],
    pub dx12_opaque_root: bool,
    pub x86: Option<Preview<crate::game_session::local_app::Stats>>,
    pub heaven: Option<Preview<crate::game_session::local_app::Stats>>,
    pub local_run: Option<(LocalTarget, LocalPhase)>,
    pub libre: Option<Preview<LibreStats>>,
    pub fte: Option<(FteKit, Preview<LibreStats>)>,
    pub fte_sustain: Option<Preview<LibreStats>>,
    pub scene12: Option<Preview<LibreStats>>,
    pub windows_game: Option<Preview<crate::game_session::windows::WindowsStats>>,
    pub windows_ready: Option<Preview<crate::game_session::windows::WindowsStats>>,
    pub windows_direct: Option<Preview<crate::game_session::scanout::Stats>>,
    pub proton_qa: Option<(ProtonKit, Preview<crate::game_session::proton::Stats>)>,
    pub rows: Vec<Row>,
    pub folder: Option<PathBuf>,
    pub limits: Option<Limits>,
    pub error: Option<String>,
    pub working: bool,
}

impl View {
    pub(crate) fn needs_quit_confirmation(&self) -> bool {
        self.working || self.preview_busy() || self.rows.iter().any(Row::active)
    }

    pub(crate) fn preview_busy(&self) -> bool {
        matches!(self.local_run, Some((_, LocalPhase::Preparing(..))))
            || self.preview == Some(Preview::Active)
            || self.libre == Some(Preview::Active)
            || self.local_apps.contains(&Some(Preview::Active))
            || self.x86 == Some(Preview::Active)
            || self.heaven == Some(Preview::Active)
            || matches!(self.fte, Some((_, Preview::Active)))
            || self.fte_sustain == Some(Preview::Active)
            || self.scene12 == Some(Preview::Active)
            || self.windows_game == Some(Preview::Active)
            || self.windows_ready == Some(Preview::Active)
            || self.windows_direct == Some(Preview::Active)
            || matches!(self.proton_qa, Some((_, Preview::Active)))
    }

    pub(crate) fn can_pick_app(&self, mode: LocalMode) -> bool {
        let installed = if mode.x86 {
            mode == LocalMode::X86 && self.x86.is_some()
        } else {
            self.local_modes[usize::from(mode.dx12)].supports(mode.continuous)
        };
        installed && self.app_storage_error.is_none() && !self.working && !self.preview_busy()
    }

    pub(crate) fn can_pick_heaven(&self) -> bool {
        self.heaven.is_some()
            && self.app_storage_error.is_none()
            && !self.working
            && !self.preview_busy()
    }

    pub(crate) fn can_change_app_library(&self) -> bool {
        !self.working
            && !self.preview_busy()
            && matches!(self.local_run, None | Some((_, LocalPhase::Stopped)))
    }

    fn update_app_library(
        &mut self,
        selection: &crate::game_preview::library::Selection,
        replaced: bool,
    ) {
        use std::os::unix::fs::MetadataExt;
        let selected = selection.selected;
        // The CLI can switch libraries between reloads. Directory timestamps
        // change during play, so compare the directory itself, not its contents.
        let id = selection
            .root
            .as_deref()
            .and_then(|root| root.symlink_metadata().ok())
            .filter(|m| m.is_dir())
            .map(|m| (m.dev(), m.ino()));
        if replaced || selected != self.app_library_selected || id != self.app_library_id {
            self.local_apps = [None, None];
            self.local_modes = Default::default();
            self.local_save_slots = Default::default();
            self.dx12_opaque_root = false;
            self.local_app_error = None;
            self.x86 = None;
            self.heaven = None;
            self.local_run = None;
        }
        self.app_library_selected = selected;
        self.app_library_id = id;
        self.app_library_error = None;
        self.app_storage_error = None;
    }

    fn set_x86(&mut self, available: bool) {
        self.x86 = available.then(|| self.x86.unwrap_or(Preview::Ready));
        if !available
            && matches!(
                self.local_run,
                Some((LocalTarget::App(LocalMode::X86), LocalPhase::Stopped))
            )
        {
            self.local_run = None;
        }
    }

    fn set_heaven(&mut self, available: bool) {
        self.heaven = available.then(|| self.heaven.unwrap_or(Preview::Ready));
        if !available
            && matches!(
                self.local_run,
                Some((LocalTarget::Heaven, LocalPhase::Stopped))
            )
        {
            self.local_run = None;
        }
    }

    fn set_local_modes(&mut self, dx12: bool, modes: LocalModes) {
        let index = usize::from(dx12);
        self.local_modes[index] = modes;
        self.local_apps[index] = match self.local_apps[index] {
            _ if !modes.preview && !modes.session => None,
            Some(Preview::Finished(stats)) if modes.supports(stats.continuous) => {
                Some(Preview::Finished(stats))
            }
            _ => Some(Preview::Ready),
        };
        if let Some((LocalTarget::App(mode), LocalPhase::Stopped)) = self.local_run
            && !mode.x86
            && mode.dx12 == dx12
            && !modes.supports(mode.continuous)
        {
            self.local_run = None;
        }
    }

    // Keep the owner's view unchanged until commit. Each published snapshot
    // carries the same launch token, never the selection or a file name.
    fn preparation_updates(
        &self,
        target: LocalTarget,
        token: &Arc<PreviewToken>,
        publish: impl Fn(View),
    ) -> impl Fn(PackProgress, Duration) {
        let show = move |progress| {
            let mut preparing = self.clone();
            preparing.local_app_error = None;
            preparing.local_run = Some((target, LocalPhase::Preparing(token.clone(), progress)));
            publish(preparing);
        };
        show(None);
        let last = std::cell::Cell::new(None);
        move |progress: PackProgress, elapsed: Duration| {
            if token.cancelled() || crate::lifecycle_producers::GLOBAL.closing() {
                return;
            }
            // The packer reports whole-pass 5% steps. Skip fast jobs and bursts.
            let due = match last.get() {
                None => elapsed >= Duration::from_millis(150),
                Some((previous, at)) => {
                    progress != previous && elapsed.saturating_sub(at) >= Duration::from_millis(200)
                }
            };
            if due {
                last.set(Some((progress, elapsed)));
                show(Some(progress));
            }
        }
    }

    fn begin_local(&mut self, target: LocalTarget, token: Arc<PreviewToken>) {
        self.local_app_error = None;
        self.local_run = Some((target, LocalPhase::Controller(token, None)));
        match target {
            LocalTarget::App(LocalMode::X86) => self.x86 = Some(Preview::Active),
            LocalTarget::App(mode) => self.begin_preview(Game::LocalApp(mode.dx12)),
            LocalTarget::Heaven => self.heaven = Some(Preview::Active),
        }
    }

    fn update_local_stage(&mut self, token: &Arc<PreviewToken>, next: AppStage) -> bool {
        let Some((_, LocalPhase::Controller(current, stage))) = &mut self.local_run else {
            return false;
        };
        if !Arc::ptr_eq(token, current) || stage.is_some_and(|old| old >= next) {
            return false;
        }
        *stage = Some(next);
        true
    }

    fn begin_preview(&mut self, game: Game) {
        // The three Windows choices share one card. Do not imply the last
        // run finished or reclaimed its disk if this attempt fails.
        if matches!(
            game,
            Game::WindowsSopwith | Game::WindowsReady | Game::WindowsScanout
        ) {
            self.windows_game = self.windows_game.map(|_| Preview::Ready);
            self.windows_ready = self.windows_ready.map(|_| Preview::Ready);
            self.windows_direct = self.windows_direct.map(|_| Preview::Ready);
        }
        match game {
            Game::LocalApp(dx12) => {
                for state in self.local_apps.iter_mut().flatten() {
                    *state = Preview::Ready;
                }
                self.local_apps[usize::from(dx12)] = Some(Preview::Active);
            }
            Game::Sopwith(_) => self.preview = Some(Preview::Active),
            Game::LibreQuake | Game::LibreAudioQa => self.libre = Some(Preview::Active),
            Game::Fte(FteKit::Sustain92) => self.fte_sustain = Some(Preview::Active),
            Game::Fte(kit) => self.fte = Some((kit, Preview::Active)),
            Game::Scene12 => self.scene12 = Some(Preview::Active),
            Game::WindowsSopwith => self.windows_game = Some(Preview::Active),
            Game::WindowsReady => self.windows_ready = Some(Preview::Active),
            Game::WindowsScanout => self.windows_direct = Some(Preview::Active),
            Game::ProtonQa(kit) => self.proton_qa = Some((kit, Preview::Active)),
        }
    }

    fn stop_local(&mut self, token: &Arc<PreviewToken>, cancel: impl FnOnce() -> io::Result<()>) {
        let Some((mode, LocalPhase::Controller(current, _))) = &self.local_run else {
            return;
        };
        if !Arc::ptr_eq(current, token) {
            return;
        }
        if cancel().is_err() {
            self.local_app_error = Some(LOCAL_APP_STOP_FAILED.into());
            return;
        }
        if self.local_app_error.as_deref() == Some(LOCAL_APP_STOP_FAILED) {
            self.local_app_error = None;
        }
        self.local_run = Some((*mode, LocalPhase::Stopping));
    }

    fn finish_preview(&mut self, result: io::Result<Played>) {
        if let Some((target, LocalPhase::Controller(..) | LocalPhase::Stopping)) = self.local_run {
            let mode = target.mode();
            let slot = match target {
                LocalTarget::App(LocalMode::X86) => &mut self.x86,
                LocalTarget::App(_) => &mut self.local_apps[usize::from(mode.dx12)],
                LocalTarget::Heaven => &mut self.heaven,
            };
            if self.local_app_error.as_deref() == Some(LOCAL_APP_STOP_FAILED) {
                self.local_app_error = None;
            }
            if let Some((_, LocalPhase::Stopping)) = self.local_run.take() {
                // finish() still checked the receipt and reaped the child. A
                // racing success must not turn an operator stop into a pass.
                *slot = Some(Preview::Ready);
                self.local_run = Some((target, LocalPhase::Stopped));
                if let Err(error) = result
                    && error.kind() != io::ErrorKind::Interrupted
                {
                    self.local_app_error = Some(app_failure(&error).into());
                }
                return;
            }
            *slot = Some(match result {
                Ok(Played::LocalApp(stats))
                    if *slot == Some(Preview::Active)
                        && mode.dx12 == stats.dx12
                        && mode.continuous == stats.continuous =>
                {
                    Preview::Finished(stats)
                }
                other => {
                    let message = match other {
                        Err(error) => app_failure(&error),
                        Ok(_) => LOCAL_APP_FAILED,
                    };
                    self.local_app_error = Some(message.into());
                    Preview::Ready
                }
            });
            return;
        }
        match result {
            Ok(Played::LocalApp(_)) => self.local_app_error = Some(LOCAL_APP_FAILED.into()),
            Ok(Played::Sopwith(data)) => self.preview = Some(Preview::Finished(data.summary)),
            Ok(Played::LibreQuake(data)) => self.libre = Some(Preview::Finished(data.summary)),
            Ok(Played::Fte(data)) if data.kit == FteKit::Sustain92 => {
                self.fte_sustain = Some(Preview::Finished(data.summary));
            }
            Ok(Played::Fte(data)) => self.fte = Some((data.kit, Preview::Finished(data.summary))),
            Ok(Played::Scene12(data)) => self.scene12 = Some(Preview::Finished(data.summary)),
            Ok(Played::WindowsSopwith(data)) => {
                self.windows_game = Some(Preview::Finished(data.summary))
            }
            Ok(Played::WindowsReady(data)) => {
                self.windows_ready = Some(Preview::Finished(data.summary))
            }
            Ok(Played::WindowsScanout(data)) => {
                self.windows_direct = Some(Preview::Finished(data.summary))
            }
            Ok(Played::ProtonQa(data)) => {
                self.proton_qa = Some((data.summary.experiment, Preview::Finished(data.summary)));
            }
            Err(err) => {
                self.error = Some(err.to_string());
                if self.windows_game == Some(Preview::Active) {
                    self.windows_game = Some(Preview::Ready);
                }
                if self.windows_ready == Some(Preview::Active) {
                    self.windows_ready = Some(Preview::Ready);
                }
                if self.windows_direct == Some(Preview::Active) {
                    self.windows_direct = Some(Preview::Ready);
                }
                if let Some((kit, Preview::Active)) = self.proton_qa {
                    self.proton_qa = Some((kit, Preview::Ready));
                }
                if self.libre == Some(Preview::Active) {
                    self.libre = Some(Preview::Ready);
                }
                if self.scene12 == Some(Preview::Active) {
                    self.scene12 = Some(Preview::Ready);
                }
                if let Some((kit, Preview::Active)) = self.fte {
                    self.fte = Some((kit, Preview::Ready));
                }
                if self.fte_sustain == Some(Preview::Active) {
                    self.fte_sustain = Some(Preview::Ready);
                }
                if self.preview == Some(Preview::Active) {
                    self.preview = Some(Preview::Ready);
                }
            }
        }
    }

    pub(crate) fn viewer_available(&self) -> bool {
        self.limits
            .as_ref()
            .is_some_and(|limits| limits.surface_viewer && limits.arch == "arm64")
    }

    fn can_choose_viewer(&self, row: &Row) -> bool {
        !self.working
            && row.can_choose_boot()
            && row.entry.spec.provider == Provider::Linux
            && row.entry.spec.arch == "arm64"
            && self.supports(&row.entry)
    }

    pub(crate) fn viewer_clipboard_available(&self, row: &Row) -> bool {
        self.can_choose_viewer(row)
            && self
                .limits
                .as_ref()
                .is_some_and(Limits::supports_viewer_clipboard)
    }

    pub(crate) fn viewer_playback_available(&self, row: &Row) -> bool {
        self.can_choose_viewer(row)
            && self
                .limits
                .as_ref()
                .is_some_and(Limits::supports_viewer_playback)
    }

    pub fn guest_catalog(&self, source: (ProfileId, u64)) -> Option<&GuestCatalog> {
        self.rows
            .iter()
            .find(|row| row.catalog_source() == Some(source))?
            .guest_catalog
            .as_deref()
    }

    pub fn supports(&self, entry: &Entry) -> bool {
        self.limits.as_ref().is_some_and(|limits| {
            limits.supports(entry.spec.provider, entry.spec.translation)
                && (!entry.offline || limits.linux_offline)
                && (entry.spec.provider == Provider::WindowsTcg || entry.spec.arch == limits.arch)
        })
    }

    pub fn windows_diagnostics_iso_available(&self, row: &Row) -> bool {
        !self.working
            && row.can_choose_boot()
            && self.supports(&row.entry)
            && Boot::WindowsDiagnosticsIso
                .check_provider(&row.entry)
                .is_ok()
            && self
                .limits
                .as_ref()
                .is_some_and(Limits::supports_windows_diagnostics_iso)
    }

    pub fn installer_once_available(&self, row: &Row) -> bool {
        !self.working
            && row.can_choose_boot()
            && self.supports(&row.entry)
            && self
                .limits
                .as_ref()
                .is_some_and(|limits| limits.installer_once)
    }

    // A missing ISO is normal after installation. Offer recovery even on
    // a cold scan, but don't turn it into a boot error or require the ISO.
    pub fn offer_replacement(&self, row: &Row) -> bool {
        !row.can_install && row.entry.spec.installer.is_some() && self.installer_once_available(row)
    }

    // Never serialize Entry, paths, guest identity data or untrusted helper
    // messages into diagnostics shared with an MCP client.
    pub(crate) fn summary(&self, inventory: bool) -> serde_json::Value {
        use serde_json::json;
        let mut summary = json!({
            "cached": true,
            "working": self.working || matches!(self.local_run, Some((_, LocalPhase::Preparing(..)))),
            "registered": self.rows.len(),
            "active_here": self.rows.iter().filter(|r|r.active()).count(),
            "host_arch": architecture(),
            "limits": self.limits,
            "attention_required": self.error.is_some() || self.local_app_error.is_some()
                || self.rows.iter().any(Row::attention_required),
        });
        if inventory {
            let app_state =
                |mode: LocalMode, slot: Option<Preview<crate::game_session::local_app::Stats>>| {
                    let mut state = json!({"state":"ready"});
                    if let Some((LocalTarget::App(current), phase)) = &self.local_run
                        && *current == mode
                    {
                        if let LocalPhase::Controller(_, Some(step)) = phase {
                            state["phase"] = json!(step.name());
                            if let AppStage::Disk(percent) = step {
                                state["base_percent"] = json!(percent);
                            }
                        }
                        state["state"] = json!(match phase {
                            LocalPhase::Preparing(token, _) if token.cancelled() => "stopping",
                            LocalPhase::Preparing(..) => "preparing",
                            LocalPhase::Controller(..) => "active",
                            LocalPhase::Stopping => "stopping",
                            LocalPhase::Stopped => "stopped",
                        });
                    } else if let Some(Preview::Finished(stats)) = slot
                        && stats.dx12 == mode.dx12
                        && stats.continuous == mode.continuous
                    {
                        state = Preview::Finished(stats).summary();
                    }
                    state["local_saves_available"] =
                        json!(mode.supports_saves(self.local_save_slots));
                    state
                };
            for (index, modes) in self.local_modes.iter().enumerate() {
                for (continuous, kind) in [(false, "preview"), (true, "session")] {
                    if modes.supports(continuous) {
                        let mode = LocalMode {
                            dx12: index == 1,
                            continuous,
                            x86: false,
                        };
                        summary[format!("local_dx{}_{kind}", 11 + index)] =
                            app_state(mode, self.local_apps[index]);
                    }
                }
            }
            if self.x86.is_some() {
                summary["local_x86_dx11_session"] = app_state(LocalMode::X86, self.x86);
            }
            if let Some(preview) = self.preview {
                summary["sopwith_preview"] = preview.summary();
            }
            if let Some(libre) = self.libre {
                summary["librequake_preview"] = libre.summary();
            }
            if let Some((kit, fte)) = self.fte {
                let mut state = fte.summary();
                state["kit"] = json!(kit);
                summary["librequake_x64_preview"] = state;
            }
            if let Some(test) = self.fte_sustain {
                summary["librequake_x64_sustain"] = test.summary();
            }
            if let Some(scene) = self.scene12 {
                summary["scene12_preview"] = scene.summary();
            }
            if let Some(windows) = self.windows_game {
                summary["windows_sopwith_preview"] = windows.summary();
            }
            if let Some(windows) = self.windows_ready {
                summary["windows_sopwith_ready"] = windows.summary();
            }
            if let Some(direct) = self.windows_direct {
                summary["windows_sopwith_direct"] = direct.summary();
            }
            if let Some((kit, test)) = self.proton_qa {
                summary["sopwith_proton"] = test.summary();
                summary["sopwith_proton"]["experiment"] = serde_json::json!(kit);
            }
            summary["machines"] = self
                .rows
                .iter()
                .map(|r| {
                    let spec = &r.entry.spec;
                    let state = if r.busy {
                        json!("in_use_elsewhere")
                    } else if r.allocated.is_none() && !r.active() {
                        json!("unavailable")
                    } else {
                        json!(r.state)
                    };
                    let mut machine = json!({"name":spec.name,"state":state,"arch":spec.arch,"cpus":spec.cpus,
                    "provider":spec.provider, "translation":spec.translation,
                    "network_mode":if spec.provider.windows() || r.entry.offline { "offline" } else { "nat" },
                    "provider_available":self.limits.as_ref().map(|_| self.supports(&r.entry)),
                    "memory_mib":spec.memory_mib,"disk_gib":spec.disk_gib,
                    "allocated_bytes":r.allocated,"installer_attached":r.installer,
                    "saved_installer_present":r.can_install,
                    "saved_installer_failed":r.saved_installer_failed,
                    "installer_once_available":self.installer_once_available(r),
                    "installer_replacement_offered":self.offer_replacement(r),
                    "windows_diagnostics_iso_available":self.windows_diagnostics_iso_available(r),
                    "viewer_clipboard_available":self.viewer_clipboard_available(r),
                    "viewer_playback_available":self.viewer_playback_available(r),
                    "viewer_playback_requested":r.viewer_playback(),
                    "data_iso_attached":r.data_iso_attached,
                    "install_percent":r.install_percent,
                    "console_visible":r.console,"shutdown_requested":r.shutdown_requested,
                    "attention_required":r.attention_required()});
                    if let Some(catalog) = &r.guest_catalog {
                        machine["guest_catalog"] = catalog.summary();
                    }
                    if let Some(status) = r.windows_graphics {
                        machine["windows_graphics"] = status.summary();
                    }
                    if let Some(phase) = r.viewer_phase() {
                        machine["viewer_phase"] = json!(phase);
                        if let Some(choices) = r.viewer_choices() {
                            machine["viewer_choice_count"] = json!(choices.len());
                        }
                        if let Some(stats) = r.viewer_counters.and_then(|c| c.summary(phase)) {
                            machine["viewer_metrics"] = stats;
                        }
                    }
                    machine
                })
                .collect();
        }
        summary
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Show,
    Pause,
    Resume,
    Shutdown,
    CancelInstall,
    Force,
    #[cfg(test)]
    Hide,
}
impl Op {
    fn wire(self, state: State) -> io::Result<&'static str> {
        use State::*;
        Ok(match (self, state) {
            (Self::Show, Running | Paused) => "show",
            #[cfg(test)]
            (Self::Hide, Running | Paused) => "hide",
            (Self::Pause, Running) => "pause",
            (Self::Resume, Paused) => "resume",
            (Self::Shutdown, Running) => "shutdown",
            (Self::CancelInstall, Installing) => "cancel-install",
            (Self::Force, Starting | Running | Paused | Pausing | Resuming | Stopping) => "force",
            _ => return Err(invalid("The machine state changed. Reload and try again.")),
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Request {
    Play(Game),
    LocalApp(LocalSelection, Arc<PreviewToken>),
    Inspect,
    Refresh,
    Create(Draft),
    Register(PathBuf, Option<Entry>),
    SetOffline(Entry, bool),
    SetResources(Entry, Resources),
    Forget(Entry),
    Trash(Entry),
    Start(Entry, Boot),
    StartMedia(Entry, worker::SelectedMedia),
    Control(ProfileId, u64, Op),
    Viewer(ProfileId, u64, Arc<viewer::Snapshot>, ViewerAction),
}

// A directory exists only in the local picker and its one-shot worker message.
pub(crate) enum AppLibrary {
    Choose(PathBuf),
    RestoreDefault,
    Reload,
}

enum Message {
    AppLibrary(AppLibrary),
    AppStage(Arc<PreviewToken>, AppStage),
    PreviewFinished(Arc<PreviewToken>, io::Result<Vec<u8>>),
    StopLocal(Arc<PreviewToken>),
    Action(Request),
    Report(ProfileId, u64, Option<io::Result<worker::Event>>),
    Exit(mpsc::Sender<()>),
}

struct Session {
    entry: Entry,
    generation: u64,
    child: Process,
    state: State,
    console: bool,
    installer: bool,
    starting_installer: bool,
    data_iso_attached: bool,
    guest_catalog: Option<Arc<GuestCatalog>>,
    windows_graphics: Option<WindowsReport>,
    viewer: Option<viewer::Viewer>,
    install_percent: Option<u8>,
    shutdown_requested: bool,
    message: Option<String>,
    deadline: Option<Instant>,
}

struct Owner {
    preview: Option<(Arc<PreviewToken>, GameSession)>,
    index: PathBuf,
    helper: Helper,
    sender: mpsc::SyncSender<Message>,
    sessions: HashMap<ProfileId, Session>,
    // A new bundle is registered before the helper starts, but not yet in rows.
    installer_failure: Option<(Entry, String)>,
    serial: u64,
    view: View,
}

impl Owner {
    fn scan_local_apps(&mut self, replaced: bool) {
        use crate::game_preview::library;
        let selection = library::selection();
        let entries = library::Entries::scan(selection.root.as_deref());
        self.view.update_app_library(&selection, replaced);
        self.view.local_save_slots = entries.save_slots;
        self.view.dx12_opaque_root = entries.dx12_opaque_root;
        self.view.set_x86(entries.x86);
        self.view.set_heaven(entries.heaven);
        for (i, dx12) in [false, true].into_iter().enumerate() {
            self.view.set_local_modes(
                dx12,
                LocalModes {
                    preview: entries.preview[i],
                    session: entries.session[i],
                },
            );
        }
        // Keep installed routes and their receipts visible even when the
        // library is temporarily short of space. Never probe on AppKit.
        if let Some(root) = selection.root
            && entries.any()
        {
            self.view.app_storage_error = crate::game_session::local_app::launch_storage(&root)
                .err()
                .map(|e| e.kind());
        }
    }

    fn scan(&mut self) -> io::Result<()> {
        if self.preview.is_none() {
            self.scan_local_apps(false);
            self.view.preview_kits = crate::game_preview::available();
            self.view.preview = (!self.view.preview_kits.is_empty())
                .then(|| self.view.preview.unwrap_or(Preview::Ready));
            let libre = crate::game_preview::LibreKits::available();
            self.view.libre = libre
                .play
                .then(|| self.view.libre.unwrap_or(Preview::Ready));
            self.view.fte = libre.fte_play.map(|kit| match self.view.fte {
                Some(previous) if previous.0 == kit => previous,
                _ => (kit, Preview::Ready),
            });
            self.view.fte_sustain = libre
                .x64_sustain_qa
                .then(|| self.view.fte_sustain.unwrap_or(Preview::Ready));
            self.view.scene12 = crate::game_preview::scene12_runner()
                .map(|_| self.view.scene12.unwrap_or(Preview::Ready));
            self.view.windows_game = crate::game_preview::windows::entry()
                .map(|_| self.view.windows_game.unwrap_or(Preview::Ready));
            self.view.windows_ready = crate::game_preview::windows::ready()
                .map(|_| self.view.windows_ready.unwrap_or(Preview::Ready));
            self.view.windows_direct = crate::game_preview::windows::scanout()
                .map(|_| self.view.windows_direct.unwrap_or(Preview::Ready));
            self.view.proton_qa = ProtonKit::available().map(|kit| match self.view.proton_qa {
                Some(previous) if previous.0 == kit => previous,
                _ => (kit, Preview::Ready),
            });
        }
        self.scan_catalog()
    }

    fn scan_catalog(&mut self) -> io::Result<()> {
        let mut previous = HashMap::new();
        let catalog = Library::load(&self.index)?;
        for row in self
            .view
            .rows
            .iter()
            .filter(|r| r.state == State::Failed && !r.active())
        {
            previous.insert(
                row.entry.spec.id,
                (
                    row.entry.clone(),
                    row.issue.clone(),
                    row.saved_installer_failed,
                ),
            );
        }
        if let Some((entry, issue)) = self.installer_failure.take() {
            previous.insert(entry.spec.id, (entry, Some(issue), true));
        }
        self.view.folder = catalog.folder;
        self.view.rows = catalog
            .entries
            .into_iter()
            .filter(|e| !self.sessions.contains_key(&e.spec.id))
            .chain(self.sessions.values().map(|s| s.entry.clone()))
            .map(|entry| {
                let inspection = entry.inspect();
                let active = self.sessions.get(&entry.spec.id);
                let info = inspection.as_ref().ok();
                let failure = previous
                    .remove(&entry.spec.id)
                    .filter(|(old, _, _)| old == &entry && info.is_some_and(|i| !i.busy));
                Row {
                    state: if failure.is_some() {
                        State::Failed
                    } else {
                        State::Stopped
                    },
                    generation: None,
                    guest_catalog: None,
                    windows_graphics: None,
                    viewer: None,
                    viewer_counters: None,
                    viewer_clipboard: false,
                    viewer_playback: false,
                    shutdown_requested: false,
                    console: false,
                    installer: false,
                    data_iso_attached: false,
                    install_percent: None,
                    busy: active.is_none() && info.is_some_and(|i| i.busy),
                    owned: info.is_some_and(|i| i.owned),
                    allocated: info.map(|i| i.allocated),
                    can_install: info.is_some_and(|i| i.can_install),
                    saved_installer_failed: failure.as_ref().is_some_and(|(_, _, failed)| *failed),
                    issue: inspection
                        .err()
                        .map(|e| e.to_string())
                        .or_else(|| failure.and_then(|(_, msg, _)| msg)),
                    entry,
                }
            })
            .collect();
        self.view
            .rows
            .sort_by_cached_key(|r| r.entry.spec.name.to_lowercase());
        self.update_sessions();
        Ok(())
    }

    fn update_sessions(&mut self) {
        let viewer_available = self.view.viewer_available();
        for row in &mut self.view.rows {
            if let Some(session) = self.sessions.get(&row.entry.spec.id) {
                row.generation = Some(session.generation);
                row.state = session.state;
                row.console = session.console;
                row.shutdown_requested =
                    session.shutdown_requested && session.state == State::Running;
                row.installer = session.installer;
                row.saved_installer_failed = false;
                row.data_iso_attached = session.data_iso_attached;
                row.guest_catalog = session.guest_catalog.clone();
                row.windows_graphics = session.windows_graphics;
                row.viewer_clipboard = session.viewer.as_ref().is_some_and(|v| v.clipboard);
                row.viewer_playback = session.viewer.as_ref().is_some_and(|v| v.playback);
                let viewer = session.viewer.as_ref().filter(|_| viewer_available);
                row.viewer = viewer.and_then(viewer::Viewer::snapshot);
                row.viewer_counters = viewer.and_then(viewer::Viewer::counters);
                row.install_percent = session.install_percent;
                row.issue = session.message.clone();
            }
        }
    }

    fn limits(&mut self) -> io::Result<Limits> {
        if self.view.limits.is_none() {
            self.view.limits = Some(self.helper.probe()?);
        }
        Ok(self.view.limits.clone().unwrap())
    }

    fn idle(&self, entry: &Entry) -> io::Result<()> {
        if self.sessions.contains_key(&entry.spec.id) {
            return Err(invalid("The virtual machine is already in use."));
        }
        Ok(())
    }

    fn boot(
        &mut self,
        entry: Entry,
        boot: Boot,
        media: Option<worker::SelectedMedia>,
    ) -> io::Result<()> {
        self.idle(&entry)?;
        boot.check_provider(&entry)?;
        boot.check_options(self.view.limits.as_ref())?;
        let chose_options = boot.clipboard() || boot.playback();
        if (matches!(boot, Boot::InstallerOnce | Boot::WindowsDiagnosticsIso) || chose_options)
            && !self
                .view
                .rows
                .iter()
                .any(|row| row.entry == entry && row.can_choose_boot())
        {
            return Err(invalid("The machine state changed. Reload and try again."));
        }
        let limits = if entry.offline
            || chose_options
            || matches!(
                boot,
                Boot::DataIso | Boot::InstallerOnce | Boot::WindowsDiagnosticsIso
            ) {
            // The helper can be replaced while a chooser or confirmation is open.
            let current = self.helper.probe()?;
            if let Err(error) = boot.check_options(Some(&current)) {
                if let Some(cached) = self.view.limits.as_mut() {
                    cached.viewer_clipboard &= current.supports_viewer_clipboard();
                    cached.viewer_playback &= current.supports_viewer_playback();
                }
                return Err(error);
            }
            if entry.offline && !current.linux_offline {
                if let Some(cached) = self.view.limits.as_mut() {
                    cached.linux_offline = false;
                }
                return Err(invalid("This VM helper does not support offline Linux."));
            }
            if boot == Boot::InstallerOnce && !current.installer_once {
                if let Some(cached) = self.view.limits.as_mut() {
                    cached.installer_once = false;
                }
                return Err(invalid(
                    "This VM helper does not support one-time installers.",
                ));
            }
            if boot == Boot::WindowsDiagnosticsIso && !current.supports_windows_diagnostics_iso() {
                if let Some(cached) = self.view.limits.as_mut() {
                    cached.windows_diagnostics_iso = false;
                }
                return Err(invalid(
                    "This VM helper does not support Windows diagnostics with a data ISO.",
                ));
            }
            if boot == Boot::DataIso && !current.data_iso {
                if let Some(cached) = self.view.limits.as_mut() {
                    cached.data_iso = false;
                }
                return Err(invalid(
                    "This VM helper does not support data ISO attachment.",
                ));
            }
            current
        } else {
            self.limits()?
        };
        if boot.is_viewer() && !limits.surface_viewer {
            return Err(invalid("Window reception is unavailable on this Mac."));
        }
        entry.spec.check_host(&limits)?;
        Library::load(&self.index)?.current(&entry)?;
        let installer = boot == Boot::Installer;
        entry.check_boot(installer)?;
        let id = entry.spec.id;
        self.serial += 1;
        let generation = self.serial;
        let tx = self.sender.clone();
        let child = self
            .helper
            .start(&entry, boot, &limits, media, move |event| {
                tx.send(Message::Report(id, generation, event)).is_ok()
            })?;
        self.sessions.insert(
            id,
            Session {
                entry,
                generation,
                child,
                state: State::Starting,
                console: false,
                installer,
                starting_installer: installer,
                data_iso_attached: false,
                guest_catalog: GuestCatalog::initial(boot),
                windows_graphics: matches!(
                    boot,
                    Boot::WindowsDiagnostics | Boot::WindowsDiagnosticsIso
                )
                .then_some(WindowsReport::WAITING),
                viewer: viewer::Viewer::initial(boot, limits.viewer_choices),
                install_percent: None,
                shutdown_requested: false,
                message: None,
                deadline: Some(Instant::now() + Duration::from_secs(45)),
            },
        );
        Ok(())
    }

    fn boot_installer(&mut self, entry: Entry) -> io::Result<()> {
        self.idle(&entry)?;
        if let Err(error) = self.boot(entry.clone(), Boot::Installer, None) {
            self.installer_failure = Some((entry, error.to_string()));
            return Err(error);
        }
        Ok(())
    }

    fn session(&mut self, id: ProfileId, generation: u64) -> io::Result<&mut Session> {
        self.sessions
            .get_mut(&id)
            .filter(|s| s.generation == generation)
            .ok_or_else(|| invalid("The machine state changed. Reload and try again."))
    }

    fn play(
        &mut self,
        game: Game,
        selection: Option<(&LocalSelection, &Arc<PreviewToken>)>,
        publish: impl Fn(View),
    ) -> io::Result<()> {
        if self.preview.is_some() {
            return Err(invalid("The game preview is already running."));
        }
        let (token, (session, output)) = match (game, selection) {
            (Game::LocalApp(dx12), Some((app, token))) if dx12 == app.target().mode().dx12 => {
                if !app.available(&self.view) {
                    return Err(invalid(LOCAL_APP_UNAVAILABLE));
                }
                let prepared = {
                    let report = self.view.preparation_updates(app.target(), token, publish);
                    let start = Instant::now();
                    app.prepare(token, |progress| report(progress, start.elapsed()))
                };
                if crate::lifecycle_producers::GLOBAL.closing() || !token.commit() {
                    self.view.local_run = Some((app.target(), LocalPhase::Stopped));
                    return Ok(());
                }
                let started = prepared?
                    .start(true)
                    .map_err(|error| invalid(app.start_failure(&error)))?;
                (token.clone(), started)
            }
            (Game::LocalApp(_), None) | (_, Some(_)) => return Err(invalid(LOCAL_APP_SELECTION)),
            (_, None) => {
                let scripted = matches!(game, Game::ProtonQa(_) | Game::Fte(FteKit::Sustain92));
                (
                    Arc::<PreviewToken>::default(),
                    GameSession::start(game, scripted)?,
                )
            }
        };
        let sender = self.sender.clone();
        let reader_token = token.clone();
        std::thread::Builder::new()
            .name("cw-game".into())
            .spawn(move || {
                let result = if matches!(game, Game::LocalApp(_)) {
                    app_stage::collect(output, |step| {
                        let _ = sender.send(Message::AppStage(reader_token.clone(), step));
                    })
                } else {
                    GameSession::collect(output)
                };
                let _ = sender.send(Message::PreviewFinished(reader_token, result));
            })
            .map_err(|error| match game {
                Game::LocalApp(_) => invalid("Could not start the app preview monitor."),
                _ => error,
            })?;
        if let Some((app, _)) = selection {
            self.view.begin_local(app.target(), token.clone());
        } else {
            self.view.begin_preview(game);
        }
        self.preview = Some((token, session));
        Ok(())
    }

    fn action(&mut self, request: Request, publish: impl Fn(View)) -> io::Result<()> {
        match request {
            Request::Play(game) => self.play(game, None, publish)?,
            Request::LocalApp(app, token) => self.play(
                Game::LocalApp(app.target().mode().dx12),
                Some((&app, &token)),
                publish,
            )?,
            Request::Refresh | Request::Inspect => {
                let previously_available = self.view.viewer_available();
                self.view.limits = None;
                let probe = self.limits();
                let available = self.view.viewer_available();
                let choices = self.view.limits.as_ref().is_some_and(|l| l.viewer_choices);
                for session in self.sessions.values_mut() {
                    let Some(viewer) = &mut session.viewer else {
                        continue;
                    };
                    let choices_restored = viewer.refresh_choices(choices);
                    if !available {
                        viewer.update(None);
                    } else if !previously_available || choices_restored {
                        // Ask once for a fresh offer; never replay the old decision.
                        session.child.send("status")?;
                    }
                }
                self.update_sessions();
                probe?;
            }
            Request::Create(draft) => {
                let limits = self.limits()?;
                let (provider, translation) = (draft.provider, draft.translation);
                let entry = library::create(&self.index, draft, &limits, |path, id| {
                    self.helper.prepare(path, id, provider, translation)
                })?;
                self.boot_installer(entry).map_err(|_| {
                    invalid(
                        "Machine created. The installer could not start. Check the machine below.",
                    )
                })?;
            }
            Request::Register(path, previous) => {
                if let Some(e) = &previous {
                    self.idle(e)?;
                }
                Library::edit(&self.index, |catalog| {
                    catalog.register(&path, previous.as_ref())
                })?;
            }
            Request::SetOffline(entry, offline) => {
                self.idle(&entry)?;
                if offline && !self.limits()?.linux_offline {
                    return Err(invalid("This VM helper does not support offline Linux."));
                }
                Library::edit(&self.index, |catalog| catalog.set_offline(&entry, offline))?;
            }
            Request::SetResources(entry, resources) => {
                self.idle(&entry)?;
                if !self
                    .view
                    .rows
                    .iter()
                    .any(|r| r.entry == entry && r.can_edit_resources())
                {
                    return Err(invalid("The machine state changed. Reload and try again."));
                }
                let limits = self.helper.probe()?;
                if crate::lifecycle_producers::GLOBAL.closing() {
                    return Err(invalid("The machine state changed. Reload and try again."));
                }
                Library::set_resources(&self.index, &entry, resources, &limits)?;
            }
            Request::Forget(entry) => {
                self.idle(&entry)?;
                Library::edit(&self.index, |catalog| catalog.remove(&entry))?;
            }
            Request::Trash(entry) => {
                self.idle(&entry)?;
                Library::edit(&self.index, |catalog| catalog.remove(&entry)?.trash(trash))?;
            }
            Request::Start(entry, Boot::Installer) => self.boot_installer(entry)?,
            Request::Start(entry, boot) => self.boot(entry, boot, None)?,
            Request::StartMedia(entry, media) => self.boot(entry, media.boot(), Some(media))?,
            Request::Control(id, generation, op) => {
                let session = self.session(id, generation)?;
                session.child.send(op.wire(session.state)?)?;
                session.message = None;
            }
            Request::Viewer(id, generation, snapshot, action) => {
                if !self.view.viewer_available() {
                    return Err(invalid("Window reception is unavailable on this Mac."));
                }
                let session = self.session(id, generation)?;
                let viewer = session
                    .viewer
                    .as_mut()
                    .filter(|_| session.state == State::Running && !session.shutdown_requested)
                    .ok_or_else(|| invalid("Window reception is not active."))?;
                viewer.send(&snapshot, action, |command| session.child.send(command))?;
                session.message = None;
                self.update_sessions();
            }
        }
        Ok(())
    }
}

impl Owner {
    fn report(&mut self, id: ProfileId, generation: u64, event: Option<io::Result<worker::Event>>) {
        let Some(s) = self
            .sessions
            .get_mut(&id)
            .filter(|s| s.generation == generation)
        else {
            return;
        };
        match event {
            Some(Ok(mut event)) => {
                s.state = event.state;
                s.installer |= event.installer_once;
                // A failure after the guest went live is not a failed installer launch.
                if matches!(event.state, State::Running | State::Installing) {
                    s.starting_installer = false;
                }
                s.data_iso_attached = event.data_iso_attached;
                s.install_percent = event
                    .install_percent
                    .filter(|p| *p <= 100 && event.state == State::Installing);
                s.console = event.console;
                s.shutdown_requested = event.shutdown_requested;
                s.message = event.issue(s.message.take());
                GuestCatalog::update(&mut s.guest_catalog, event.state, event.guest_catalog);
                WindowsReport::update(&mut s.windows_graphics, event.state, event.windows_graphics);
                if let Some(viewer) = &mut s.viewer {
                    viewer.update(event.viewer);
                }
                match s.state {
                    State::Starting => {}
                    State::Stopped | State::Failed => {
                        s.viewer = None;
                        s.deadline = Some(Instant::now() + Duration::from_secs(5))
                    }
                    _ => s.deadline = None,
                }
            }
            Some(Err(error)) => {
                s.child.close();
                s.state = State::Failed;
                s.data_iso_attached = false;
                s.guest_catalog = None;
                s.windows_graphics = None;
                s.viewer = None;
                s.message = Some(error.to_string());
                s.deadline = Some(Instant::now() + Duration::from_secs(15));
            }
            None => {
                let mut s = self.sessions.remove(&id).unwrap();
                let result = s.child.finish(Instant::now() + Duration::from_secs(3));
                // On timeout Process::drop still has to terminate and reap the helper.
                drop(s.child);
                let failure = if s.state == State::Stopped && result.is_ok() {
                    None
                } else {
                    Some(s.message.unwrap_or_else(|| {
                        result.err().map(|e| e.to_string()).unwrap_or_else(|| {
                            "The virtual machine disconnected unexpectedly.".into()
                        })
                    }))
                };
                if let Some(row) = self.view.rows.iter_mut().find(|r| r.entry.spec.id == id) {
                    row.generation = None;
                    row.state = if failure.is_some() {
                        State::Failed
                    } else {
                        State::Stopped
                    };
                    row.console = false;
                    row.shutdown_requested = false;
                    row.installer = false;
                    row.data_iso_attached = false;
                    row.guest_catalog = None;
                    row.windows_graphics = None;
                    row.viewer = None;
                    row.viewer_counters = None;
                    row.viewer_clipboard = false;
                    row.viewer_playback = false;
                    row.install_percent = None;
                    row.saved_installer_failed = failure.is_some() && s.starting_installer;
                    row.issue = failure;
                    row.inspect_after_exit();
                }
            }
        }
        self.update_sessions();
    }

    fn run(mut self, rx: mpsc::Receiver<Message>, publish: impl Fn(View)) {
        self.view.error = self.scan().err().map(|e| e.to_string());
        if !self.view.rows.is_empty() {
            self.view.error = self.limits().err().map(|e| e.to_string());
        }
        publish(self.view.clone());
        loop {
            let message = match self.sessions.values().filter_map(|s| s.deadline).min() {
                None => rx.recv().ok(),
                Some(d) => match rx.recv_timeout(d.saturating_duration_since(Instant::now())) {
                    Ok(msg) => Some(msg),
                    Err(mpsc::RecvTimeoutError::Disconnected) => None,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(s) = self.sessions.values_mut().find(|s| s.deadline == Some(d))
                        {
                            s.state = State::Failed;
                            s.message.get_or_insert_with(|| {
                                "The virtual machine helper timed out.".into()
                            });
                            let id = s.entry.spec.id;
                            let generation = s.generation;
                            self.report(id, generation, None);
                            publish(self.view.clone());
                        }
                        continue;
                    }
                },
            };
            match message {
                Some(Message::AppLibrary(command)) => {
                    if self.preview.is_some()
                        || !self.view.can_change_app_library()
                        || crate::lifecycle_producers::GLOBAL.closing()
                    {
                        continue;
                    }
                    // This is independent of the VM helper, its errors and the VM index.
                    self.view.working = true;
                    self.view.app_library_error = None;
                    publish(self.view.clone());
                    let result = match &command {
                        AppLibrary::Choose(path) => {
                            crate::game_session::library::select(Some(path))
                        }
                        AppLibrary::RestoreDefault => crate::game_session::library::select(None),
                        AppLibrary::Reload => Ok(()),
                    };
                    self.scan_local_apps(result.is_ok() && !matches!(command, AppLibrary::Reload));
                    self.view.app_library_error = result.err().map(|error| error.kind());
                    self.view.working = false;
                }
                Some(Message::Action(request)) => {
                    let local = matches!(request, Request::LocalApp(..));
                    let resources_only = matches!(request, Request::SetResources(..));
                    let refresh = !matches!(
                        request,
                        Request::Control(..)
                            | Request::Viewer(..)
                            | Request::Play(_)
                            | Request::LocalApp(..)
                    );
                    let previous = if matches!(request, Request::Inspect) {
                        self.view.error.clone()
                    } else {
                        None
                    };
                    if refresh {
                        self.view.working = true;
                        self.view.error = None;
                        publish(self.view.clone());
                    }
                    let mut result = self.action(request, &publish);
                    if refresh {
                        result = result.and(if resources_only {
                            self.scan_catalog()
                        } else {
                            self.scan()
                        });
                        self.view.working = false;
                    }
                    if local {
                        self.view.local_app_error = result.err().map(|e| e.to_string());
                    } else {
                        self.view.error = result.err().map(|e| e.to_string()).or(previous);
                    }
                }
                Some(Message::Report(id, generation, report)) => {
                    self.report(id, generation, report)
                }
                Some(Message::StopLocal(token)) => {
                    let Some((current, session)) = &mut self.preview else {
                        continue;
                    };
                    if !Arc::ptr_eq(current, &token) {
                        continue;
                    }
                    self.view.stop_local(&token, || session.cancel_local());
                }
                Some(Message::AppStage(token, step)) => {
                    if !self.view.update_local_stage(&token, step) {
                        continue;
                    }
                }
                Some(Message::PreviewFinished(token, output)) => {
                    let Some(session) = take_finished(&mut self.preview, &token) else {
                        continue;
                    };
                    self.view.finish_preview(session.finish(output));
                }
                Some(Message::Exit(done)) => {
                    drop(self.preview.take());
                    for s in self.sessions.values_mut() {
                        s.child.close();
                    }
                    let deadline = Instant::now() + Duration::from_secs(15);
                    for s in self.sessions.values_mut() {
                        let _ = s.child.finish(deadline);
                    }
                    self.sessions.clear();
                    let _ = done.send(());
                    break;
                }
                None => break,
            }
            publish(self.view.clone());
        }
    }
}

struct Controller {
    sender: mpsc::SyncSender<Message>,
    view: Arc<Mutex<View>>,
}

impl Controller {
    fn init(
        index: PathBuf,
        helper: PathBuf,
        notify: impl Fn() + Send + 'static,
    ) -> io::Result<Self> {
        let (sender, rx) = mpsc::sync_channel(64);
        let view = Arc::new(Mutex::new(View {
            working: true,
            ..View::default()
        }));
        let shared = view.clone();
        let actor = Owner {
            preview: None,
            index,
            helper: Helper(helper),
            sender: sender.clone(),
            sessions: HashMap::new(),
            installer_failure: None,
            serial: 0,
            view: View::default(),
        };
        std::thread::Builder::new()
            .name("cw-machines".into())
            .spawn(move || {
                actor.run(rx, |new| {
                    *shared.lock().unwrap() = new;
                    notify();
                })
            })?;
        Ok(Self { sender, view })
    }

    fn exit(&self) {
        let (done, rx) = mpsc::channel();
        if self.sender.try_send(Message::Exit(done)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_secs(16));
        }
    }
}

static SERVICE: OnceLock<Result<Controller, String>> = OnceLock::new();

pub(crate) fn initialize(tx: Sender<CompositorMessage>) {
    SERVICE.get_or_init(|| {
        let index = crate::container_sessions::config_path().with_file_name("machines.json");
        if !index.is_absolute() {
            return Err("Missing home directory.".into());
        }
        let helper = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("cocoa-way-vm");
        Controller::init(index, helper, move || {
            let _ = tx.send_timeout(
                CompositorMessage::MachinesChanged,
                Duration::from_millis(500),
            );
        })
        .map_err(|e| e.to_string())
    });
}

pub(crate) fn snapshot() -> View {
    match SERVICE.get() {
        Some(Ok(service)) => service.view.lock().unwrap().clone(),
        Some(Err(error)) => View {
            error: Some(error.clone()),
            ..View::default()
        },
        None => View::default(),
    }
}

pub(crate) const LOCAL_APP_SELECTION: &str =
    "Choose a local .exe and regular data files. No links or changes after selection.";
pub(crate) const LOCAL_APP_DATA: &str = "Choose data files or nonempty data subfolders under the .exe folder. Up to 2,047 distinct files, ASCII names only. No links, programs or runtime overrides.";
pub(crate) const LOCAL_APP_SIZE: &str = "Allow up to 8 GiB total. The EXE, SDL and data beyond the 64 largest assets must fit in 512 MiB.";
pub(crate) const LOCAL_APP_ARGS: &str = "Use up to 64 nonempty lines of printable ASCII, 512 characters per line and 8192 including separators.";
pub(crate) const LOCAL_APP_GODOT_DX12: &str = "Choose x64 DX12 and remove conflicting graphics arguments, or select the pack without a driver.";
pub(crate) const LOCAL_APP_PACK: &str =
    "Choose a single Godot pack or enter --main-pack manually, not both.";
pub(crate) const LOCAL_APP_UNAVAILABLE: &str =
    "The selected DirectX runtime is no longer available. Refresh the Machines page.";
pub(crate) const LOCAL_APP_BAD_PE: &str =
    "Choose a standalone Windows x64 or x86 EXE. ARM64 applications are not supported here.";
pub(crate) const LOCAL_APP_X86_UNAVAILABLE: &str =
    "A 32-bit EXE needs a matching WoW64 DX11 session. Choose a runtime with 32-bit app support.";
pub(crate) const LOCAL_APP_X86_DATA: &str =
    "For 32-bit apps, select only data files. No DLLs. The EXE and data must fit in 512 MiB.";
pub(crate) const LOCAL_APP_START: &str =
    "Could not start the app. Check the .exe and data files (ASCII paths, no runtime overrides).";
pub(crate) const LOCAL_APP_FAILED: &str = "The app ended without a verified result.";
pub(crate) const LOCAL_APP_STOP_FAILED: &str =
    "Could not request a stop. Try again or close the app window.";
pub(crate) const HEAVEN_SELECTION: &str = "Choose the original Windows Heaven 4.0 Basic folder containing bin and data. No links or changes after selection.";
pub(crate) const HEAVEN_START: &str = "Could not start Heaven 4.0. Check the original Basic installation and the matching WoW64 runtime.";
pub(crate) const HEAVEN_MISMATCH: &str =
    "The installation does not match Heaven 4.0 Basic. Choose the unmodified Windows Basic folder.";

// The launcher also returns arbitrary I/O errors. Only publish fixed UI text
// for an exact known diagnostic, never a substring or the original error.
fn app_start_failure(error: &io::Error) -> &'static str {
    use crate::game_session::local_app::{SAVES_UNAVAILABLE, SAVES_UNREADABLE};
    if error.kind() == io::ErrorKind::WouldBlock {
        return "The game preview is already running.";
    }
    match error.to_string().as_str() {
        "Missing or invalid local Proton preview runtime." => LOCAL_APP_UNAVAILABLE,
        SAVES_UNAVAILABLE => SAVES_UNAVAILABLE,
        SAVES_UNREADABLE => SAVES_UNREADABLE,
        "Missing or invalid 32-bit DX11 runtime. Select a matching library built with --include-wow64." => {
            LOCAL_APP_X86_UNAVAILABLE
        }
        crate::game_session::local_app::INVALID_VOLUME => {
            "Check the local APFS folder used for app previews."
        }
        crate::game_session::local_app::SPACE_REQUIRED
        | "Insufficient free space for a temporary app preview." => {
            "Not enough free space on the app preview volume."
        }
        s if s.strip_prefix("Cannot prepare the Windows application: ")
            == Some(crate::game_session::local_app::SPACE_REQUIRED) =>
        {
            "Not enough free space on the app preview volume."
        }
        "Cannot prepare the Windows application: Select a local x64 PE32+ Windows application." => {
            LOCAL_APP_BAD_PE
        }
        "Cannot prepare the Windows application: The installation does not match the bundled catalog."
        | "Cannot prepare the Windows application: Expected an i386 PE32 application." => {
            HEAVEN_MISMATCH
        }
        "The local preview runtime or selection changed."
        | "Cannot prepare the Windows application: A selected game file changed while packaging." => {
            "The runtime or selected files changed. Refresh and select the files again."
        }
        s if matches!(
            s.strip_prefix("Cannot prepare the Windows application: "),
            Some(
                crate::game_session::windows_payload::project::TOO_LARGE
                    | crate::game_session::windows_payload::project::TOO_MANY
            )
        ) =>
        {
            LOCAL_APP_SIZE
        }
        "Cannot prepare the Windows application: Select the official x64 SDL2 2.32.10 or SDL3 3.4.22 DLL beside the EXE." => {
            "Select the official x64 SDL2 2.32.10 or SDL3 3.4.22 DLL beside the EXE."
        }
        "Cannot prepare the Windows application: Invalid or conflicting Windows asset path."
        | "Cannot prepare the Windows application: Select data files only, not executables or runtime overrides." => {
            "Check data file names and remove executables or runtime overrides from the selection."
        }
        _ => LOCAL_APP_START,
    }
}

fn app_failure(error: &io::Error) -> &'static str {
    use crate::game_session::local_app::{SAVES_EMPTY, SAVES_FAILED};
    match error.to_string().as_str() {
        SAVES_EMPTY => SAVES_EMPTY,
        SAVES_FAILED => SAVES_FAILED,
        crate::game_session::local_app::SPACE_REQUIRED => {
            "Not enough free space on the app preview volume."
        }
        "The game preview is already running." => "The game preview is already running.",
        "The app or offline runtime failed validation before launch." => {
            "The app or offline runtime failed its launch checks."
        }
        "The app preview stopped without a receipt." => "The preview stopped without a result.",
        "The guest did not confirm the session service policy. Check the runtime or try Preview." => {
            "The guest did not confirm the session service policy. Check the runtime or try Preview."
        }
        "The local session timed out during startup or shutdown." => {
            "The local session timed out during startup or shutdown."
        }
        "The session exceeded a runtime limit or lost its host connection." => {
            "The session exceeded a runtime limit or lost its host connection."
        }
        crate::game_session::local_app::LOADER_EXIT => crate::game_session::local_app::LOADER_EXIT,
        crate::game_session::local_app::EARLY_EXIT => crate::game_session::local_app::EARLY_EXIT,
        crate::game_session::local_app::RUNTIME_EXIT => {
            crate::game_session::local_app::RUNTIME_EXIT
        }
        crate::game_session::local_app::UNSUPPORTED_COMPOSITION => {
            crate::game_session::local_app::UNSUPPORTED_COMPOSITION
        }
        "The app did not finish. Check the DirectX version and selected data files." => {
            "The app did not finish. Check the DirectX version and selected data files."
        }
        "The guest or runtime did not confirm cleanup. Check the local preview status." => {
            "Preview cleanup was not confirmed. Check the preview status before retrying."
        }
        "The app ran, but guest shutdown was not confirmed." => {
            "The app ran, but the guest did not confirm shutdown."
        }
        "The renderer did not confirm all GPU resources were released." => {
            "The renderer did not confirm GPU resource cleanup."
        }
        "The viewer or application did not complete its shutdown checks." => {
            "The preview window or app did not confirm a clean exit."
        }
        crate::game_session::local_app::VOLUME_BUSY => crate::game_session::local_app::VOLUME_BUSY,
        crate::game_session::local_app::GRAPHICS_ALLOCATION => {
            crate::game_session::local_app::GRAPHICS_ALLOCATION
        }
        crate::game_session::local_app::GRAPHICS_TIMEOUT => {
            crate::game_session::local_app::GRAPHICS_TIMEOUT
        }
        crate::game_session::local_app::GRAPHICS_LOST => {
            crate::game_session::local_app::GRAPHICS_LOST
        }
        crate::game_session::local_app::PROBE_TIMED_OUT => {
            crate::game_session::local_app::PROBE_TIMED_OUT
        }
        crate::game_session::local_app::PROBE_STOPPED => {
            crate::game_session::local_app::PROBE_STOPPED
        }
        "The local Vulkan provider did not pass preflight." => {
            "The local Vulkan runtime failed its startup checks."
        }
        "The app did not complete on the selected Direct3D runtime. Check the API, files and time limit." => {
            "The app did not finish. Check the DirectX version, data files and preview time limit."
        }
        "The selected Direct3D modules were not confirmed in the application process." => {
            "Could not verify the selected DirectX runtime in the app."
        }
        "The application did not confirm a Vulkan swapchain on the selected device." => {
            "Could not verify the app's Vulkan swapchain on the selected GPU."
        }
        "The Vulkan driver or GPU completion check failed." => {
            "Could not verify the Vulkan driver or GPU completion."
        }
        _ => LOCAL_APP_FAILED,
    }
}

// CWA1 allows 2,048 entries including game.exe. assets::select also enforces it.
pub(crate) const LOCAL_APP_MAX_DATA: usize = crate::game_session::windows_payload::MAX_DATA_FILES;

struct PickedFile {
    path: PathBuf,
    file: std::fs::File,
    original: std::fs::Metadata,
}

impl PickedFile {
    fn directory(path: PathBuf) -> Option<Self> {
        use std::os::unix::fs::OpenOptionsExt;
        if !path.is_absolute() || path.file_name().is_none() {
            return None;
        }
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(0x2000_0000 | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NONBLOCK)
            .open(&path)
            .ok()?;
        let original = file.metadata().ok()?;
        let picked = Self {
            path,
            file,
            original,
        };
        picked.held_unchanged().then_some(picked)
    }

    fn open(path: PathBuf) -> Option<Self> {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

        if !path.is_absolute() {
            return None;
        }
        let original = path.symlink_metadata().ok()?;
        if !original.is_file() || original.nlink() != 1 {
            return None;
        }
        // Darwin O_NOFOLLOW_ANY, as for the single-use installation media.
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(0x2000_0000 | libc::O_CLOEXEC | libc::O_NONBLOCK | libc::O_NOCTTY)
            .open(&path)
            .ok()?;
        let picked = Self {
            path,
            file,
            original,
        };
        Self::matches(&picked.original, &picked.file.metadata().ok()?).then_some(picked)
    }

    fn matches(old: &std::fs::Metadata, m: &std::fs::Metadata) -> bool {
        use std::os::unix::fs::MetadataExt;
        m.dev() == old.dev()
            && m.ino() == old.ino()
            && m.mode() == old.mode()
            && m.uid() == old.uid()
            && m.gid() == old.gid()
            && m.nlink() == old.nlink()
            && (old.is_dir() || m.nlink() == 1)
            && m.len() == old.len()
            && m.created().ok() == old.created().ok()
            && m.mtime() == old.mtime()
            && m.mtime_nsec() == old.mtime_nsec()
            && m.ctime() == old.ctime()
            && m.ctime_nsec() == old.ctime_nsec()
    }

    fn held_unchanged(&self) -> bool {
        use std::os::fd::AsRawFd;
        let mut volume = std::mem::MaybeUninit::<libc::statfs>::uninit();
        // fstatfs initializes the structure only on success.
        if unsafe { libc::fstatfs(self.file.as_raw_fd(), volume.as_mut_ptr()) } != 0
            || unsafe { volume.assume_init() }.f_flags & libc::MNT_LOCAL as u32 == 0
        {
            return false;
        }
        self.file
            .metadata()
            .is_ok_and(|m| Self::matches(&self.original, &m))
    }
}

// Hold only three directory identities across confirmation. The catalog
// packer, not this picker or a manifest in the folder, decides which files fit.
pub(crate) struct SelectedHeaven {
    root: PickedFile,
    bin: PickedFile,
    data: PickedFile,
}

impl SelectedHeaven {
    fn open(path: PathBuf) -> Option<Self> {
        let root = PickedFile::directory(path)?;
        let bin = PickedFile::directory(root.path.join("bin"))?;
        let data = PickedFile::directory(root.path.join("data"))?;
        Some(Self { root, bin, data })
    }

    fn unchanged(&self) -> bool {
        [&self.root, &self.bin, &self.data].into_iter().all(|dir| {
            dir.held_unchanged()
                && PickedFile::directory(dir.path.clone())
                    .is_some_and(|now| PickedFile::matches(&dir.original, &now.original))
        })
    }
}

#[derive(Clone)]
pub(crate) enum LocalSelection {
    App(LocalMode, Arc<SelectedApp>),
    Heaven(Arc<SelectedHeaven>),
}

impl std::fmt::Debug for LocalSelection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::App(_, app) => std::fmt::Debug::fmt(app, f),
            Self::Heaven(_) => f.write_str("SelectedHeaven"),
        }
    }
}

impl LocalSelection {
    fn target(&self) -> LocalTarget {
        match self {
            Self::App(mode, _) => LocalTarget::App(*mode),
            Self::Heaven(_) => LocalTarget::Heaven,
        }
    }

    fn available(&self, view: &View) -> bool {
        match self {
            Self::App(mode, _) => view.can_pick_app(*mode),
            Self::Heaven(_) => view.can_pick_heaven(),
        }
    }

    fn start_failure(&self, error: &io::Error) -> &'static str {
        match app_start_failure(error) {
            LOCAL_APP_START if matches!(self, Self::Heaven(_)) => HEAVEN_START,
            message => message,
        }
    }

    fn prepare(
        &self,
        token: &PreviewToken,
        report: impl Fn(PackProgress),
    ) -> io::Result<crate::game_session::local_app::PreparedLocal> {
        let install = match self {
            Self::App(mode, app) => return app.prepare(*mode, token, report),
            Self::Heaven(install) => install,
        };
        let active = || !token.cancelled() && !crate::lifecycle_producers::GLOBAL.closing();
        let selected_runner = || {
            let root = crate::game_preview::library::selection().root?;
            crate::game_preview::AppRoute::Wow64.runner(&root, false)
        };
        let runner = selected_runner().ok_or_else(|| invalid(LOCAL_APP_UNAVAILABLE))?;
        if !active() || !install.unchanged() {
            return Err(invalid(HEAVEN_SELECTION));
        }
        let prepared =
            GameSession::prepare_catalog("heaven-4.0", &install.root.path, active, report)
                .map_err(|error| invalid(self.start_failure(&error)))?;
        if !active() || !install.unchanged() {
            return Err(invalid(HEAVEN_SELECTION));
        }
        if selected_runner().as_ref() != Some(&runner) {
            return Err(invalid(LOCAL_APP_UNAVAILABLE));
        }
        Ok(prepared)
    }
}

// Only the native picker creates this request. Never put paths or arguments in
// a View, action tag, diagnostic or persistent setup.
#[derive(Clone)]
pub(crate) struct SelectedApp {
    exe: Arc<PickedFile>,
    // A replay of the picker is a new decision. Never put this in AppReview.
    pub(crate) local_saves: bool,
    // Keep the EXE open, not thousands of data descriptors. Check these stamps
    // both on reopen before launch and against the packer's own descriptors.
    assets: Arc<std::collections::BTreeMap<PathBuf, std::fs::Metadata>>,
    godot_pack: Option<GodotPack>,
    argv: Vec<String>,
    generated: GodotArgs,
}

// A main-thread review draft, not an approval. Keep only the original stamps;
// retaining a PickedFile here would also keep an external volume open.
#[derive(Clone)]
pub(crate) struct AppReview {
    path: PathBuf,
    stamp: std::fs::Metadata,
    assets: Arc<std::collections::BTreeMap<PathBuf, std::fs::Metadata>>,
    godot_pack: Option<GodotPack>,
    argv: Vec<String>,
    generated: GodotArgs,
    pub(crate) mode: LocalMode,
}

impl AppReview {
    fn reopen(self) -> Option<SelectedApp> {
        let mut app = SelectedApp::open(self.path)?;
        if !PickedFile::matches(&self.stamp, &app.exe.original) {
            return None;
        }
        // The worker rechecks all data on its own descriptors before packing.
        // Do not open 2,047 files on the AppKit thread or refresh their stamps.
        app.assets = self.assets;
        app.godot_pack = self.godot_pack;
        app.argv = self.argv;
        app.generated = self.generated;
        Some(app)
    }
}

impl std::fmt::Debug for SelectedApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SelectedApp")
    }
}

// Ephemeral picker feedback, never part of a request or a View.
pub(crate) enum AppDataIssue {
    Selection,
    Outside,
    Data(crate::game_session::windows_payload::assets::Issue),
    Total,
    Scratch,
}

#[derive(Clone)]
struct GodotPack {
    name: String,
    can_request_dx12: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GodotArgs {
    Manual,
    Pack,
    PackDx12,
}

impl GodotArgs {
    fn prefix_len(self) -> usize {
        match self {
            Self::Manual => 0,
            Self::Pack => 2,     // --main-pack NAME
            Self::PackDx12 => 4, // plus --rendering-driver d3d12
        }
    }
}

// Advisory only. PCK also names unrelated audio containers. Read just the header
// from an already selected file on the review worker, never from a new path.
fn godot_data(name: &Path, picked: &PickedFile) -> Option<GodotPack> {
    use std::os::unix::fs::FileExt;
    if name.components().count() != 1
        || !name
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("pck"))
        || picked.original.len() < 88
    {
        return None;
    }
    let mut header = [0; 16];
    picked.file.read_exact_at(&mut header, 0).ok()?;
    if !matches!(
        &header[..12],
        [b'G', b'D', b'P', b'C', 1..=4, 0, 0, 0, 2..=4, 0, 0, 0]
    ) {
        return None;
    }
    Some(GodotPack {
        name: name.to_str()?.to_owned(),
        // Only offer a driver hint for a 4.3+ pack. A custom export can
        // omit the D3D12 backend, so do not infer support or select it.
        can_request_dx12: header[8] == 4 && header[12] >= 3 && header[13..] == [0, 0, 0],
    })
}

impl SelectedApp {
    fn open(path: PathBuf) -> Option<Self> {
        if !path.extension()?.eq_ignore_ascii_case("exe") {
            return None;
        }
        Some(Self {
            exe: Arc::new(PickedFile::open(path)?),
            local_saves: false,
            assets: Default::default(),
            godot_pack: None,
            argv: Vec::new(),
            generated: GodotArgs::Manual,
        })
    }

    pub(crate) fn review(&self, mode: LocalMode) -> AppReview {
        AppReview {
            path: self.exe.path.clone(),
            stamp: self.exe.original.clone(),
            assets: self.assets.clone(),
            godot_pack: self.godot_pack.clone(),
            argv: self.argv.clone(),
            generated: self.generated,
            mode,
        }
    }

    pub(crate) fn argument_text(&self) -> String {
        self.argv.join("\n")
    }

    pub(crate) fn review_arguments(&self) -> (String, Option<(String, GodotArgs)>) {
        // Restore the picker, not an editable copy of its generated switches.
        // Never infer a generated prefix from literal user arguments.
        if self.generated == GodotArgs::Manual {
            return (self.argument_text(), None);
        }
        let literal = self.argv[self.generated.prefix_len()..].join("\n");
        (literal, Some((self.argv[1].clone(), self.generated)))
    }

    fn check_review_files(&self) -> Result<(), &'static str> {
        // Data in a reopened draft already passed project::plan. Only the EXE
        // must fit by itself here; the packer checks the full plan again.
        if self.exe.original.len() > crate::game_session::windows_payload::MAX_BYTES {
            return Err(LOCAL_APP_SIZE);
        }
        if !self.exe.held_unchanged() {
            return Err(LOCAL_APP_SELECTION);
        }
        Ok(())
    }

    pub(crate) fn exe(&self) -> &Path {
        &self.exe.path
    }

    pub(crate) fn assets(&self) -> impl ExactSizeIterator<Item = &PathBuf> {
        self.assets.keys()
    }

    pub(crate) fn clear_assets(&mut self) {
        self.assets = Default::default();
        self.godot_pack = None;
        self.argv.drain(..self.generated.prefix_len());
        self.generated = GodotArgs::Manual;
    }

    pub(crate) fn godot_pack(&self, text: &str) -> Option<&str> {
        if text
            .lines()
            .take_while(|s| !matches!(*s, "--" | "++"))
            .any(|arg| arg == "--main-pack" || arg.starts_with("--main-pack="))
        {
            return None;
        }
        self.godot_pack.as_ref().map(|pack| pack.name.as_str())
    }

    pub(crate) fn godot_dx12_available(&self, text: &str) -> bool {
        self.godot_pack
            .as_ref()
            .is_some_and(|pack| pack.can_request_dx12)
            && self.godot_pack(text).is_some()
            && !text
                .lines()
                .take_while(|s| !matches!(*s, "--" | "++"))
                .any(|arg| {
                    let key = arg.split_once('=').map_or(arg, |(k, _)| k);
                    matches!(
                        key,
                        "--rendering-driver" | "--display-driver" | "--headless"
                    ) || matches!(
                        arg,
                        "gl_compatibility" | "--rendering-method=gl_compatibility"
                    )
                })
    }

    pub(crate) fn total_bytes(&self) -> u64 {
        self.assets
            .values()
            .fold(self.exe.original.len(), |total, m| {
                total.saturating_add(m.len())
            })
    }

    #[allow(dead_code)] // Preserve the path-free result for callers outside the approval dialog.
    pub(crate) fn add_assets_while(
        &mut self,
        paths: Vec<PathBuf>,
        folders: Vec<PathBuf>,
        active: impl Fn() -> bool,
    ) -> Result<(), &'static str> {
        self.review_assets_while(paths, folders, active)
            .map_err(|issue| match issue {
                AppDataIssue::Selection => LOCAL_APP_SELECTION,
                AppDataIssue::Total | AppDataIssue::Scratch => LOCAL_APP_SIZE,
                _ => LOCAL_APP_DATA,
            })
    }

    pub(crate) fn review_assets_while(
        &mut self,
        paths: Vec<PathBuf>,
        folders: Vec<PathBuf>,
        active: impl Fn() -> bool,
    ) -> Result<(), AppDataIssue> {
        use crate::game_session::windows_payload::{
            allowed_asset_mode,
            assets::{self, Issue},
            project,
        };
        use AppDataIssue::{Data, Outside, Selection};
        use std::os::unix::fs::MetadataExt;
        let root = self.exe.path.parent().ok_or(Selection)?;
        let remaining = LOCAL_APP_MAX_DATA.saturating_sub(self.assets.len());
        if !active() {
            return Err(Data(Issue::Access));
        }
        if !(1..=remaining).contains(&paths.len().saturating_add(folders.len())) {
            return Err(Data(Issue::Limit));
        }
        let relative = |path: PathBuf| {
            let name = path.strip_prefix(root).map_err(|_| Outside)?;
            if name.as_os_str().is_empty() || root.join(name).as_os_str() != path.as_os_str() {
                return Err(Outside);
            }
            Ok(name.to_owned())
        };
        let mut files = self.assets.keys().cloned().collect::<Vec<_>>();
        for path in paths {
            files.push(relative(path)?);
        }
        let dirs = folders
            .into_iter()
            .map(relative)
            .collect::<Result<Vec<_>, _>>()?;
        let selected =
            assets::select_checked(self.exe(), files, &dirs, LOCAL_APP_MAX_DATA, &active)
                .map_err(|error| Data(error.issue))?;
        // Commit only a complete batch. Never refresh an earlier selection's stamp.
        let mut batch = std::collections::BTreeMap::new();
        let mut packs = Vec::new();
        for name in &selected.files {
            if !active() {
                return Err(Selection);
            }
            let picked = PickedFile::open(root.join(name)).ok_or(Data(Issue::Access))?;
            if !allowed_asset_mode(name, picked.original.mode()) {
                return Err(Data(Issue::blocked(name)));
            }
            if packs.len() < 2 {
                packs.extend(godot_data(name, &picked));
            }
            if !selected.matches(name, &picked.original) || !picked.held_unchanged() {
                return Err(Data(Issue::Changed));
            }
            if let Some(old) = self.assets.get(name) {
                if !PickedFile::matches(old, &picked.original) {
                    return Err(Selection);
                }
                continue;
            }
            batch.insert(name.clone(), picked.original);
        }
        let sizes = self
            .assets
            .iter()
            .chain(&batch)
            .map(|(name, meta)| (name.as_path(), meta.len()));
        project::plan(
            std::iter::once((Path::new("game.exe"), self.exe.original.len())).chain(sizes),
        )
        .map_err(|e| match e.to_string().as_str() {
            project::TOO_MANY => AppDataIssue::Scratch,
            _ => AppDataIssue::Total,
        })?;
        Arc::make_mut(&mut self.assets).append(&mut batch);
        self.godot_pack = if packs.len() == 1 { packs.pop() } else { None };
        Ok(())
    }

    pub(crate) fn approve_arguments(
        &mut self,
        text: &str,
        choice: GodotArgs,
        mode: LocalMode,
    ) -> Result<(), &'static str> {
        if choice == GodotArgs::Manual {
            return self.set_arguments(text);
        }
        let name = self
            .godot_pack(text)
            .filter(|_| !mode.x86)
            .ok_or(LOCAL_APP_PACK)?;
        let driver = if choice == GodotArgs::PackDx12 {
            if !mode.dx12 || !self.godot_dx12_available(text) {
                return Err(LOCAL_APP_GODOT_DX12);
            }
            "--rendering-driver\nd3d12\n"
        } else {
            ""
        };
        self.set_arguments(&format!("--main-pack\n{name}\n{driver}{text}"))?;
        self.generated = choice;
        Ok(())
    }

    pub(crate) fn set_arguments(&mut self, text: &str) -> Result<(), &'static str> {
        let mut argv = Vec::new();
        let mut bytes = 0;
        // A final newline terminates the last argument. No trimming, quoting,
        // expansion or whitespace splitting; reject ambiguous empty records.
        for line in text.lines() {
            bytes += line.len() + 1;
            if argv.len() == 64
                || bytes > 8192
                || !(1..=512).contains(&line.len())
                || !line.bytes().all(|b| (32..=126).contains(&b))
            {
                return Err(LOCAL_APP_ARGS);
            }
            argv.push(line.to_owned());
        }
        self.argv = argv;
        self.generated = GodotArgs::Manual;
        Ok(())
    }

    // CWA1 names the selected executable game.exe regardless of its Mac name.
    fn matches_source(&self, name: &Path, meta: &std::fs::Metadata) -> bool {
        if name == Path::new("game.exe") {
            PickedFile::matches(&self.exe.original, meta) && self.exe.held_unchanged()
        } else {
            self.assets
                .get(name)
                .is_some_and(|old| PickedFile::matches(old, meta))
        }
    }

    fn prepare(
        &self,
        mode: LocalMode,
        token: &PreviewToken,
        report: impl Fn(PackProgress),
    ) -> io::Result<crate::game_session::local_app::PreparedLocal> {
        let active = || !token.cancelled() && !crate::lifecycle_producers::GLOBAL.closing();
        if !active() || !mode.installed() {
            return Err(invalid(LOCAL_APP_UNAVAILABLE));
        }
        if !self.unchanged_while(active) || !active() {
            return Err(invalid(LOCAL_APP_SELECTION));
        }
        let assets: Vec<_> = self.assets.keys().cloned().collect();
        let prepared = GameSession::prepare_local_mode(
            mode.dx12,
            mode.continuous,
            mode.x86,
            &self.exe.path,
            &assets,
            &self.argv,
            |name, meta| self.matches_source(name, meta),
            active,
            report,
        );
        let prepared = if self.local_saves {
            prepared.and_then(|app| app.with_local_saves())
        } else {
            prepared
        };
        prepared.map_err(|error| invalid(app_start_failure(&error)))
    }

    fn unchanged_while(&self, active: impl Fn() -> bool) -> bool {
        let Some(root) = self.exe.path.parent() else {
            return false;
        };
        self.exe
            .path
            .symlink_metadata()
            .is_ok_and(|m| self.matches_source(Path::new("game.exe"), &m))
            && self.assets.iter().all(|(name, old)| {
                active()
                    && PickedFile::open(root.join(name)).is_some_and(|file| {
                        PickedFile::matches(old, &file.original) && file.held_unchanged()
                    })
            })
    }
}

pub(crate) fn choose_heaven(
    path: PathBuf,
    confirm: impl FnOnce(&Path) -> bool,
) -> Result<(), String> {
    let available =
        || !crate::lifecycle_producers::GLOBAL.closing() && snapshot().can_pick_heaven();
    if objc2_foundation::MainThreadMarker::new().is_none() || !available() {
        return Ok(());
    }
    let install = SelectedHeaven::open(path).ok_or(HEAVEN_SELECTION)?;
    if !confirm(&install.root.path) || !available() {
        return Ok(());
    }
    request(Request::LocalApp(
        LocalSelection::Heaven(Arc::new(install)),
        PreviewToken::preparing(),
    ))
}

pub(crate) fn x86_data_allowed<'a>(total: u64, mut assets: impl Iterator<Item = &'a Path>) -> bool {
    total <= crate::game_session::windows_payload::MAX_BYTES
        && !assets.any(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))
        })
}

pub(crate) fn choose_local_app(
    previous: Option<AppReview>,
    choose: impl FnOnce() -> Option<PathBuf>,
    confirm: impl FnOnce(
        &mut SelectedApp,
        crate::game_session::windows_payload::ImportHints,
    ) -> Option<LocalMode>,
) -> Result<(), String> {
    if objc2_foundation::MainThreadMarker::new().is_none()
        || crate::lifecycle_producers::GLOBAL.closing()
    {
        return Ok(());
    }
    let mut app = if let Some(review) = previous {
        review.reopen().ok_or(LOCAL_APP_SELECTION)?
    } else {
        let Some(path) = choose() else { return Ok(()) };
        SelectedApp::open(path).ok_or(LOCAL_APP_SELECTION)?
    };
    app.check_review_files()?;
    let hint = crate::game_session::windows_payload::inspect_imports(&app.exe.file)
        .map_err(|_| LOCAL_APP_BAD_PE)?;
    if hint.x86 && !snapshot().can_pick_app(LocalMode::X86) {
        return Err(LOCAL_APP_X86_UNAVAILABLE.into());
    }
    let Some(mode) = confirm(&mut app, hint) else {
        return Ok(());
    };
    if mode.x86 != hint.x86 {
        return Err(LOCAL_APP_UNAVAILABLE.into());
    }
    if mode.x86 && !x86_data_allowed(app.total_bytes(), app.assets().map(PathBuf::as_path)) {
        return Err(LOCAL_APP_X86_DATA.into());
    }
    if crate::lifecycle_producers::GLOBAL.closing() || !snapshot().can_pick_app(mode) {
        return Ok(());
    }
    request(Request::LocalApp(
        LocalSelection::App(mode, Arc::new(app)),
        PreviewToken::preparing(),
    ))
}

#[cfg(test)]
#[test]
fn local_app_review_rejects_whole_batches_and_keeps_previous_stamps() {
    use crate::game_session::windows_payload::assets::Issue;
    use std::fs;
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
    fs::create_dir_all(&scratch).unwrap();
    let temp = tempfile::tempdir_in(scratch).unwrap();
    let root = temp.path().canonicalize().unwrap();
    let dir = root.join("maps");
    let first = root.join("base.dat");
    let next = dir.join("level.dat");
    let exe = root.join("demo.exe");
    fs::create_dir(&dir).unwrap();
    for file in [&exe, &first, &next, &dir.join("plugin.dll")] {
        fs::write(file, b"test").unwrap();
    }
    let mut app = SelectedApp::open(exe).unwrap();
    app.add_assets_while(vec![first.clone()], vec![], || true)
        .unwrap();
    assert!(matches!(
        app.review_assets_while(vec![], vec![dir.clone()], || true),
        Err(AppDataIssue::Data(Issue::Blocked(name))) if name == "maps/plugin.dll"
    ));
    assert_eq!(app.assets().len(), 1);
    assert_eq!(
        app.add_assets_while(vec![], vec![dir], || true),
        Err(LOCAL_APP_DATA)
    );
    let mut candidate = app.clone();
    assert!(
        candidate
            .review_assets_while(vec![next.clone()], vec![], || true)
            .is_ok()
    );
    let previous = std::mem::replace(&mut app, candidate);
    assert_eq!(app.assets().len(), 2);
    fs::write(first, b"changed").unwrap();
    app = previous;
    assert_eq!(app.assets().len(), 1);
    assert!(!app.unchanged_while(|| true));
    assert!(matches!(
        app.review_assets_while(vec![next], vec![], || true),
        Err(AppDataIssue::Selection)
    ));
}

#[cfg(test)]
#[test]
fn local_app_requires_an_installed_kit_and_keeps_failed_selections_private() {
    let mut view = View::default();
    let dx12 = LocalMode {
        x86: false,
        dx12: true,
        continuous: false,
    };
    let dx11 = LocalMode {
        dx12: false,
        ..dx12
    };
    assert!(!view.can_pick_app(dx11) && !view.can_pick_app(dx12));
    view.set_local_modes(
        true,
        LocalModes {
            preview: true,
            session: false,
        },
    );
    assert!(!view.can_pick_app(dx11) && view.can_pick_app(dx12));
    view.local_run = Some((
        LocalTarget::App(dx12),
        LocalPhase::Preparing(PreviewToken::preparing(), None),
    ));
    assert!(!view.can_pick_app(dx12) && view.preview_busy());
    assert_eq!(
        view.summary(true)["local_dx12_preview"]["state"],
        "preparing"
    );
    assert_eq!(view.summary(true)["working"], true);
    view.local_run = None;
    view.scene12 = Some(Preview::Active);
    assert!(!view.can_pick_app(dx12));
    view.scene12 = Some(Preview::Ready);
    view.begin_local(LocalTarget::App(dx12), Arc::default());
    assert!(view.preview_busy());
    assert_eq!(view.summary(true)["local_dx12_preview"]["state"], "active");
    assert!(view.summary(true).get("local_dx11_preview").is_none());
    assert!(view.summary(false).get("local_dx12_preview").is_none());
    view.error = Some("machine failure".into());
    view.finish_preview(Err(io::Error::other("/private/selection.exe")));
    assert_eq!(view.local_app_error.as_deref(), Some(LOCAL_APP_FAILED));
    assert_eq!(view.error.as_deref(), Some("machine failure"));
    assert!(!view.summary(true).to_string().contains("selection.exe"));
    assert!(!view.can_pick_app(dx11) && view.can_pick_app(dx12));
    view.update_app_library(
        &crate::game_preview::library::Selection {
            root: None,
            selected: true,
        },
        true,
    );
    assert!(view.local_app_error.is_none());
}

pub(crate) fn start_with_diagnostics_iso(
    entry: Entry,
    path: &Path,
    pin: Option<&'static str>,
) -> Result<(), String> {
    let media = worker::SelectedMedia::open_windows_diagnostics(path, &entry, pin)
        .map_err(|e| e.to_string())?;
    request(Request::StartMedia(entry, media))
}

pub(crate) fn start_with_data_iso(entry: Entry, path: &Path) -> Result<(), String> {
    let iso = worker::SelectedMedia::open(path, None).map_err(|e| e.to_string())?;
    request(Request::StartMedia(entry, iso))
}

pub(crate) fn start_with_installer_once(
    entry: Entry,
    path: &Path,
    confirm: impl FnOnce() -> bool,
) -> Result<(), String> {
    // Pin both choices before displaying the destructive-action confirmation.
    // A cancelled dialog drops the file without creating a queued request.
    let media = worker::SelectedMedia::open(path, Some(&entry)).map_err(|e| e.to_string())?;
    if !confirm() {
        return Ok(());
    }
    request(Request::StartMedia(entry, media))
}

pub(crate) fn request(request: Request) -> Result<(), String> {
    enqueue(Message::Action(request))
}

pub(crate) fn app_library(command: AppLibrary) -> Result<(), String> {
    if objc2_foundation::MainThreadMarker::new().is_none()
        || crate::lifecycle_producers::GLOBAL.closing()
        || !snapshot().can_change_app_library()
    {
        return Ok(());
    }
    enqueue(Message::AppLibrary(command))
}

pub(crate) fn stop_local(token: Arc<PreviewToken>) -> Result<(), String> {
    if token.cancel_preparation() {
        return Ok(());
    }
    enqueue(Message::StopLocal(token))
}

fn enqueue(message: Message) -> Result<(), String> {
    let Some(Ok(service)) = SERVICE.get() else {
        return Err("Virtual machine manager is unavailable.".into());
    };
    service
        .sender
        .try_send(message)
        .map_err(|_| "Virtual machine manager is busy. Try again.".into())
}

pub(crate) fn shutdown() {
    if let Some(Ok(service)) = SERVICE.get() {
        service.exit();
    }
}

fn trash(path: &Path) -> io::Result<()> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    // Never fall back to permanent deletion if this volume has no Trash.
    objc2::rc::autoreleasepool(|_| unsafe {
        let url = NSURL::fileURLWithPath_isDirectory(
            &NSString::from_str(
                path.to_str()
                    .ok_or_else(|| invalid("Invalid machine folder."))?,
            ),
            true,
        );
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, None)
            .map_err(|_| invalid("Cannot move this machine to the Trash. No files were deleted."))
    })
}

// FVPROV1 110839 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiZWRhMmQwMjMwYTkwMDg1YjM5YWRlMWRkZDMxZWIyOWYxZjkzYjljYjdjOGYwYjVjNjFjYTc0MjNiZTU5ZmM1OCIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2Uvc3JjL21hY2hpbmVzL21vZC5ycyJ9LCJzaWduYXR1cmVzIjpbeyJrZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwicHVibGljX2tleV9oZXgiOiJhZGIzZTE3Y2QxMmY5NTZkMDA3MGUxNjYzZjUzMTUzN2ZjZWRmNzMwOGQwMTY1OGZlYTQ1NmZlZWE4ZjdmYmM1Iiwic2lnbmF0dXJlX2hleCI6ImI4YjRhOGFkYjczNzk1M2Y0MGY4ODljNTFmMzcyNDgyODZhODU1MTUwNTdkOTY1OWNjM2ZlZWZiMmMxMzQ4OTg2ODE5YzBjMGRhNzEwYjk5Y2ZkMTE5NGY1YTIyM2RmNTg5YWExMmFiNThlMTM0NWVjMTk2MDcxYjNjOTRjYTBiIn1dfV0= FVPROV1-END
