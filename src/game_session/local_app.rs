//! Explicit owner-selected Windows payloads in disposable Linux guests.
//! Only the launcher receives a read-only descriptor. Never forward a path,
//! an environment, application arguments or a path-bearing log over control IPC.
use super::{BAD, Game, GameSession, PreviewLease, fte, windows_payload};
use crate::game_preview::AppRoute as Route;
use std::fs::File;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{ChildStdout, Command, Stdio};

#[path = "saves.rs"]
pub(super) mod saves;
#[allow(unused_imports)] // Panel and CLI map these without exposing filenames.
pub(crate) use saves::{
    EMPTY as SAVES_EMPTY, NOT_SAVED as SAVES_FAILED, UNAVAILABLE as SAVES_UNAVAILABLE,
    UNREADABLE as SAVES_UNREADABLE,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct Stats {
    pub(crate) dx12: bool,
    pub(crate) continuous: bool,
    pub(crate) local_saves: bool,
    pub(crate) gpu_frames: u64,
    pub(crate) presented_frames: u64,
    pub(crate) pointer_protocols_advertised: bool,
    pub(crate) primitive_restart_warnings: u64,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub(crate) shared: Option<SharedFrames>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) playback: Option<Playback>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) rx_to_presented: Option<Presentation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) observed_cadence: Option<super::cadence::Rate>,
}

// Slot traffic counts payloads, not presentations or copies avoided.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct SharedFrames {
    frame_contexts: u64,
    shared_frames: u64,
    shared_frame_bytes: u64,
}

impl SharedFrames {
    fn read(end: &serde_json::Value, unique: u64) -> io::Result<Option<Self>> {
        if ["frame_contexts", "shared_frames", "shared_frame_bytes"]
            .iter()
            .all(|key| end.get(*key).is_none())
        {
            return Ok(None);
        }
        let field = |key: &str| end[key].as_u64().ok_or_else(invalid);
        let frame_contexts = field("frame_contexts")?;
        let shared_frames = field("shared_frames")?;
        let shared_frame_bytes = field("shared_frame_bytes")?;
        let surfaces = end["presentation"]["surface_frames"]
            .as_u64()
            .ok_or_else(invalid)?;
        // Match receipt.m: bound the full slot count before excluding the header.
        const SLOT_BYTES: u64 = 9 << 20;
        if frame_contexts != 1
            || surfaces == u64::MAX
            || unique > surfaces
            || shared_frames > surfaces
            || shared_frames > u64::MAX / SLOT_BYTES
        {
            return Err(invalid());
        }
        let low = shared_frames.checked_mul(16 << 10).ok_or_else(invalid)?;
        let high = shared_frames
            .checked_mul(SLOT_BYTES - 16)
            .ok_or_else(invalid)?;
        if !(low..=high).contains(&shared_frame_bytes) {
            return Err(invalid());
        }
        Ok(Some(Self {
            frame_contexts,
            shared_frames,
            shared_frame_bytes,
        }))
    }
}

// Viewer rx and Core Animation presentedTime share the host clock. This
// interval excludes input, guest rendering and any work before frame receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct Presentation {
    pub(crate) samples: u64,
    pub(crate) truncated: bool,
    pub(crate) p50_ns: u64,
    pub(crate) p95_ns: u64,
    pub(crate) p99_ns: u64,
}

fn observed_cadence(video: &serde_json::Value, unique: u64) -> Option<super::cadence::Rate> {
    if video["rx_to_presented_samples"] != unique || video["rx_to_presented_truncated"] != false {
        return None;
    }
    super::cadence::Rate::from_intervals(
        unique,
        cocoa_way_core::cadence::Intervals {
            span: video["cadence_span_ns"].as_u64()?,
            p50: video["cadence_p50_ns"].as_u64()?,
            p95: video["cadence_p95_ns"].as_u64()?,
            p99: video["cadence_p99_ns"].as_u64()?,
            longest: video["cadence_longest_ns"].as_u64()?,
            slow_1: video["cadence_slow_1_ns"].as_u64()?,
            slow_01: video["cadence_slow_01_ns"].as_u64()?,
        },
    )
}

impl Presentation {
    fn read(video: &serde_json::Value, unique: u64) -> Option<Self> {
        let samples = video["rx_to_presented_samples"].as_u64()?;
        let truncated = video["rx_to_presented_truncated"].as_bool()?;
        let p50_ns = video["rx_to_presented_p50_ns"].as_u64()?;
        let p95_ns = video["rx_to_presented_p95_ns"].as_u64()?;
        let p99_ns = video["rx_to_presented_p99_ns"].as_u64()?;
        (samples > 0
            && samples == unique.min(65_536)
            && truncated == (unique > samples)
            && p50_ns <= p95_ns
            && p95_ns <= p99_ns)
            .then_some(Self {
                samples,
                truncated,
                p50_ns,
                p95_ns,
                p99_ns,
            })
    }
}

// Device buffer returns are not playback timestamps or proof of audibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Playback {
    pub(crate) streams: u64,
    pub(crate) packets: u64,
    #[serde(alias = "accepted")]
    pub(crate) queued_frames: u64,
    #[serde(alias = "completed")]
    pub(crate) callback_frames: u64,
    #[serde(alias = "busy")]
    pub(crate) busy_frames: u64,
    #[serde(alias = "rejected")]
    pub(crate) rejected_packets: u64,
    #[serde(alias = "lost")]
    pub(crate) guest_drops: u64,
    pub(crate) unavailable: u8,
    #[serde(alias = "io")]
    pub(crate) transport_error: u8,
}

impl Playback {
    fn read(value: &serde_json::Value) -> Option<Self> {
        let p: Self = serde_json::from_value(value.clone()).ok()?;
        let received = p.queued_frames.checked_add(p.busy_frames)?;
        (p.unavailable <= 1
            && p.transport_error <= 1
            && p.streams <= p.packets
            && (p.streams == 0) == (p.packets == 0)
            && p.callback_frames <= p.queued_frames
            && received <= p.packets.checked_mul(480)?
            && (p.unavailable == 1 || received >= p.packets))
            .then_some(p)
    }
}

#[derive(Debug)]
pub(crate) struct Stopped(pub(crate) i32);

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Local application stopped (status {}).", self.0)
    }
}

impl std::error::Error for Stopped {}

pub(crate) const VOLUME_BUSY: &str = "Disk use grew by at least 16 MiB during startup checks. Pause other writes to this volume and retry.";
pub(crate) const PROBE_TIMED_OUT: &str =
    "The Vulkan startup check timed out. Retry when the Mac is less busy.";
pub(crate) const PROBE_STOPPED: &str =
    "The startup check stopped at a resource limit or lost its host connection.";

pub(crate) const LOADER_EXIT: &str =
    "The app exited before graphics startup (code 53). Check for missing Windows dependencies.";
pub(crate) const EARLY_EXIT: &str = "The app exited before the selected DirectX path was detected. Check the graphics mode and data files.";
pub(crate) const RUNTIME_EXIT: &str = "The app stopped with an error after loading the graphics runtime. Check its launch options and required files.";
pub(crate) const UNSUPPORTED_COMPOSITION: &str = "This app requested a DirectComposition swap chain that this graphics runtime cannot display. Try another graphics mode.";

fn swapchain_hint(end: &serde_json::Value) -> &'static str {
    if end["window_log_verified"] == true && end["cw_app_failure"] == "composition" {
        UNSUPPORTED_COMPOSITION
    } else {
        "The application did not confirm a Vulkan swapchain on the selected device."
    }
}

fn app_exit_hint(end: &serde_json::Value) -> &'static str {
    match end["cw_app_failure"].as_str() {
        Some("early53") => LOADER_EXIT,
        Some("early") => EARLY_EXIT,
        Some("runtime") => RUNTIME_EXIT,
        _ => "The app did not finish. Check the DirectX version and selected data files.",
    }
}

fn check_session_space(end: &serde_json::Value) -> io::Result<()> {
    let field = |k: &str| end[k].as_u64().ok_or_else(invalid);
    let start = field("volume_free_start_bytes")?;
    let low = field("volume_free_min_bytes")?;
    if start.checked_sub(low) != Some(field("whole_volume_growth_peak")?) {
        return Err(invalid());
    }
    if !storage_available(start, 0) || low <= RUNTIME_FLOOR {
        return Err(io::Error::other(SPACE_REQUIRED));
    }
    Ok(())
}

fn preflight_failure(end: &serde_json::Value) -> &'static str {
    // The supervisor measures volume-wide growth, not just the guest's writes.
    match end["provider_status"].as_u64() {
        Some(124) => PROBE_TIMED_OUT,
        Some(125)
            if end.get("volume_free_min_bytes").is_none()
                && end["whole_volume_growth_peak"]
                    .as_u64()
                    .is_some_and(|b| b >= 16 << 20) =>
        {
            VOLUME_BUSY
        }
        Some(125) => PROBE_STOPPED,
        _ => "The local Vulkan provider did not pass preflight.",
    }
}

fn invalid() -> io::Error {
    io::Error::other(BAD)
}

const RUNTIME_FLOOR: u64 = crate::game_preview::RUNTIME_RESERVE_GIB << 30;
const PACKAGE_RESERVE: u64 = (513 << 20) + 72;

// Discovery is advisory. Recheck on the actual staging directory under lease.
pub(crate) fn launch_storage(folder: &Path) -> io::Result<()> {
    storage(folder, PACKAGE_RESERVE)
}

fn storage_available(free: u64, remaining: u64) -> bool {
    free.saturating_sub(remaining) > RUNTIME_FLOOR + (120 << 20)
}

pub(super) fn storage(folder: &Path, remaining: u64) -> io::Result<()> {
    if !storage_available(volume_space(folder)?, remaining) {
        return Err(io::Error::new(io::ErrorKind::StorageFull, SPACE_REQUIRED));
    }
    Ok(())
}

pub(crate) const INVALID_VOLUME: &str =
    "Use local APFS storage in your home folder or on an external drive.";

#[cfg(target_os = "macos")]
fn volume_space(folder: &Path) -> io::Result<u64> {
    use std::os::fd::AsRawFd;
    let file = File::open(folder)?;
    let mut fs = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: fstatfs fills the output on success; file owns the descriptor.
    if unsafe { libc::fstatfs(file.as_raw_fd(), fs.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let fs = unsafe { fs.assume_init() };
    let free = (fs.f_bavail as u64).saturating_mul(fs.f_bsize as u64);
    let local_home = file.metadata()?.dev() == std::fs::metadata("/Users")?.dev();
    if !crate::game_preview::library::valid_path(folder)
        || std::fs::canonicalize(folder)? != folder
        || local_home != folder.starts_with("/Users")
        || fs.f_flags & libc::MNT_LOCAL as u32 == 0
        || fs.f_flags & (libc::MNT_NOEXEC | libc::MNT_RDONLY) as u32 != 0
        || !fs
            .f_fstypename
            .starts_with(&b"apfs\0".map(|b| b as libc::c_char))
    {
        return Err(io::Error::new(io::ErrorKind::Unsupported, INVALID_VOLUME));
    }
    Ok(free)
}

#[cfg(not(target_os = "macos"))]
fn volume_space(_: &Path) -> io::Result<u64> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Requires an Apple silicon Mac.",
    ))
}

// The panel commits its launch token only after packaging and both kit
// checks. Dropping this value closes the anonymous input and the lease.
pub(crate) struct PreparedLocal {
    lease: PreviewLease,
    runtime: super::library::Lease,
    dx12: bool,
    route: Route,
    command: Command,
    input: Stdio,
    package: windows_payload::Package,
}

impl PreparedLocal {
    // Only the current review may opt in. No setting, catalog entry or
    // remembered selection can turn a temporary launch into a saved one.
    pub(crate) fn with_local_saves(mut self) -> io::Result<Self> {
        let key = self
            .package
            .save_key
            .ok_or_else(|| io::Error::other(saves::UNAVAILABLE))?;
        let root = &mut self.runtime.root;
        if root.saves.is_some()
            || !matches!(self.route, Route::Session | Route::X86)
            || !crate::game_preview::library::local_saves_available(
                &root.path,
                self.dx12,
                self.route == Route::X86,
            )
        {
            return Err(io::Error::other(saves::UNAVAILABLE));
        }
        let ready = self
            .command
            .get_current_dir()
            .and_then(Path::parent)
            .ok_or_else(invalid)?;
        storage(ready, 3 * saves::DEVICE_SIZE)?;
        let transfer = saves::Transfer::prepare(&root.path, ready, key)
            .map_err(|_| io::Error::other(saves::UNREADABLE))?;
        self.command.arg("--local-saves-v1").arg(transfer.nonce());
        root.saves = Some(transfer);
        Ok(self)
    }

    pub(crate) fn start(self, panel_stages: bool) -> io::Result<(GameSession, ChildStdout)> {
        let (mut session, stream) = GameSession::spawn_leased(
            self.lease,
            Game::LocalApp(self.dx12),
            false,
            self.command,
            self.input,
            Some(self.package),
            panel_stages,
        )?;
        session.local = Some((self.route, self.runtime));
        Ok((session, stream))
    }
}

impl GameSession {
    #[allow(dead_code)] // The foreground CLI has no panel cancellation token.
    pub(crate) fn start_local_mode(
        dx12: bool,
        continuous: bool,
        exe: &Path,
        assets: &[PathBuf],
        argv: &[String],
        selected: impl Fn(&Path, &std::fs::Metadata) -> bool,
    ) -> io::Result<(Self, ChildStdout)> {
        let x86 = windows_payload::is_x86_exe(exe)?;
        Self::prepare_local_mode(
            dx12,
            continuous,
            x86,
            exe,
            assets,
            argv,
            selected,
            || true,
            |_| {},
        )?
        .start(false)
    }

    #[allow(dead_code)] // Explicit foreground CLI option, never a remembered default.
    pub(crate) fn start_local_mode_with_saves(
        dx12: bool,
        continuous: bool,
        exe: &Path,
        assets: &[PathBuf],
        argv: &[String],
        selected: impl Fn(&Path, &std::fs::Metadata) -> bool,
    ) -> io::Result<(Self, ChildStdout)> {
        let x86 = windows_payload::is_x86_exe(exe)?;
        Self::prepare_local_mode(
            dx12,
            continuous,
            x86,
            exe,
            assets,
            argv,
            selected,
            || true,
            |_| {},
        )?
        .with_local_saves()?
        .start(false)
    }

    pub(crate) fn prepare_local_mode(
        dx12: bool,
        continuous: bool,
        x86: bool,
        exe: &Path,
        assets: &[PathBuf],
        argv: &[String],
        selected: impl Fn(&Path, &std::fs::Metadata) -> bool,
        active: impl Fn() -> bool,
        report: impl Fn(windows_payload::PackProgress),
    ) -> io::Result<PreparedLocal> {
        let route = if x86 {
            if dx12 || !continuous {
                return Err(io::Error::other(
                    "32-bit EXEs require app-run --session dx11.",
                ));
            }
            Route::X86
        } else if continuous {
            Route::Session
        } else {
            Route::Preview
        };
        Self::prepare_package(dx12, route, &active, |root| {
            windows_payload::pack(
                root, dx12, x86, exe, assets, argv, selected, &active, report,
            )
        })
    }

    pub(crate) fn prepare_catalog(
        key: &str,
        install: &Path,
        active: impl Fn() -> bool,
        report: impl Fn(windows_payload::PackProgress),
    ) -> io::Result<PreparedLocal> {
        let book = match key {
            "heaven-4.0" => include_str!("../../native/guest/proton/catalog/heaven-4.0.json"),
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Unknown application catalog entry.",
                ));
            }
        };
        // The interactive Basic scene needs its resource root and project
        // bootstrap. No scoring, automation or edition-specific options.
        let argv = [
            "-project_name",
            "Heaven",
            "-data_path",
            "../",
            "-engine_config",
            "../data/heaven_4.0.cfg",
            "-system_script",
            "heaven/unigine.cpp",
            "-sound_app",
            "openal",
            "-extern_define",
            "RELEASE,QUALITY_HIGH,TESSELLATION_DISABLED",
            "-video_app",
            "direct3d11",
            "-video_mode",
            "-1",
            "-video_width",
            "1920",
            "-video_height",
            "1080",
            "-video_fullscreen",
            "1",
            "-video_multisample",
            "1",
        ]
        .map(String::from);
        Self::prepare_package(false, Route::Wow64, &active, |root| {
            windows_payload::pack_catalog(root, install, book, &argv, &active, report)
        })
    }

    fn prepare_package(
        dx12: bool,
        route: Route,
        active: &impl Fn() -> bool,
        pack: impl FnOnce(&Path) -> Result<windows_payload::Package, String>,
    ) -> io::Result<PreparedLocal> {
        let bin = std::env::current_exe()?;
        let dir = bin.parent().ok_or_else(invalid)?;
        let lease = PreviewLease::acquire(dir)?;
        let runtime = super::library::Lease::acquire(dir)?;
        let discover = |api| route.runner(&runtime.root.path, api);
        let runner = discover(dx12)
            .ok_or_else(|| io::Error::other(if route == Route::X86 {
                "Missing or invalid 32-bit DX11 runtime. Select a matching library built with --include-wow64."
            } else {
                "Missing or invalid local Proton preview runtime."
            }))?;
        let kit = runner.parent().ok_or_else(invalid)?;
        let root = kit.parent().ok_or_else(invalid)?;
        launch_storage(root)?;
        let package = pack(root).map_err(io::Error::other)?;
        if !active() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        storage(root, 0)?;
        if package.input.metadata()?.len() != package.bytes
            || discover(dx12).as_ref() != Some(&runner)
        {
            return Err(io::Error::other(
                "The local preview runtime or selection changed.",
            ));
        }
        let mut command = Command::new(&runner);
        command
            .current_dir(kit)
            .args(["run", "--interactive", &package.sha256]);
        let input = Stdio::from(package.controller_input()?);
        Ok(PreparedLocal {
            lease,
            runtime,
            dx12,
            route,
            command,
            input,
            package,
        })
    }

    // Available to the one-shot foreground CLI for signal forwarding only.
    #[allow(dead_code)]
    pub(crate) fn local_pid(&self) -> Option<libc::pid_t> {
        matches!(self.game, Game::LocalApp(_)).then(|| self.child.id() as libc::pid_t)
    }

    // Only the owning panel may stop an active local child. Let the existing
    // receipt reader drive wait() and keep the lease until cleanup completes.
    pub(crate) fn cancel_local(&mut self) -> io::Result<()> {
        if !matches!(self.game, Game::LocalApp(_)) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, BAD));
        }
        // No other thread reaps this child, so its pid cannot be reassigned.
        if self.child.try_wait()?.is_none()
            && unsafe { libc::kill(self.child.id() as libc::pid_t, libc::SIGTERM) } < 0
        {
            let error = io::Error::last_os_error();
            if self.child.try_wait()?.is_none() {
                return Err(error);
            }
        }
        // A panel stop can race a clean exit whose receipt is still queued.
        // Keep validating that receipt, but revoke permission to publish.
        if let Some((_, library)) = &mut self.local
            && let Some(transfer) = &mut library.root.saves
        {
            transfer.revoke();
        }
        Ok(())
    }
}

pub(crate) const GRAPHICS_ALLOCATION: &str =
    "A graphics memory request was rejected. Try lower texture quality or a smaller scene.";
pub(crate) const GRAPHICS_TIMEOUT: &str =
    "The graphics command timed out. The session stopped without a confirmed graphics cleanup.";
pub(crate) const GRAPHICS_LOST: &str =
    "The graphics backend could not continue. Graphics cleanup was not confirmed.";

fn graphics_failure(end: &serde_json::Value) -> Option<&'static str> {
    match end["graphics_failure"].as_str()? {
        "allocation" => Some(GRAPHICS_ALLOCATION),
        "timeout" => Some(GRAPHICS_TIMEOUT),
        "submission" => Some(GRAPHICS_LOST),
        _ => None,
    }
}

pub(crate) const SPACE_REQUIRED: &str =
    "Free up space on the disk containing the app preview runtime, then try again.";

pub(super) fn finish(
    dx12: bool,
    route: Route,
    library: &super::library::LeasedRoot,
    digest: &str,
    status: Option<i32>,
    bytes: &[u8],
) -> io::Result<Stats> {
    let code = match status {
        Some(code @ (0 | 5 | 6 | 129 | 130 | 143)) => code,
        Some(7) => return Err(io::Error::other(SPACE_REQUIRED)),
        Some(3) => {
            return Err(io::Error::other(
                "The app or offline runtime failed validation before launch.",
            ));
        }
        Some(4) => {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "The game preview is already running.",
            ));
        }
        _ => {
            return Err(io::Error::other(
                "The app preview stopped without a receipt.",
            ));
        }
    };
    let continuous = route != Route::Preview;
    let pin = route.pin(dx12).ok_or_else(invalid)?;
    let end = fte::panel_envelope(
        bytes,
        code,
        pin.manifest.1,
        false,
        false,
        "local-app",
        if dx12 { "dx12" } else { "dx11" },
    )?;
    let start: serde_json::Value =
        serde_json::from_slice(fte::rows(bytes)?[0]).map_err(|_| invalid())?;
    if start.as_object().map(|o| o.len()) != Some(10)
        || start["payload_sha256"] != digest
        || end["payload_sha256"] != digest
    {
        return Err(invalid());
    }
    let run = end["run"].as_str().ok_or_else(invalid)?;
    let runner = route.runner(&library.path, dx12).ok_or_else(invalid)?;
    let root = runner.parent().and_then(Path::parent).ok_or_else(invalid)?;
    fte::persisted(root, run, bytes)?;
    if end["runtime_reclaimed"] != true
        || (!route.portable() && !fte::bounded_runtime(&end))
        || (end["host_status"].is_number() && end["clone_reclaimed"] != true)
    {
        return Err(io::Error::other(
            "The guest or runtime did not confirm cleanup. Check the local preview status.",
        ));
    }
    if route.portable() {
        // Revalidate the volume independently of the session's receipt.
        volume_space(root)?;
        check_session_space(&end)?;
    }
    if code != 0 {
        if let Some(reason) = graphics_failure(&end) {
            return Err(io::Error::other(reason));
        }
    }
    if matches!(code, 129 | 130 | 143) {
        if end["owned_child_reaped"] != true
            || end["forced_group_stop"] != false
            || (end["host_status"].is_number() && end["guest_off"] != true)
        {
            return Err(io::Error::other(
                "The guest or runtime did not confirm cleanup. Check the local preview status.",
            ));
        }
        return Err(io::Error::new(io::ErrorKind::Interrupted, Stopped(code)));
    }
    if end["provider_valid"] != true {
        return Err(io::Error::other(preflight_failure(&end)));
    }
    if library.saves.is_some() && end["local_save_failure"] == true {
        return Err(io::Error::other(SAVES_FAILED));
    }
    if continuous {
        match end["host_status"].as_u64() {
            Some(124) => {
                return Err(io::Error::other(
                    "The local session timed out during startup or shutdown.",
                ));
            }
            Some(125) => {
                return Err(io::Error::other(
                    "The session exceeded a runtime limit or lost its host connection.",
                ));
            }
            _ => {}
        }
        if end["window_owned"] != true {
            return Err(io::Error::other(
                "The guest did not confirm the session service policy. Check the runtime or try Preview.",
            ));
        }
        if end["cw_app_seen"] != true {
            return Err(io::Error::other(app_exit_hint(&end)));
        }
    } else if end["cw_app_seen"] != true {
        return Err(io::Error::other(
            "The app did not complete on the selected Direct3D runtime. Check the API, files and time limit.",
        ));
    }
    if code != 0 {
        let why = if end["guest_off"] != true {
            "The app ran, but guest shutdown was not confirmed."
        } else if end["renderer_drained"] != true {
            "The renderer did not confirm all GPU resources were released."
        } else if end["native_modules_verified"] != true {
            "The selected Direct3D modules were not confirmed in the application process."
        } else if end["swapchain_verified"] != true {
            swapchain_hint(&end)
        } else if end["cw_app_gpu"] != true {
            "The Vulkan driver or GPU completion check failed."
        } else {
            "The viewer or application did not complete its shutdown checks."
        };
        return Err(io::Error::other(why));
    }
    let mut stats = summary(&end, dx12, continuous)?;
    if let Some(transfer) = &library.saves {
        storage(root, 2 * saves::DEVICE_SIZE)?;
        transfer.commit()?;
        stats.local_saves = true;
    }
    Ok(stats)
}

fn summary(end: &serde_json::Value, dx12: bool, continuous: bool) -> io::Result<Stats> {
    let video = &end["presentation"];
    let counter = |name: &str| video[name].as_u64().ok_or_else(invalid);
    let gpu_frames = counter("mtl_submitted")?;
    let presented_frames = counter("presented_nonzero")?;
    let unique = counter("unique_presented")?;
    let timed = presented_frames > 0 && unique > 0;
    if continuous {
        let folded = end["folded_submissions"].as_u64().ok_or_else(invalid)?;
        let groups = end["submit_spans"].as_u64().ok_or_else(invalid)?;
        if folded > end["renderer_submissions"].as_u64().ok_or_else(invalid)?
            || groups > folded
            || folded > groups.checked_mul(1024).ok_or_else(invalid)?
            || counter("rx_to_presented_samples")? != unique.min(65536)
            || video["rx_to_presented_truncated"] != (unique > 65536)
        {
            return Err(invalid());
        }
    }
    if gpu_frames == 0
        || unique > presented_frames
        || presented_frames.checked_add(counter("presented_missing")?) != Some(gpu_frames)
        || video["receipt_pending"] != 0
        || video["receipt_overflow"] != 0
        || end["cw_app_api"] != if dx12 { "d3d12" } else { "d3d11" }
        || end["cw_app_presented"] != timed
        || end["presentation_valid"] != timed
        || end["forced_group_stop"] != false
        || [
            "owned_child_reaped",
            "clone_reclaimed",
            "guest_off",
            "renderer_drained",
            "viewer_released",
            "release_valid",
            "evidence_valid",
            "cw_app_gpu",
            "native_modules_verified",
            "swapchain_verified",
        ]
        .iter()
        .any(|k| end[*k] != true)
        || [
            "guest_status",
            "bridge_status",
            "host_status",
            "viewer_exit",
            "provider_status",
        ]
        .iter()
        .any(|k| end[*k] != 0)
    {
        return Err(invalid());
    }
    Ok(Stats {
        dx12,
        continuous,
        local_saves: false,
        gpu_frames,
        presented_frames,
        shared: SharedFrames::read(end, unique)?,
        playback: if continuous {
            Playback::read(&end["playback"])
        } else {
            None
        },
        rx_to_presented: Presentation::read(video, unique),
        observed_cadence: observed_cadence(video, unique),
        pointer_protocols_advertised: end["pointer_protocols_advertised"]
            .as_bool()
            .ok_or_else(invalid)?,
        primitive_restart_warnings: end["primitive_restart_warnings"]
            .as_u64()
            .ok_or_else(invalid)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn local_app_graphics_errors_never_echo_native_or_guest_data() {
        assert_eq!(
            graphics_failure(&json!({"graphics_failure":"allocation"})),
            Some(GRAPHICS_ALLOCATION)
        );
        assert_eq!(
            graphics_failure(&json!({"graphics_failure":"timeout"})),
            Some(GRAPHICS_TIMEOUT)
        );
        assert_eq!(
            graphics_failure(&json!({"graphics_failure":"submission"})),
            Some(GRAPHICS_LOST)
        );
        for field in [
            json!("timeout detail"),
            json!(60),
            json!(["submission"]),
            json!(null),
        ] {
            assert_eq!(graphics_failure(&json!({"graphics_failure":field})), None);
        }
        assert_eq!(graphics_failure(&json!({})), None);
    }

    #[test]
    fn local_app_swapchain_reason_requires_a_verified_log() {
        let mut end = json!({"cw_app_failure":"composition"});
        let legacy = swapchain_hint(&json!({}));
        assert_eq!(swapchain_hint(&end), legacy);
        end["window_log_verified"] = json!(true);
        assert_eq!(swapchain_hint(&end), UNSUPPORTED_COMPOSITION);
        end["cw_app_failure"] = json!("composition and user data");
        assert_eq!(swapchain_hint(&end), legacy);
    }

    #[test]
    fn local_app_exit_hints_never_echo_guest_text() {
        assert_eq!(
            app_exit_hint(&json!({"cw_app_failure":"early53"})),
            LOADER_EXIT
        );
        assert_eq!(
            app_exit_hint(&json!({"cw_app_failure":"early"})),
            EARLY_EXIT
        );
        assert_eq!(
            app_exit_hint(&json!({"cw_app_failure":"runtime"})),
            RUNTIME_EXIT
        );
        let legacy = app_exit_hint(&json!({}));
        for value in [json!("early53 private"), json!(53), json!(["runtime"])] {
            assert_eq!(app_exit_hint(&json!({"cw_app_failure":value})), legacy);
        }
    }

    #[test]
    fn local_app_storage_keeps_growth_and_pending_package_above_floor() {
        let reserve = (32_u64 << 30) + (120 << 20);
        for remaining in [0, PACKAGE_RESERVE] {
            assert!(!storage_available(reserve + remaining, remaining));
            assert!(storage_available(reserve + remaining + 1, remaining));
        }
        assert!(!storage_available(reserve + 1, u64::MAX));
        assert!(!storage_available(reserve + 1, PACKAGE_RESERVE));
        assert!(storage_available(61 << 30, PACKAGE_RESERVE));
    }

    #[test]
    fn concurrent_build_does_not_count_as_guest_disk_use() {
        let mut end = json!({
            "volume_free_start_bytes": RUNTIME_FLOOR + (2_u64 << 30),
            "volume_free_min_bytes": RUNTIME_FLOOR + (1_u64 << 30),
            "whole_volume_growth_peak": 1_u64 << 30,
            "provider_status": 125
        });
        assert!(check_session_space(&end).is_ok());
        assert_eq!(preflight_failure(&end), PROBE_STOPPED);
        end["whole_volume_growth_peak"] = json!(2_u64 << 30);
        assert_ne!(
            check_session_space(&end).unwrap_err().to_string(),
            SPACE_REQUIRED
        );
        end["volume_free_min_bytes"] = json!(RUNTIME_FLOOR);
        assert_eq!(
            check_session_space(&end).unwrap_err().to_string(),
            SPACE_REQUIRED
        );
    }

    #[test]
    fn app_preflight_reports_the_volume_guard_only_for_a_matching_stop() {
        let mut end = json!({"provider_status":125, "whole_volume_growth_peak":(16 << 20) - 1});
        assert_eq!(preflight_failure(&end), PROBE_STOPPED);
        end["whole_volume_growth_peak"] = json!(16 << 20);
        assert_eq!(preflight_failure(&end), VOLUME_BUSY);
        end["provider_status"] = json!(124);
        assert_eq!(preflight_failure(&end), PROBE_TIMED_OUT);
        end["provider_status"] = json!(1);
        assert_eq!(
            preflight_failure(&end),
            "The local Vulkan provider did not pass preflight."
        );
    }

    #[test]
    fn local_app_playback_reports_only_bounded_host_counters() {
        let mut audio = json!({
            "streams": 2, "packets": 200, "accepted": 89280, "completed": 89280,
            "busy": 6720, "rejected": 0, "lost": 0, "unavailable": 0, "io": 0,
        });
        let p = Playback::read(&audio).unwrap();
        assert_eq!(p.busy_frames, 6720);
        assert_eq!(p.callback_frames, 89280);
        audio["completed"] = json!(89281);
        assert!(Playback::read(&audio).is_none());
        audio["completed"] = json!(0);
        audio["busy"] = json!(6721);
        assert!(Playback::read(&audio).is_none());
        audio["busy"] = json!(u64::MAX);
        assert!(Playback::read(&audio).is_none());
    }

    #[test]
    fn local_app_timing_distinguishes_samples_and_redraws() {
        let mut video = json!({
            "rx_to_presented_samples": 2, "rx_to_presented_truncated": false,
            "rx_to_presented_p50_ns": 100, "rx_to_presented_p95_ns": 200,
            "rx_to_presented_p99_ns": 210
        });
        assert!(Presentation::read(&video, 0).is_none());
        assert!(Presentation::read(&video, 3).is_none());
        let timing = Presentation::read(&video, 2).unwrap();
        assert_eq!(timing.p95_ns, 200);
        video["rx_to_presented_samples"] = json!(65_536);
        assert!(Presentation::read(&video, 70_000).is_none());
        video["rx_to_presented_truncated"] = json!(true);
        assert!(Presentation::read(&video, 70_000).unwrap().truncated);
        video["rx_to_presented_p95_ns"] = json!(211);
        assert!(Presentation::read(&video, 70_000).is_none());
        video["rx_to_presented_p95_ns"] = serde_json::Value::Null;
        assert!(Presentation::read(&video, 70_000).is_none());
    }

    #[test]
    fn only_complete_observed_intervals_have_a_presentation_rate() {
        let mut video = json!({
            "rx_to_presented_samples": 101, "rx_to_presented_truncated": false,
            "cadence_span_ns": 2_020_000_000_u64, "cadence_p50_ns": 20_000_000,
            "cadence_p95_ns": 20_000_000, "cadence_p99_ns": 20_000_000,
            "cadence_longest_ns": 40_000_000, "cadence_slow_1_ns": 40_000_000,
            "cadence_slow_01_ns": 0
        });
        let rate = observed_cadence(&video, 101).unwrap();
        assert_eq!(rate.average_millifps, 49_505);
        assert_eq!(rate.low_1pct_millifps, Some(25_000));
        assert!(observed_cadence(&video, 102).is_none());
        video["rx_to_presented_truncated"] = json!(true);
        assert!(observed_cadence(&video, 101).is_none());
        video["rx_to_presented_truncated"] = json!(false);
        video["cadence_slow_1_ns"] = json!(0);
        assert!(observed_cadence(&video, 101).is_none());
    }

    fn untimed_receipt() -> serde_json::Value {
        json!({
            "presentation": {"mtl_submitted":3, "presented_nonzero":0, "unique_presented":0,
                             "presented_missing":3, "receipt_pending":0,"receipt_overflow":0},
            "cw_app_api":"d3d11", "cw_app_presented":false, "presentation_valid":false,
            "owned_child_reaped":true,"clone_reclaimed":true,"forced_group_stop":false,
            "guest_off":true, "renderer_drained":true,"viewer_released":true,"release_valid":true,
            "evidence_valid":true,"cw_app_gpu":true,"provider_status":0,"host_status":0,
            "guest_status":0, "bridge_status":0,"viewer_exit":0,
            "native_modules_verified":true,"swapchain_verified":true,
            "pointer_protocols_advertised":false,"primitive_restart_warnings":1
        })
    }

    #[test]
    fn local_app_shared_frames_preserve_absence_and_measured_zero_in_json() {
        let mut proof = untimed_receipt();
        let output = |end: &serde_json::Value| {
            let stats = summary(end, false, false).unwrap();
            serde_json::to_value(crate::game_session::Played::LocalApp(stats)).unwrap()
        };
        let old = output(&proof);
        let keys = ["frame_contexts", "shared_frames", "shared_frame_bytes"];
        assert!(keys.iter().all(|key| old.get(*key).is_none()));

        proof["frame_contexts"] = json!(1);
        proof["shared_frames"] = json!(0);
        proof["shared_frame_bytes"] = json!(0);
        assert!(summary(&proof, false, false).is_err());
        proof["presentation"]["surface_frames"] = json!(4);
        let measured = output(&proof);
        for key in keys {
            assert_eq!(measured.get(key), proof.get(key));
            let mut partial = proof.clone();
            partial.as_object_mut().unwrap().remove(key);
            assert!(summary(&partial, false, false).is_err());
            partial[key] = serde_json::Value::Null;
            assert!(summary(&partial, false, false).is_err());
        }
        proof["shared_frame_bytes"] = json!(1);
        assert!(summary(&proof, false, false).is_err());
        proof["shared_frames"] = json!(4);
        proof["shared_frame_bytes"] = json!(4 * 16384);
        let shared = output(&proof);
        assert_eq!(shared["shared_frames"], 4);
        assert_eq!(shared["shared_frame_bytes"], 65536);
        assert_eq!(shared["presented_frames"], 0);
    }

    #[test]
    fn local_app_shared_frame_bounds_match_the_native_slot() {
        let mut proof = json!({
            "presentation":{"surface_frames":2}, "frame_contexts":1,
            "shared_frames":2, "shared_frame_bytes":0
        });
        let max = 2 * ((9 << 20) - 16);
        for (bytes, valid) in [(32767, false), (32768, true), (max, true), (max + 1, false)] {
            proof["shared_frame_bytes"] = json!(bytes);
            assert_eq!(SharedFrames::read(&proof, 1).is_ok(), valid);
        }
        proof["shared_frame_bytes"] = json!(65536);
        for (key, bad) in [
            ("frame_contexts", json!(2)),
            ("shared_frames", json!(3)),
            ("shared_frames", json!(-1)),
            ("shared_frame_bytes", json!(65536.0)),
        ] {
            let mut changed = proof.clone();
            changed[key] = bad;
            assert!(SharedFrames::read(&changed, 1).is_err());
        }
        let overflow = u64::MAX / (9 << 20) + 1;
        proof["presentation"]["surface_frames"] = json!(overflow);
        proof["shared_frames"] = json!(overflow);
        proof["shared_frame_bytes"] = json!(overflow * 16384);
        assert!(SharedFrames::read(&proof, 1).is_err());
    }

    #[test]
    fn untimed_frames_do_not_mean_the_app_failed_or_was_shown() {
        let mut proof = untimed_receipt();
        let result = summary(&proof, false, false).unwrap();
        assert_eq!(result.presented_frames, 0);
        assert_eq!(result.primitive_restart_warnings, 1);
        assert!(!result.pointer_protocols_advertised);
        proof["swapchain_verified"] = json!(false);
        assert!(summary(&proof, false, false).is_err());
        proof["swapchain_verified"] = json!(true);
        assert!(summary(&proof, true, false).is_err());
        proof["presentation"]["presented_nonzero"] = json!(2);
        proof["presentation"]["unique_presented"] = json!(1);
        proof["presentation_valid"] = json!(true);
        proof["cw_app_presented"] = json!(true);
        assert!(summary(&proof, false, false).is_err());
        proof["presentation"]["presented_missing"] = json!(1);
        assert_eq!(summary(&proof, false, false).unwrap().presented_frames, 2);
        assert!(summary(&proof, false, true).is_err());
        proof["renderer_submissions"] = json!(1030);
        proof["folded_submissions"] = json!(1024);
        proof["submit_spans"] = json!(1);
        proof["presentation"]["rx_to_presented_samples"] = json!(1);
        proof["presentation"]["rx_to_presented_truncated"] = json!(false);
        assert!(summary(&proof, false, true).unwrap().continuous);
        proof["folded_submissions"] = json!(1025);
        assert!(summary(&proof, false, true).is_err());
        proof["folded_submissions"] = json!(1024);
        for key in ["mtl_submitted", "presented_nonzero", "unique_presented"] {
            proof["presentation"][key] = json!(65_537);
        }
        proof["presentation"]["presented_missing"] = json!(0);
        proof["presentation"]["rx_to_presented_samples"] = json!(65_536);
        assert!(summary(&proof, false, true).is_err());
        proof["presentation"]["rx_to_presented_truncated"] = json!(true);
        assert!(summary(&proof, false, true).is_ok());
        proof["clone_reclaimed"] = json!(false);
        assert!(summary(&proof, false, false).is_err());
    }
}

// FVPROV1 41689 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiZTJiZTRlOTA5MjJkMjJjNjE1MWY3ZmQxYmFkZmU3N2YwOTM0ZGY4ZTNmNDljMzY5YWM3NzcyZmQ4YmE3MzgwMyIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2Uvc3JjL2dhbWVfc2Vzc2lvbi9sb2NhbF9hcHAucnMifSwic2lnbmF0dXJlcyI6W3sia2V5X2lkIjoiOTllYTYzZWZjY2ZkMGZkYmQ2OGUxNmVkOGYwM2QzMzdmMTVlYzJlNGE2YTNkNjRlMTFkNzE0ZWExZTU0MjUzMyIsInB1YmxpY19rZXlfaGV4IjoiYWRiM2UxN2NkMTJmOTU2ZDAwNzBlMTY2M2Y1MzE1MzdmY2VkZjczMDhkMDE2NThmZWE0NTZmZWVhOGY3ZmJjNSIsInNpZ25hdHVyZV9oZXgiOiJjZTRhMzE5YTViZjQ2NTg0ODliMTEwZmUwNWJmZjY5OWZhYWYwZjBlODMwZmZiMWU2Mzc4MWEwMGZmZmZjMmFjNTc5ZGYwZDA2ZjNkZDM0YzU4YzBhNTdiNzU0ZTA5NjlmYmQwNTBkNmVmNGRmZDE0ZDNmNTc2M2Q2YmM3ZWYwYiJ9XX1d FVPROV1-END
