use crate::container_sessions::ProfileId;
use crate::event_loop_signal::Sender;
use log::info;
use smithay::input::keyboard::FilterResult;
use smithay::input::pointer::{ButtonEvent, MotionEvent};
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::{Display, ListeningSocket};
use smithay::utils::SERIAL_COUNTER;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use winit::event::{DeviceEvent, ElementState, Event, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
mod app_update;
mod apple_runtime;
mod apple_update_notice;
mod application_model;
mod audio;
mod clipboard_transfer;
mod config_file;
mod connections;
mod container_mode;
mod container_sessions;
mod control_api;
mod control_protocol;
mod game_preview;
mod game_session;
mod desktop_background;
mod diagnostics;
mod display_link;
mod event_loop_signal;
mod event_turn;
use cocoa_way_core::frame_clock;
mod i18n;
mod image_resources;
mod input_policy;
mod keymap;
mod latency_trace;
mod layout;
mod lifecycle;
mod lifecycle_producers;
mod machines;
mod macos_gestures;
#[cfg(target_os = "macos")]
mod macos_preferences;
mod menu_bar;
mod messages;
mod metal_renderer;
mod network;
mod pointer_input;
mod presentation;
mod probe_marker;
mod process_output;
mod profile_activity;
mod render;
mod render_progress;
mod runtime_commands;
mod runtime_paths;
mod session_lifecycle;
mod shutdown;
mod startup;
mod startup_diagnostics;
mod state;
mod wayland_source;

use crate::state::AppState;
use messages::CompositorMessage;
use session_lifecycle::{
    queue_display_cleanup, queue_launch_cleanup, reap_exited_container_sessions,
    reap_exited_managed_displays, request_graceful_container_stop, stop_active_container_session,
};

struct ActiveContainerSession {
    instance_id: u64,
    profile_id: ProfileId,
    launched_session: container_sessions::ContainerSession,
    owned_identity: container_sessions::OwnedContainerIdentity,
    _profile_activity: profile_activity::ProfileActivity,
    _identity_reservation: Option<profile_activity::RuntimeReservation>,
    started_at_unix_ms: u128,
    container_child: Option<std::process::Child>,
    waypipe_child: std::process::Child,
    audio_worker: Option<audio::AudioWorker>,
    display_slot: String,
    display_worker: Option<DisplayWorker>,
    stopping_since: Option<std::time::Instant>,
    force_stop_offered: bool,
}

struct PendingProfileOperation {
    generation: u64,
    session: container_sessions::ContainerSession,
    launch_requested: bool,
    cancelled: bool,
    _profile_activity: profile_activity::ProfileActivity,
    identity_reservation: Option<profile_activity::RuntimeReservation>,
}

impl PendingProfileOperation {
    fn reserve_runtime(&mut self) -> Result<(), String> {
        if self.identity_reservation.is_none() {
            self.identity_reservation = Some(profile_activity::reserve_identity(
                self.session.id,
                self.generation,
                &self.session.runtime,
                &container_sessions::container_name(&self.session),
            )?);
        }
        Ok(())
    }
}

fn current_operation(
    pending: &HashMap<ProfileId, PendingProfileOperation>,
    index: ProfileId,
    generation: u64,
) -> bool {
    pending.get(&index).is_some_and(|operation| {
        operation.session.id == index && operation.generation == generation
    })
}

struct DisplayWorker {
    child: std::process::Child,
    runtime_dir: std::path::PathBuf,
}

struct ManagedDisplay {
    slot: String,
    runtime_dir: String,
    display: String,
    worker: DisplayWorker,
}

struct ActiveClassicConnection {
    name: String,
    child: std::process::Child,
}

fn start_classic_connection(
    connection: &connections::Connection,
    runtime_dir: &str,
    display: &str,
    active: &mut Vec<ActiveClassicConnection>,
) -> Result<(), String> {
    let child = connections::spawn_waypipe(connection, runtime_dir, display)?;
    log::info!(
        "Classic connection '{}' started through waypipe with pid {}",
        connection.name,
        child.id()
    );
    active.push(ActiveClassicConnection {
        name: connection.name.clone(),
        child,
    });
    Ok(())
}

fn reap_classic_connections(active: &mut Vec<ActiveClassicConnection>) {
    active.retain_mut(|connection| match connection.child.try_wait() {
        Ok(Some(status)) => {
            log::info!(
                "Classic connection '{}' exited with {}",
                connection.name,
                status
            );
            false
        }
        Ok(None) => true,
        Err(error) => {
            log::warn!(
                "Could not inspect classic connection '{}': {}",
                connection.name,
                error
            );
            false
        }
    });
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DisplayAssignment {
    Default,
    Dedicated(String),
}

const DISPLAY_WORKER_SLOT_ENV: &str = "COCOA_WAY_DISPLAY_WORKER";
const DISPLAY_WORKER_RUNTIME_ENV: &str = "COCOA_WAY_DISPLAY_RUNTIME_DIR";
const DISPLAY_WORKER_READY_ENV: &str = "COCOA_WAY_DISPLAY_READY_FILE";
const DISPLAY_WORKER_PARENT_ENV: &str = "COCOA_WAY_DISPLAY_PARENT_PID";
const DISPLAY_WORKER_SHOW_ENV: &str = "COCOA_WAY_DISPLAY_SHOW_EMPTY";
const DISPLAY_WORKER_PANIC_LOG: &str = "worker-panic.log";
const DISPLAY_WORKER_STARTUP_ERROR_LOG: &str = "worker-startup-error.log";
const DISPLAY_WORKER_PID_FILE: &str = "display.worker";
static DISPLAY_WORKER_SEQUENCE: AtomicU64 = AtomicU64::new(1);
static APPLICATION_INSTANCE_SEQUENCE: AtomicU64 = AtomicU64::new(1);
static PROFILE_OPERATION_SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CommandLineRequest {
    Help,
    Version,
    Environment,
}

fn command_line_request(arguments: &[String]) -> Option<CommandLineRequest> {
    match arguments {
        [argument] if matches!(argument.as_str(), "-h" | "--help") => {
            Some(CommandLineRequest::Help)
        }
        [argument] if matches!(argument.as_str(), "-V" | "--version") => {
            Some(CommandLineRequest::Version)
        }
        [argument] if argument == "--check-environment" => Some(CommandLineRequest::Environment),
        _ => None,
    }
}

fn print_command_line_request(request: CommandLineRequest) {
    match request {
        CommandLineRequest::Help => {
            println!(
                "{}\n\nUsage: cocoa-way\n       cocoa-way --help\n       cocoa-way --version\n       cocoa-way --check-environment\n\nStartup installs a menu bar control without opening windows. Open Applications or New Display Window from the menu when needed. The Wayland socket is ready for command-line clients. Environment checks do not start containers.",
                startup::version_label("cocoa-way")
            );
            if startup::is_developer_preview() {
                println!("For first steps, open the Developer Preview Guide from the menu bar.");
            }
        }
        CommandLineRequest::Version => println!("{}", startup::version_label("cocoa-way")),
        CommandLineRequest::Environment => {
            let keyboard = runtime_paths::configure_xkb_config_root();
            let home = startup::validate_home(std::env::var_os("HOME").as_deref());
            println!("{}", startup_diagnostics::collect().text());
            if let Err(error) = &keyboard {
                println!("\nRequired keyboard data check FAILED: {error}");
            }
            if let Err(error) = &home {
                println!("\nRequired user environment check FAILED: {error}");
            }
            if keyboard.is_err() || home.is_err() {
                std::process::exit(1);
            }
        }
    }
}

fn display_slot_slug(value: &str) -> String {
    let slug = value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if slug.is_empty() {
        "display".into()
    } else {
        slug
    }
}

fn normalize_managed_display_slot(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("display name cannot be empty".into());
    }
    if value.chars().count() > 64 {
        return Err("display name cannot be longer than 64 characters".into());
    }
    let slot = display_slot_slug(value);
    if matches!(slot.as_str(), "auto" | "default" | "dedicated") {
        return Err(format!(
            "'{slot}' is a display policy keyword; choose a distinct managed display name"
        ));
    }
    Ok(slot)
}

fn choose_display_assignment(
    session: &container_sessions::ContainerSession,
    default_in_use: bool,
) -> DisplayAssignment {
    let requested = session.display.as_deref().map(str::trim).unwrap_or("auto");
    if session.presentation_mode().is_rootless() {
        let requested = match requested {
            "" | "auto" | "default" | "dedicated" => session.name.as_str(),
            named => named,
        };
        return DisplayAssignment::Dedicated(format!("rootless-{}", display_slot_slug(requested)));
    }
    match requested {
        "" | "auto" if !default_in_use => DisplayAssignment::Default,
        "" | "auto" | "dedicated" => {
            DisplayAssignment::Dedicated(format!("session-{}", display_slot_slug(&session.name)))
        }
        "default" => DisplayAssignment::Default,
        named => DisplayAssignment::Dedicated(display_slot_slug(named)),
    }
}

fn active_display_conflict_index(
    requested_index: ProfileId,
    sessions: &[container_sessions::ContainerSession],
    active_slots: impl IntoIterator<Item = (ProfileId, String)>,
    default_busy: bool,
) -> Option<ProfileId> {
    let requested = sessions
        .iter()
        .find(|session| session.id == requested_index)?;
    let active_slots = active_slots.into_iter().collect::<Vec<_>>();
    let default_in_use = default_busy
        || active_slots
            .iter()
            .any(|(active_index, slot)| *active_index != requested_index && slot == "default");
    let requested_slot = match choose_display_assignment(requested, default_in_use) {
        DisplayAssignment::Default => "default".to_string(),
        DisplayAssignment::Dedicated(slot) => slot,
    };
    active_slots
        .into_iter()
        .find(|(active_index, slot)| *active_index != requested_index && slot == &requested_slot)
        .map(|(active_index, _)| active_index)
}

fn process_exists(pid: u32) -> bool {
    let result = unsafe { libc::kill(pid as libc::pid_t, 0) };
    result == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

fn display_runtime_parent_pid(runtime_dir: &std::path::Path) -> Option<u32> {
    connections::TrustedDisplayDirectory::open(runtime_dir)
        .and_then(|directory| directory.marker("display.parent"))
        .and_then(|value| value.trim().parse().ok())
        .or_else(|| {
            let name = runtime_dir.file_name()?.to_str()?;
            let remainder = name.strip_prefix("cwd-")?;
            remainder.split('-').next()?.parse().ok()
        })
}

fn cleanup_stale_display_runtime_dirs() {
    let Ok(entries) = std::fs::read_dir("/tmp") else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !name.starts_with("cwd-") {
            continue;
        }
        let Some(directory) = connections::TrustedDisplayDirectory::open(&path) else {
            continue;
        };
        if directory.marker("display.slot").is_none() {
            continue;
        }
        let Some(parent_pid) = display_runtime_parent_pid(&path) else {
            continue;
        };
        if parent_pid == std::process::id() || process_exists(parent_pid) {
            continue;
        }
        if !directory.still_current(&path) {
            continue;
        }
        match std::fs::remove_dir_all(&path) {
            Ok(()) => log::info!("Removed stale display runtime {}", path.display()),
            Err(error) => log::warn!(
                "Could not remove stale display runtime {}: {}",
                path.display(),
                error
            ),
        }
    }
}

fn display_worker_panic_detail(runtime_dir: &std::path::Path) -> Option<String> {
    let detail = std::fs::read_to_string(runtime_dir.join(DISPLAY_WORKER_PANIC_LOG)).ok()?;
    let detail = detail.trim();
    if detail.is_empty() {
        None
    } else {
        Some(
            detail
                .lines()
                .take(12)
                .collect::<Vec<_>>()
                .join(" | ")
                .chars()
                .take(1_500)
                .collect(),
        )
    }
}

fn report_startup_failure(error: &str, worker: bool) {
    log::error!("Cocoa-Way startup failed: {error}");
    if worker {
        if let Some(directory) = std::env::var_os(DISPLAY_WORKER_RUNTIME_ENV) {
            let _ = startup::write_worker_report(
                std::path::Path::new(&directory),
                DISPLAY_WORKER_STARTUP_ERROR_LOG,
                format_args!("{}", error),
                None,
            );
        }
    } else if let Some(mtm) = objc2_foundation::MainThreadMarker::new() {
        menu_bar::show_startup_error(error, mtm);
    }
}

fn install_display_worker_panic_report() {
    let Some(runtime_dir) = std::env::var_os(DISPLAY_WORKER_RUNTIME_ENV) else {
        return;
    };
    let runtime_dir = std::path::PathBuf::from(runtime_dir);
    let previous_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let _ = startup::write_worker_report(
            &runtime_dir,
            DISPLAY_WORKER_PANIC_LOG,
            format_args!("{}", panic_info),
            Some(format_args!(
                "{}",
                std::backtrace::Backtrace::force_capture()
            )),
        );
        previous_hook(panic_info);
    }));
}

fn spawn_display_worker(
    slot: &str,
    presentation: presentation::PresentationMode,
    explicitly_created: bool,
) -> Result<(DisplayWorker, String, String), String> {
    let sequence = DISPLAY_WORKER_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let runtime_dir =
        std::path::PathBuf::from(format!("/tmp/cwd-{}-{}", std::process::id(), sequence));
    std::fs::create_dir_all(&runtime_dir)
        .map_err(|error| format!("failed to create display runtime directory: {}", error))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&runtime_dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|error| format!("failed to secure display runtime directory: {}", error))?;
    }
    if let Err(error) = std::fs::write(runtime_dir.join("display.slot"), slot) {
        let _ = std::fs::remove_dir_all(&runtime_dir);
        return Err(format!(
            "failed to publish dedicated display slot '{}': {}",
            slot, error
        ));
    }
    if let Err(error) = std::fs::write(
        runtime_dir.join("display.parent"),
        std::process::id().to_string(),
    ) {
        let _ = std::fs::remove_dir_all(&runtime_dir);
        return Err(format!(
            "failed to publish dedicated display parent for '{}': {}",
            slot, error
        ));
    }
    let ready_file = runtime_dir.join("display.ready");
    let executable = std::env::current_exe()
        .map_err(|error| format!("failed to locate Cocoa-Way executable: {}", error))?;
    let mut child = std::process::Command::new(executable)
        .env(DISPLAY_WORKER_SLOT_ENV, slot)
        .env(presentation::PresentationMode::ENV, presentation.as_str())
        .env(DISPLAY_WORKER_RUNTIME_ENV, &runtime_dir)
        .env(DISPLAY_WORKER_READY_ENV, &ready_file)
        .env(DISPLAY_WORKER_PARENT_ENV, std::process::id().to_string())
        .env(
            DISPLAY_WORKER_SHOW_ENV,
            if explicitly_created { "1" } else { "0" },
        )
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|error| format!("failed to start dedicated display '{}': {}", slot, error))?;
    if let Err(error) = std::fs::write(
        runtime_dir.join(DISPLAY_WORKER_PID_FILE),
        child.id().to_string(),
    ) {
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&runtime_dir);
        return Err(format!(
            "failed to publish dedicated display worker for '{}': {}",
            slot, error
        ));
    }

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while std::time::Instant::now() < deadline {
        if let Ok(contents) = std::fs::read_to_string(&ready_file) {
            let mut lines = contents.lines();
            if let (Some(runtime), Some(display)) = (lines.next(), lines.next()) {
                if !runtime.is_empty() && !display.is_empty() {
                    return Ok((
                        DisplayWorker { child, runtime_dir },
                        runtime.into(),
                        display.into(),
                    ));
                }
            }
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let startup_detail =
                    std::fs::read_to_string(runtime_dir.join(DISPLAY_WORKER_STARTUP_ERROR_LOG))
                        .ok()
                        .map(|detail| {
                            format!(
                                "; startup: {}",
                                detail.chars().take(1500).collect::<String>()
                            )
                        })
                        .unwrap_or_default();
                let panic_detail = display_worker_panic_detail(&runtime_dir)
                    .map(|detail| format!("; panic: {}", detail))
                    .unwrap_or_default();
                let _ = std::fs::remove_dir_all(&runtime_dir);
                return Err(format!(
                    "dedicated display '{}' exited before becoming ready: {}{}{}",
                    slot, status, startup_detail, panic_detail
                ));
            }
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&runtime_dir);
                return Err(format!(
                    "failed to monitor dedicated display '{}': {}",
                    slot, error
                ));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&runtime_dir);
    Err(format!(
        "dedicated display '{}' did not publish a Wayland socket within 8 seconds",
        slot
    ))
}

fn spawn_display_worker_async(
    index: ProfileId,
    generation: u64,
    display_slot: String,
    presentation: presentation::PresentationMode,
    sender: Sender<CompositorMessage>,
) {
    let Some(producer) = lifecycle_producers::GLOBAL.begin() else {
        return;
    };
    std::thread::spawn(move || {
        if lifecycle_producers::GLOBAL.closing() {
            return;
        }
        let message = match spawn_display_worker(&display_slot, presentation, false) {
            Ok((worker, runtime_dir, display)) => CompositorMessage::DedicatedDisplayStarted {
                profile_id: index,
                generation,
                display_slot,
                runtime_dir,
                display,
                worker_child: worker.child,
                worker_runtime_dir: worker.runtime_dir,
            },
            Err(error) => CompositorMessage::DedicatedDisplayFailed {
                profile_id: index,
                generation,
                display_slot,
                error,
            },
        };
        if let Err(send_error) = send_resource_message(&sender, message)
            && let CompositorMessage::DedicatedDisplayStarted {
                worker_child,
                worker_runtime_dir,
                ..
            } = send_error.0
        {
            let worker = DisplayWorker {
                child: worker_child,
                runtime_dir: worker_runtime_dir,
            };
            session_lifecycle::rollback_disconnected_display(worker, producer);
        }
    });
}

fn spawn_managed_display_worker_async(
    display_slot: String,
    generation: u64,
    sender: Sender<CompositorMessage>,
) {
    let Some(producer) = lifecycle_producers::GLOBAL.begin() else {
        return;
    };
    std::thread::spawn(move || {
        if lifecycle_producers::GLOBAL.closing() {
            return;
        }
        let message = match spawn_display_worker(
            &display_slot,
            presentation::PresentationMode::Desktop,
            true,
        ) {
            Ok((worker, runtime_dir, display)) => CompositorMessage::ManagedDisplayStarted {
                generation,
                display_slot,
                runtime_dir,
                display,
                worker_child: worker.child,
                worker_runtime_dir: worker.runtime_dir,
            },
            Err(error) => CompositorMessage::ManagedDisplayFailed {
                generation,
                display_slot,
                error,
            },
        };
        if let Err(send_error) = send_resource_message(&sender, message)
            && let CompositorMessage::ManagedDisplayStarted {
                worker_child,
                worker_runtime_dir,
                ..
            } = send_error.0
        {
            let worker = DisplayWorker {
                child: worker_child,
                runtime_dir: worker_runtime_dir,
            };
            session_lifecycle::rollback_disconnected_display(worker, producer);
        }
    });
}

fn send_resource_message(
    sender: &Sender<CompositorMessage>,
    mut message: CompositorMessage,
) -> Result<(), std::sync::mpsc::SendError<CompositorMessage>> {
    loop {
        match lifecycle_producers::GLOBAL.admit(message, |message| sender.try_send(message)) {
            Err(message) | Ok(Err(std::sync::mpsc::TrySendError::Disconnected(message))) => {
                return Err(std::sync::mpsc::SendError(message));
            }
            Ok(Ok(())) => return Ok(()),
            Ok(Err(std::sync::mpsc::TrySendError::Full(pending))) => message = pending,
        }
        sender.wait_for_capacity(std::time::Duration::from_millis(100));
    }
}

fn sync_active_container_sessions(active: &[ActiveContainerSession]) {
    container_mode::record_active_container_sessions(
        active
            .iter()
            .map(|session| {
                (
                    session.instance_id,
                    session.profile_id,
                    session.started_at_unix_ms,
                    session.container_child.as_ref().map(|child| child.id()),
                    session.waypipe_child.id(),
                    session.display_slot.clone(),
                    session
                        .display_worker
                        .as_ref()
                        .map(|worker| worker.child.id()),
                    session
                        .display_worker
                        .as_ref()
                        .map(|worker| worker.runtime_dir.to_string_lossy().into_owned()),
                )
            })
            .collect(),
    );
}

fn sync_stoppable_profiles(
    active: &[ActiveContainerSession],
    pending: &HashMap<ProfileId, PendingProfileOperation>,
) {
    use runtime_commands::action_targets::StoppableProfile;
    container_mode::record_stoppable_profiles(
        active
            .iter()
            .map(|instance| StoppableProfile {
                id: instance.profile_id,
                name: instance.launched_session.name.clone(),
                runtime: instance.launched_session.runtime.clone(),
                pending: false,
            })
            .chain(pending.iter().map(|(id, operation)| StoppableProfile {
                id: *id,
                name: operation.session.name.clone(),
                runtime: operation.session.runtime.clone(),
                pending: true,
            }))
            .collect(),
    );
}

fn sync_managed_displays(displays: &[ManagedDisplay]) {
    container_mode::record_managed_displays(
        displays
            .iter()
            .map(|display| {
                (
                    display.slot.clone(),
                    display.runtime_dir.clone(),
                    display.display.clone(),
                    display.worker.child.id(),
                )
            })
            .collect(),
    );
}

fn next_managed_display_slot(
    displays: &[ManagedDisplay],
    pending: &HashMap<String, u64>,
    active: &[ActiveContainerSession],
    pending_displays: &HashMap<ProfileId, String>,
    pending_launches: &HashMap<ProfileId, String>,
    cleanup: &lifecycle::CleanupQueue,
) -> String {
    for number in 1usize.. {
        let candidate = format!("display-{}", number);
        if !displays.iter().any(|display| display.slot == candidate)
            && !pending.contains_key(&candidate)
            && !profile_display_pending(&candidate, pending_displays, pending_launches)
            && !cleanup.display_busy(&candidate)
            && !active
                .iter()
                .any(|session| session.display_slot == candidate)
        {
            return candidate;
        }
    }
    unreachable!("the display slot counter is unbounded")
}

fn profile_display_pending(
    slot: &str,
    displays: &HashMap<ProfileId, String>,
    launches: &HashMap<ProfileId, String>,
) -> bool {
    displays
        .values()
        .chain(launches.values())
        .any(|pending| pending == slot)
}

fn complete_managed_attempt(
    pending: &mut HashMap<String, u64>,
    slot: &str,
    generation: u64,
) -> bool {
    if pending.get(slot) != Some(&generation) {
        return false;
    }
    pending.remove(slot);
    true
}

fn spawn_output_reader<R>(
    sender: Sender<CompositorMessage>,
    index: ProfileId,
    source: &'static str,
    reader: R,
) where
    R: Read + Send + 'static,
{
    std::thread::spawn(move || {
        for line in process_output::lines(reader) {
            match line {
                Ok(line) => {
                    process_output::send(
                        &sender,
                        line.len(),
                        CompositorMessage::ContainerSessionLog {
                            profile_id: index,
                            source: source.into(),
                            line,
                        },
                    );
                }
                Err(error) => {
                    process_output::send(
                        &sender,
                        256,
                        CompositorMessage::ContainerSessionLog {
                            profile_id: index,
                            source: source.into(),
                            line: format!("failed to read process output: {}", error),
                        },
                    );
                    break;
                }
            }
        }
    });
}

fn attach_container_logs(
    sender: &Sender<CompositorMessage>,
    index: ProfileId,
    report: &mut container_sessions::LaunchReport,
) {
    if let Some(container_child) = report.container_child.as_mut() {
        if let Some(stdout) = container_child.stdout.take() {
            spawn_output_reader(sender.clone(), index, "container stdout", stdout);
        }
        if let Some(stderr) = container_child.stderr.take() {
            spawn_output_reader(sender.clone(), index, "container stderr", stderr);
        }
    }
    if let Some(stdout) = report.waypipe_child.stdout.take() {
        spawn_output_reader(sender.clone(), index, "waypipe stdout", stdout);
    }
    if let Some(stderr) = report.waypipe_child.stderr.take() {
        spawn_output_reader(sender.clone(), index, "waypipe stderr", stderr);
    }
}

fn spawn_container_session_check(
    index: ProfileId,
    generation: u64,
    session: container_sessions::ContainerSession,
    launch_after: bool,
    sender: Sender<CompositorMessage>,
) {
    let Some(producer) = lifecycle_producers::GLOBAL.begin() else {
        return;
    };
    std::thread::spawn(move || {
        let _producer = producer;
        if lifecycle_producers::GLOBAL.closing() {
            return;
        }
        if launch_after {
            let _ = send_resource_message(
                &sender,
                CompositorMessage::ContainerSessionLaunchProgress {
                    profile_id: index,
                    generation,
                    step: application_model::LaunchStep::ValidateProfile,
                    detail: "Validating the saved application profile".into(),
                },
            );
            let _ = send_resource_message(
                &sender,
                CompositorMessage::ContainerSessionLaunchProgress {
                    profile_id: index,
                    generation,
                    step: application_model::LaunchStep::CheckRuntime,
                    detail: "Checking the selected container runtime and transport".into(),
                },
            );
        }
        let result = container_sessions::check_session(&session);
        let _ = send_resource_message(
            &sender,
            CompositorMessage::ContainerSessionChecked {
                profile_id: index,
                generation,
                result,
            },
        );
    });
}

fn spawn_container_session_on_display(
    index: ProfileId,
    generation: u64,
    session: container_sessions::ContainerSession,
    check: container_sessions::CheckReport,
    runtime_dir: String,
    display: String,
    display_slot: String,
    sender: Sender<CompositorMessage>,
) {
    let Some(producer) = lifecycle_producers::GLOBAL.begin() else {
        return;
    };
    std::thread::spawn(move || {
        if lifecycle_producers::GLOBAL.closing() {
            return;
        }
        let progress_sender = sender.clone();
        let result = container_sessions::launch_checked_session(
            &session,
            &runtime_dir,
            &display,
            check,
            move |step, detail| {
                let _ = send_resource_message(
                    &progress_sender,
                    CompositorMessage::ContainerSessionLaunchProgress {
                        profile_id: index,
                        generation,
                        step,
                        detail: detail.into(),
                    },
                );
            },
        );
        if let Err(error) = send_resource_message(
            &sender,
            CompositorMessage::ContainerSessionLaunchFinished {
                profile_id: index,
                generation,
                display_slot,
                result,
            },
        ) && let CompositorMessage::ContainerSessionLaunchFinished {
            result: Ok(report), ..
        } = error.0
        {
            session_lifecycle::rollback_disconnected_launch(report, producer);
        }
    });
}

fn complete_container_session_launch(
    index: ProfileId,
    session: &container_sessions::ContainerSession,
    identity_reservation: Option<profile_activity::RuntimeReservation>,
    activity: profile_activity::ProfileActivity,
    display_slot: String,
    mut display_worker: Option<DisplayWorker>,
    result: Result<container_sessions::LaunchReport, container_sessions::LaunchError>,
    sender: &Sender<CompositorMessage>,
    active: &mut Vec<ActiveContainerSession>,
    cleanup: &mut lifecycle::CleanupQueue,
) {
    debug_assert_eq!(activity.profile_id(), index);
    match result {
        Ok(mut report) => {
            log::info!(
                "Container session #{} started through {} on {} using display {}",
                index,
                report.runtime,
                report.host_socket,
                display_slot
            );
            container_mode::record_launch_success(index, &report);
            attach_container_logs(sender, index, &mut report);
            let audio_worker = report
                .audio_host_socket
                .take()
                .map(|socket| audio::AudioWorker::start(index, session.name.clone(), socket));
            active.push(ActiveContainerSession {
                instance_id: APPLICATION_INSTANCE_SEQUENCE.fetch_add(1, Ordering::Relaxed),
                profile_id: index,
                launched_session: session.clone(),
                owned_identity: report.identity,
                _profile_activity: activity,
                _identity_reservation: identity_reservation,
                started_at_unix_ms: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_millis())
                    .unwrap_or_default(),
                container_child: report.container_child,
                waypipe_child: report.waypipe_child,
                audio_worker,
                display_slot,
                display_worker,
                stopping_since: None,
                force_stop_offered: false,
            });
            sync_active_container_sessions(active);
        }
        Err(error) => {
            if let Some(worker) = display_worker.take() {
                session_lifecycle::queue_failed_launch_display_cleanup(
                    index,
                    display_slot,
                    worker,
                    identity_reservation,
                    activity,
                    cleanup,
                );
            }
            // A failed launch is not proof of ownership of an existing named container.
            // Child/relay startup paths must tear down only resources they created.
            if error.is_apple_container_transport_blocked() {
                log::info!("Container session #{} is blocked: {}", index, error);
            } else if error.is_container_already_running() {
                log::info!("Container session #{} is already running: {}", index, error);
            } else {
                log::error!("Container session #{} failed: {}", index, error);
            }
            container_mode::record_launch_failure(index, &error);
        }
    }
}

fn container_data_root() -> String {
    runtime_paths::apple_container_data_root()
        .display()
        .to_string()
}

fn available_disk_gib(path: &str) -> Option<f64> {
    diagnostics::filesystem_available_bytes(std::path::Path::new(path))
        .map(diagnostics::bytes_to_gib)
}

fn warn_low_container_disk_for_image_task(
    sender: &Sender<CompositorMessage>,
    runtime: &str,
    image: &str,
) {
    let root = container_data_root();
    if let Some(free_gib) = available_disk_gib(&root) {
        if free_gib < 8.0 {
            let line = format!(
                "Low disk space: {:.1}G free at {}. Image operations may fail.",
                free_gib, root
            );
            process_output::send(
                sender,
                line.len(),
                CompositorMessage::ContainerImagePullLog {
                    runtime: runtime.into(),
                    image: image.into(),
                    line,
                },
            );
        }
    }
}

fn image_pull_command(
    runtime: &str,
    image: String,
    platform: Option<&str>,
    scheme: Option<&str>,
) -> Result<(&'static str, Vec<String>), String> {
    let runtime_key = runtime.trim().to_ascii_lowercase();
    match runtime_key.as_str() {
        "container" | "apple" | "apple container" => {
            let mut args = vec![
                "image".into(),
                "pull".into(),
                "--progress".into(),
                "plain".into(),
            ];
            if let Some(scheme) = scheme {
                args.extend(["--scheme".into(), scheme.into()]);
            }
            if let Some(platform) = platform {
                args.extend(["--platform".into(), platform.into()]);
            }
            args.push(image);
            Ok(("container", args))
        }
        "docker" => {
            let mut args = vec!["pull".into()];
            if let Some(platform) = platform {
                args.extend(["--platform".into(), platform.into()]);
            }
            args.push(image);
            Ok(("docker", args))
        }
        "orb" | "orbstack" => Err(
            "OrbStack image pull uses its Docker-compatible context; select that destination instead."
                .into(),
        ),
        _ => Err("Unsupported runtime. Use `container` or `docker`.".into()),
    }
}

fn spawn_image_pull(
    sender: Sender<CompositorMessage>,
    runtime: String,
    image: String,
    platform: Option<String>,
    scheme: Option<String>,
) {
    std::thread::spawn(move || {
        warn_low_container_disk_for_image_task(&sender, &runtime, &image);
        let child_path = runtime_paths::build_child_path();
        let (command, args) = match image_pull_command(
            &runtime,
            image.clone(),
            platform.as_deref(),
            scheme.as_deref(),
        ) {
            Ok(command) => command,
            Err(status) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime,
                    image,
                    success: false,
                    status,
                });
                return;
            }
        };

        let Some(command_path) = runtime_paths::find_command_path(command, &child_path) else {
            let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                runtime,
                image,
                success: false,
                status: format!("Missing command `{}`.", command),
            });
            return;
        };

        let mut child = match std::process::Command::new(command_path)
            .env("PATH", &child_path)
            .args(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime,
                    image,
                    success: false,
                    status: format!("Failed to start image pull: {}", error),
                });
                return;
            }
        };

        if let Some(stdout) = child.stdout.take() {
            spawn_image_pull_reader(sender.clone(), runtime.clone(), image.clone(), stdout);
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_image_pull_reader(sender.clone(), runtime.clone(), image.clone(), stderr);
        }

        match child.wait() {
            Ok(status) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime,
                    image,
                    success: status.success(),
                    status: status.to_string(),
                });
            }
            Err(error) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime,
                    image,
                    success: false,
                    status: format!("Failed to wait for image pull: {}", error),
                });
            }
        }
    });
}

fn spawn_image_pull_reader<R>(
    sender: Sender<CompositorMessage>,
    runtime: String,
    image: String,
    reader: R,
) where
    R: Read + Send + 'static,
{
    std::thread::spawn(move || {
        for line in process_output::lines(reader) {
            match line {
                Ok(line) => {
                    process_output::send(
                        &sender,
                        line.len(),
                        CompositorMessage::ContainerImagePullLog {
                            runtime: runtime.clone(),
                            image: image.clone(),
                            line,
                        },
                    );
                }
                Err(error) => {
                    process_output::send(
                        &sender,
                        256,
                        CompositorMessage::ContainerImagePullLog {
                            runtime: runtime.clone(),
                            image: image.clone(),
                            line: format!("failed to read image pull output: {}", error),
                        },
                    );
                    break;
                }
            }
        }
    });
}

fn spawn_registry_login(
    sender: Sender<CompositorMessage>,
    server: String,
    username: String,
    password: String,
    scheme: Option<String>,
) {
    std::thread::spawn(move || {
        let action = format!("registry login {}", server);
        let child_path = runtime_paths::build_child_path();
        let Some(command_path) = runtime_paths::find_command_path("container", &child_path) else {
            let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                runtime: "apple".into(),
                action,
                success: false,
                status: "Missing command `container`.".into(),
            });
            return;
        };
        let args = registry_login_args(&server, &username, scheme.as_deref());

        let mut command = std::process::Command::new(command_path);
        command.env("PATH", &child_path).args(&args);
        let input = format!("{}\n", password).into_bytes();
        match runtime_commands::capture_with_input(
            command,
            input,
            std::time::Duration::from_secs(30),
        ) {
            Ok(output) => {
                for line in process_output::captured_lines(&output, std::slice::from_ref(&password))
                {
                    process_output::send(
                        &sender,
                        line.len(),
                        CompositorMessage::RuntimeSystemActionLog {
                            runtime: "apple".into(),
                            action: action.clone(),
                            line,
                        },
                    );
                }
                let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                    runtime: "apple".into(),
                    action,
                    success: output.status.success(),
                    status: output.status.to_string(),
                });
            }
            Err(error) => {
                let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                    runtime: "apple".into(),
                    action,
                    success: false,
                    status: format!("Failed to wait for registry login: {}", error),
                });
            }
        }
    });
}

fn registry_login_args(server: &str, username: &str, scheme: Option<&str>) -> Vec<String> {
    let mut args = vec![
        "registry".to_string(),
        "login".into(),
        "--password-stdin".into(),
        "--username".into(),
        username.into(),
    ];
    if let Some(scheme) = scheme {
        args.extend(["--scheme".into(), scheme.into()]);
    }
    args.push(server.into());
    args
}

fn spawn_image_load(sender: Sender<CompositorMessage>, path: String) {
    std::thread::spawn(move || {
        warn_low_container_disk_for_image_task(&sender, "load", &path);
        let child_path = runtime_paths::build_child_path();
        let Some(command_path) = runtime_paths::find_command_path("container", &child_path) else {
            let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                runtime: "load".into(),
                image: path,
                success: false,
                status: "Missing command `container`.".into(),
            });
            return;
        };

        let mut child = match image_load_command(&command_path, &child_path, &path)
            .and_then(|mut command| command.spawn())
        {
            Ok(child) => child,
            Err(error) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime: "load".into(),
                    image: path,
                    success: false,
                    status: format!("Failed to start image load: {}", error),
                });
                return;
            }
        };

        if let Some(stdout) = child.stdout.take() {
            spawn_image_pull_reader(sender.clone(), "load".into(), path.clone(), stdout);
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_image_pull_reader(sender.clone(), "load".into(), path.clone(), stderr);
        }

        match child.wait() {
            Ok(status) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime: "load".into(),
                    image: path,
                    success: status.success(),
                    status: status.to_string(),
                });
            }
            Err(error) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime: "load".into(),
                    image: path,
                    success: false,
                    status: format!("Failed to wait for image load: {}", error),
                });
            }
        }
    });
}

fn image_load_command(
    binary: &std::path::Path,
    child_path: &str,
    archive: &str,
) -> std::io::Result<std::process::Command> {
    let input = std::fs::File::open(archive)?;
    let metadata = input.metadata()?;
    if !metadata.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "OCI archive must be a regular file",
        ));
    }
    if let Some(available) = diagnostics::filesystem_available_bytes(&std::env::temp_dir())
        && available.saturating_sub(metadata.len()) < 8 * 1024 * 1024 * 1024
    {
        return Err(std::io::Error::other(
            "Not enough local disk space to stage this archive while keeping 8 GiB free",
        ));
    }
    // The runtime's image service may not be able to read external or protected volumes.
    // Its stdin import stages the archive locally and removes the staging file on completion.
    let mut command = std::process::Command::new(binary);
    command
        .env("PATH", child_path)
        .args(["image", "load"])
        .stdin(std::process::Stdio::from(input))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    Ok(command)
}

fn spawn_image_build(
    sender: Sender<CompositorMessage>,
    image: String,
    containerfile: String,
    context: String,
) {
    std::thread::spawn(move || {
        let child_path = runtime_paths::build_child_path();
        let Some(command_path) = runtime_paths::find_command_path("container", &child_path) else {
            let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                runtime: "build".into(),
                image,
                success: false,
                status: "Missing command `container`.".into(),
            });
            return;
        };

        if let Err(error) =
            container_sessions::preflight_apple_image_builder(&command_path, &child_path)
        {
            let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                runtime: "build".into(),
                image,
                success: false,
                status: error.to_string(),
            });
            return;
        }
        warn_low_container_disk_for_image_task(&sender, "build", &image);
        let args = [
            "build".to_string(),
            "--progress".to_string(),
            "plain".to_string(),
            "-f".to_string(),
            containerfile,
            "-t".to_string(),
            image.clone(),
            context,
        ];
        let mut child = match std::process::Command::new(command_path)
            .env("PATH", &child_path)
            .args(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime: "build".into(),
                    image,
                    success: false,
                    status: format!("Failed to start image build: {}", error),
                });
                return;
            }
        };

        if let Some(stdout) = child.stdout.take() {
            spawn_image_pull_reader(sender.clone(), "build".into(), image.clone(), stdout);
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_image_pull_reader(sender.clone(), "build".into(), image.clone(), stderr);
        }

        match child.wait() {
            Ok(status) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime: "build".into(),
                    image,
                    success: status.success(),
                    status: status.to_string(),
                });
            }
            Err(error) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime: "build".into(),
                    image,
                    success: false,
                    status: format!("Failed to wait for image build: {}", error),
                });
            }
        }
    });
}

fn spawn_apple_container_system_start(sender: Sender<CompositorMessage>) {
    std::thread::spawn(move || {
        let child_path = runtime_paths::build_child_path();
        let Some(command_path) = runtime_paths::find_command_path("container", &child_path) else {
            let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                runtime: "system".into(),
                image: "Apple Container".into(),
                success: false,
                status: "Missing command `container`.".into(),
            });
            return;
        };

        let mut child = match std::process::Command::new(command_path)
            .env("PATH", &child_path)
            .args(["system", "start"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime: "system".into(),
                    image: "Apple Container".into(),
                    success: false,
                    status: format!("Failed to start Apple Container system: {}", error),
                });
                return;
            }
        };

        if let Some(stdout) = child.stdout.take() {
            spawn_image_pull_reader(
                sender.clone(),
                "system".into(),
                "Apple Container".into(),
                stdout,
            );
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_image_pull_reader(
                sender.clone(),
                "system".into(),
                "Apple Container".into(),
                stderr,
            );
        }

        match child.wait() {
            Ok(status) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime: "system".into(),
                    image: "Apple Container".into(),
                    success: status.success(),
                    status: status.to_string(),
                });
            }
            Err(error) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime: "system".into(),
                    image: "Apple Container".into(),
                    success: false,
                    status: format!("Failed to wait for Apple Container system start: {}", error),
                });
            }
        }
    });
}

fn spawn_image_delete(sender: Sender<CompositorMessage>, runtime: String, image: String) {
    if let Some(error) = runtime_commands::action_targets::unpinned_resource_delete_error(&runtime)
    {
        let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
            runtime: format!("delete:{runtime}"),
            image,
            success: false,
            status: error.into(),
        });
        return;
    }
    std::thread::spawn(move || {
        let child_path = runtime_paths::build_child_path();
        let runtime_key = runtime.trim().to_ascii_lowercase();
        let operation_runtime = format!("delete:{runtime}");
        let (command, args): (&str, Vec<String>) = match runtime_key.as_str() {
            "container" | "apple" | "apple container" => (
                "container",
                vec!["image".into(), "delete".into(), image.clone()],
            ),
            _ => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime: operation_runtime,
                    image,
                    success: false,
                    status: "Unsupported runtime. Use `container` or `docker`.".into(),
                });
                return;
            }
        };

        let Some(command_path) = runtime_paths::find_command_path(command, &child_path) else {
            let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                runtime: operation_runtime,
                image,
                success: false,
                status: format!("Missing command `{}`.", command),
            });
            return;
        };

        let mut child = match std::process::Command::new(command_path)
            .env("PATH", &child_path)
            .args(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime: operation_runtime,
                    image,
                    success: false,
                    status: format!("Failed to start image delete: {}", error),
                });
                return;
            }
        };

        if let Some(stdout) = child.stdout.take() {
            spawn_image_pull_reader(
                sender.clone(),
                operation_runtime.clone(),
                image.clone(),
                stdout,
            );
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_image_pull_reader(
                sender.clone(),
                operation_runtime.clone(),
                image.clone(),
                stderr,
            );
        }

        match child.wait() {
            Ok(status) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime: operation_runtime,
                    image,
                    success: status.success(),
                    status: status.to_string(),
                });
            }
            Err(error) => {
                let _ = sender.send(CompositorMessage::ContainerImagePullFinished {
                    runtime: operation_runtime,
                    image,
                    success: false,
                    status: format!("Failed to wait for image delete: {}", error),
                });
            }
        }
    });
}

fn spawn_volume_delete(sender: Sender<CompositorMessage>, runtime: String, volume: String) {
    if let Some(error) = runtime_commands::action_targets::unpinned_resource_delete_error(&runtime)
    {
        let _ = sender.send(CompositorMessage::ContainerVolumeDeleteFinished {
            runtime,
            volume,
            success: false,
            status: error.into(),
        });
        return;
    }
    std::thread::spawn(move || {
        let child_path = runtime_paths::build_child_path();
        let runtime_key = runtime.trim().to_ascii_lowercase();
        let (command, args): (&str, Vec<String>) = match runtime_key.as_str() {
            "container" | "apple" | "apple container" => (
                "container",
                vec!["volume".into(), "delete".into(), volume.clone()],
            ),
            _ => {
                let _ = sender.send(CompositorMessage::ContainerVolumeDeleteFinished {
                    runtime,
                    volume,
                    success: false,
                    status: "Unsupported runtime. Use `container` or `docker`.".into(),
                });
                return;
            }
        };

        let Some(command_path) = runtime_paths::find_command_path(command, &child_path) else {
            let _ = sender.send(CompositorMessage::ContainerVolumeDeleteFinished {
                runtime,
                volume,
                success: false,
                status: format!("Missing command `{}`.", command),
            });
            return;
        };

        let mut child = match std::process::Command::new(command_path)
            .env("PATH", &child_path)
            .args(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                let _ = sender.send(CompositorMessage::ContainerVolumeDeleteFinished {
                    runtime,
                    volume,
                    success: false,
                    status: format!("Failed to start volume delete: {}", error),
                });
                return;
            }
        };

        if let Some(stdout) = child.stdout.take() {
            spawn_volume_delete_reader(sender.clone(), runtime.clone(), volume.clone(), stdout);
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_volume_delete_reader(sender.clone(), runtime.clone(), volume.clone(), stderr);
        }

        match child.wait() {
            Ok(status) => {
                let _ = sender.send(CompositorMessage::ContainerVolumeDeleteFinished {
                    runtime,
                    volume,
                    success: status.success(),
                    status: status.to_string(),
                });
            }
            Err(error) => {
                let _ = sender.send(CompositorMessage::ContainerVolumeDeleteFinished {
                    runtime,
                    volume,
                    success: false,
                    status: format!("Failed to wait for volume delete: {}", error),
                });
            }
        }
    });
}

fn spawn_volume_create(sender: Sender<CompositorMessage>, runtime: String, volume: String) {
    std::thread::spawn(move || {
        let child_path = runtime_paths::build_child_path();
        let runtime_key = runtime.trim().to_ascii_lowercase();
        let (command, args): (&str, Vec<String>) = match runtime_key.as_str() {
            "container" | "apple" | "apple container" => (
                "container",
                vec!["volume".into(), "create".into(), volume.clone()],
            ),
            "docker" => (
                "docker",
                vec!["volume".into(), "create".into(), volume.clone()],
            ),
            _ => {
                let _ = sender.send(CompositorMessage::ContainerVolumeCreateFinished {
                    runtime,
                    volume,
                    success: false,
                    status: "Unsupported runtime. Use `container` or `docker`.".into(),
                });
                return;
            }
        };

        let Some(command_path) = runtime_paths::find_command_path(command, &child_path) else {
            let _ = sender.send(CompositorMessage::ContainerVolumeCreateFinished {
                runtime,
                volume,
                success: false,
                status: format!("Missing command `{}`.", command),
            });
            return;
        };

        let mut child = match std::process::Command::new(command_path)
            .env("PATH", &child_path)
            .args(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                let _ = sender.send(CompositorMessage::ContainerVolumeCreateFinished {
                    runtime,
                    volume,
                    success: false,
                    status: format!("Failed to start volume create: {}", error),
                });
                return;
            }
        };

        if let Some(stdout) = child.stdout.take() {
            spawn_volume_create_reader(sender.clone(), runtime.clone(), volume.clone(), stdout);
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_volume_create_reader(sender.clone(), runtime.clone(), volume.clone(), stderr);
        }

        match child.wait() {
            Ok(status) => {
                let _ = sender.send(CompositorMessage::ContainerVolumeCreateFinished {
                    runtime,
                    volume,
                    success: status.success(),
                    status: status.to_string(),
                });
            }
            Err(error) => {
                let _ = sender.send(CompositorMessage::ContainerVolumeCreateFinished {
                    runtime,
                    volume,
                    success: false,
                    status: format!("Failed to wait for volume create: {}", error),
                });
            }
        }
    });
}

fn spawn_volume_create_reader<R>(
    sender: Sender<CompositorMessage>,
    runtime: String,
    volume: String,
    reader: R,
) where
    R: Read + Send + 'static,
{
    std::thread::spawn(move || {
        for line in process_output::lines(reader) {
            match line {
                Ok(line) => {
                    process_output::send(
                        &sender,
                        line.len(),
                        CompositorMessage::ContainerVolumeCreateLog {
                            runtime: runtime.clone(),
                            volume: volume.clone(),
                            line,
                        },
                    );
                }
                Err(error) => {
                    process_output::send(
                        &sender,
                        256,
                        CompositorMessage::ContainerVolumeCreateLog {
                            runtime: runtime.clone(),
                            volume: volume.clone(),
                            line: format!("failed to read volume create output: {}", error),
                        },
                    );
                    break;
                }
            }
        }
    });
}

fn spawn_volume_delete_reader<R>(
    sender: Sender<CompositorMessage>,
    runtime: String,
    volume: String,
    reader: R,
) where
    R: Read + Send + 'static,
{
    std::thread::spawn(move || {
        for line in process_output::lines(reader) {
            match line {
                Ok(line) => {
                    process_output::send(
                        &sender,
                        line.len(),
                        CompositorMessage::ContainerVolumeDeleteLog {
                            runtime: runtime.clone(),
                            volume: volume.clone(),
                            line,
                        },
                    );
                }
                Err(error) => {
                    process_output::send(
                        &sender,
                        256,
                        CompositorMessage::ContainerVolumeDeleteLog {
                            runtime: runtime.clone(),
                            volume: volume.clone(),
                            line: format!("failed to read volume delete output: {}", error),
                        },
                    );
                    break;
                }
            }
        }
    });
}

fn spawn_runtime_container_action(
    sender: Sender<CompositorMessage>,
    runtime: String,
    name: String,
    action: String,
    docker_target: Option<runtime_commands::action_targets::DockerDeleteTarget>,
) {
    if matches!(
        runtime.trim().to_ascii_lowercase().as_str(),
        "docker" | "orb" | "orbstack"
    ) {
        spawn_captured_docker_action(sender, runtime, name, action, docker_target);
        return;
    }
    if action == "restart"
        && matches!(
            runtime.trim().to_ascii_lowercase().as_str(),
            "apple" | "container"
        )
    {
        spawn_apple_runtime_container_restart(sender, runtime, name);
        return;
    }
    std::thread::spawn(move || {
        let child_path = runtime_paths::build_child_path();
        let Some((command, args)) = runtime_container_command(&runtime, &action, &name) else {
            let _ = sender.send(CompositorMessage::RuntimeContainerActionFinished {
                runtime,
                name,
                action,
                success: false,
                status: "Unsupported runtime action.".into(),
            });
            return;
        };

        let Some(command_path) = runtime_paths::find_command_path(command, &child_path) else {
            let _ = sender.send(CompositorMessage::RuntimeContainerActionFinished {
                runtime,
                name,
                action,
                success: false,
                status: format!("Missing command `{}`.", command),
            });
            return;
        };

        let mut child = match std::process::Command::new(command_path)
            .env("PATH", &child_path)
            .args(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                let _ = sender.send(CompositorMessage::RuntimeContainerActionFinished {
                    runtime,
                    name,
                    action,
                    success: false,
                    status: format!("Failed to start container action: {}", error),
                });
                return;
            }
        };

        if let Some(stdout) = child.stdout.take() {
            spawn_runtime_container_action_reader(
                sender.clone(),
                runtime.clone(),
                name.clone(),
                action.clone(),
                stdout,
            );
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_runtime_container_action_reader(
                sender.clone(),
                runtime.clone(),
                name.clone(),
                action.clone(),
                stderr,
            );
        }

        match child.wait() {
            Ok(status) => {
                let _ = sender.send(CompositorMessage::RuntimeContainerActionFinished {
                    runtime,
                    name,
                    action,
                    success: status.success(),
                    status: status.to_string(),
                });
            }
            Err(error) => {
                let _ = sender.send(CompositorMessage::RuntimeContainerActionFinished {
                    runtime,
                    name,
                    action,
                    success: false,
                    status: format!("Failed to wait for container action: {}", error),
                });
            }
        }
    });
}

fn spawn_runtime_container_delete(
    sender: Sender<CompositorMessage>,
    runtime: String,
    name: String,
    docker_target: Option<runtime_commands::action_targets::DockerDeleteTarget>,
) {
    if matches!(runtime.as_str(), "apple" | "container") {
        spawn_runtime_container_action(sender, runtime, name, "delete".into(), None);
        return;
    }
    spawn_captured_docker_action(sender, runtime, name, "delete".into(), docker_target);
}

fn spawn_captured_docker_action(
    sender: Sender<CompositorMessage>,
    runtime: String,
    name: String,
    action: String,
    docker_target: Option<runtime_commands::action_targets::DockerDeleteTarget>,
) {
    std::thread::spawn(move || {
        let result = docker_target.ok_or_else(|| {
            "Action refused: no captured Docker endpoint and immutable container ID. Reload the inventory.".to_string()
        }).and_then(|target| {
            let mut command = target.operation_command(&action)?;
            command.env("PATH", runtime_paths::build_child_path());
            runtime_commands::capture(command, runtime_commands::ACTION_TIMEOUT)
                .map_err(|error| error.to_string())
        });
        let (success, status) = match result {
            Ok(output) => {
                for line in process_output::captured_lines(&output, &[]) {
                    process_output::send(
                        &sender,
                        line.len(),
                        CompositorMessage::RuntimeContainerActionLog {
                            runtime: runtime.clone(),
                            name: name.clone(),
                            action: action.clone(),
                            line,
                        },
                    );
                }
                (output.status.success(), output.status.to_string())
            }
            Err(error) => (false, error),
        };
        let _ = sender.send(CompositorMessage::RuntimeContainerActionFinished {
            runtime,
            name,
            action,
            success,
            status,
        });
    });
}

fn runtime_container_command(
    runtime: &str,
    action: &str,
    name: &str,
) -> Option<(&'static str, Vec<String>)> {
    let runtime = runtime.trim().to_ascii_lowercase();
    match (runtime.as_str(), action) {
        ("apple" | "container", "start" | "stop") => {
            Some(("container", vec![action.into(), name.into()]))
        }
        ("apple" | "container", "delete") => Some((
            "container",
            vec!["delete".into(), "--force".into(), name.into()],
        )),
        // Docker lifecycle operations must use the captured endpoint and full ID.
        ("docker" | "orb" | "orbstack", _) => None,
        _ => None,
    }
}

fn spawn_apple_runtime_container_restart(
    sender: Sender<CompositorMessage>,
    runtime: String,
    name: String,
) {
    std::thread::spawn(move || {
        let child_path = runtime_paths::build_child_path();
        let Some(command_path) = runtime_paths::find_command_path("container", &child_path) else {
            let _ = sender.send(CompositorMessage::RuntimeContainerActionFinished {
                runtime,
                name,
                action: "restart".into(),
                success: false,
                status: "Missing command `container`.".into(),
            });
            return;
        };
        for phase in ["stop", "start"] {
            let mut command = std::process::Command::new(&command_path);
            command.env("PATH", &child_path).args([phase, &name]);
            let output = runtime_commands::capture(command, runtime_commands::ACTION_TIMEOUT);
            let output = match output {
                Ok(output) => output,
                Err(error) => {
                    let _ = sender.send(CompositorMessage::RuntimeContainerActionFinished {
                        runtime,
                        name,
                        action: "restart".into(),
                        success: false,
                        status: format!("Failed to {} Apple container: {}", phase, error),
                    });
                    return;
                }
            };
            for line in process_output::captured_lines(&output, &[]) {
                process_output::send(
                    &sender,
                    line.len(),
                    CompositorMessage::RuntimeContainerActionLog {
                        runtime: runtime.clone(),
                        name: name.clone(),
                        action: "restart".into(),
                        line: format!("{}: {}", phase, line),
                    },
                );
            }
            if !output.status.success() {
                let _ = sender.send(CompositorMessage::RuntimeContainerActionFinished {
                    runtime,
                    name,
                    action: "restart".into(),
                    success: false,
                    status: format!("container {} failed with {}", phase, output.status),
                });
                return;
            }
        }
        let _ = sender.send(CompositorMessage::RuntimeContainerActionFinished {
            runtime,
            name,
            action: "restart".into(),
            success: true,
            status: "stopped and started".into(),
        });
    });
}

fn spawn_runtime_container_action_reader<R>(
    sender: Sender<CompositorMessage>,
    runtime: String,
    name: String,
    action: String,
    reader: R,
) where
    R: Read + Send + 'static,
{
    std::thread::spawn(move || {
        for line in process_output::lines(reader) {
            match line {
                Ok(line) => {
                    process_output::send(
                        &sender,
                        line.len(),
                        CompositorMessage::RuntimeContainerActionLog {
                            runtime: runtime.clone(),
                            name: name.clone(),
                            action: action.clone(),
                            line,
                        },
                    );
                }
                Err(error) => {
                    process_output::send(
                        &sender,
                        256,
                        CompositorMessage::RuntimeContainerActionLog {
                            runtime: runtime.clone(),
                            name: name.clone(),
                            action: action.clone(),
                            line: format!("failed to read runtime container output: {}", error),
                        },
                    );
                    break;
                }
            }
        }
    });
}

fn spawn_runtime_system_action(sender: Sender<CompositorMessage>, runtime: String, action: String) {
    std::thread::spawn(move || {
        let child_path = runtime_paths::build_child_path();
        let runtime_key = runtime.trim().to_ascii_lowercase();
        let (command, args): (&str, Vec<&str>) = match runtime_key.as_str() {
            "apple" | "container" => ("container", vec!["system", action.as_str()]),
            "orb" | "orbstack" => ("orbctl", vec![action.as_str()]),
            _ => {
                let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                    runtime,
                    action,
                    success: false,
                    status: "Unsupported runtime system action.".into(),
                });
                return;
            }
        };
        if !matches!(action.as_str(), "start" | "stop") {
            let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                runtime,
                action,
                success: false,
                status: "Unsupported runtime system action.".into(),
            });
            return;
        }
        let Some(command_path) = runtime_paths::find_command_path(command, &child_path) else {
            let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                runtime,
                action,
                success: false,
                status: format!("Missing command `{}`.", command),
            });
            return;
        };

        let mut command = std::process::Command::new(&command_path);
        command.env("PATH", &child_path).args(args);
        let output = runtime_commands::capture(command, runtime_commands::ACTION_TIMEOUT);
        match output {
            Ok(output) => {
                for line in process_output::captured_lines(&output, &[]) {
                    process_output::send(
                        &sender,
                        line.len(),
                        CompositorMessage::RuntimeSystemActionLog {
                            runtime: runtime.clone(),
                            action: action.clone(),
                            line,
                        },
                    );
                }
                let mut success = output.status.success();
                let mut status = output.status.to_string();
                if success && matches!(runtime_key.as_str(), "orb" | "orbstack") {
                    match wait_for_orbstack_state(&command_path, &child_path, action == "start") {
                        Ok(observed) => status = observed,
                        Err(error) => {
                            success = false;
                            status = error;
                        }
                    }
                }
                let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                    runtime,
                    action,
                    success,
                    status,
                });
            }
            Err(error) => {
                let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                    runtime,
                    action,
                    success: false,
                    status: format!("Failed to run runtime action: {}", error),
                });
            }
        }
    });
}

fn spawn_runtime_machine_action(
    sender: Sender<CompositorMessage>,
    runtime: String,
    name: String,
    action: String,
) {
    std::thread::spawn(move || {
        let activity_action = format!("machine {} {}", action, name);
        if !matches!(
            runtime.trim().to_ascii_lowercase().as_str(),
            "orb" | "orbstack"
        ) || !matches!(action.as_str(), "start" | "stop" | "delete")
        {
            let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                runtime,
                action: activity_action,
                success: false,
                status: "Unsupported runtime machine action.".into(),
            });
            return;
        }

        let child_path = runtime_paths::build_child_path();
        let Some(command_path) = runtime_paths::find_command_path("orbctl", &child_path) else {
            let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                runtime,
                action: activity_action,
                success: false,
                status: "Missing command `orbctl`.".into(),
            });
            return;
        };
        let mut args = vec![action.clone()];
        if action == "delete" {
            args.push("--force".into());
        }
        args.push(name);
        let mut command = std::process::Command::new(command_path);
        command.env("PATH", &child_path).args(&args);
        match runtime_commands::capture(command, runtime_commands::ACTION_TIMEOUT) {
            Ok(output) => {
                for line in process_output::captured_lines(&output, &[]) {
                    process_output::send(
                        &sender,
                        line.len(),
                        CompositorMessage::RuntimeSystemActionLog {
                            runtime: runtime.clone(),
                            action: activity_action.clone(),
                            line,
                        },
                    );
                }
                let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                    runtime,
                    action: activity_action,
                    success: output.status.success(),
                    status: output.status.to_string(),
                });
            }
            Err(error) => {
                let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                    runtime,
                    action: activity_action,
                    success: false,
                    status: format!("Failed to run OrbStack machine action: {}", error),
                });
            }
        }
    });
}

fn wait_for_orbstack_state(
    command_path: &std::path::Path,
    child_path: &str,
    expected_running: bool,
) -> Result<String, String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    let mut last_status = "status unavailable".to_string();
    while std::time::Instant::now() < deadline {
        let mut command = std::process::Command::new(command_path);
        command.env("PATH", child_path).arg("status");
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        match runtime_commands::capture(command, remaining.min(std::time::Duration::from_secs(3))) {
            Ok(output) => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                let raw_status = [stdout.trim(), stderr.trim()]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join("; ");
                if parse_orbstack_running(&raw_status) == Some(expected_running) {
                    return Ok(format!(
                        "OrbStack is {}",
                        if expected_running {
                            "running"
                        } else {
                            "stopped"
                        }
                    ));
                }
                last_status = process_output::redaction::redact(&raw_status);
            }
            Err(error) => last_status = error.to_string(),
        }
        std::thread::sleep(
            deadline
                .saturating_duration_since(std::time::Instant::now())
                .min(std::time::Duration::from_millis(250)),
        );
    }
    Err(format!(
        "OrbStack did not reach the expected {} state: {}",
        if expected_running {
            "running"
        } else {
            "stopped"
        },
        last_status
    ))
}

fn parse_orbstack_running(status: &str) -> Option<bool> {
    let status = status.trim().to_ascii_lowercase();
    if status.contains("stopped") || status.contains("not running") {
        Some(false)
    } else if status.contains("running") {
        Some(true)
    } else {
        None
    }
}

fn spawn_docker_context_switch(sender: Sender<CompositorMessage>, name: String) {
    std::thread::spawn(move || {
        let child_path = runtime_paths::build_child_path();
        let action = format!("context use {}", name);
        let Some(command_path) = runtime_paths::find_command_path("docker", &child_path) else {
            let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                runtime: "docker".into(),
                action,
                success: false,
                status: "Missing command `docker`.".into(),
            });
            return;
        };
        let mut command = std::process::Command::new(command_path);
        command
            .env("PATH", &child_path)
            .args(["context", "use", &name]);
        let output = runtime_commands::capture(command, runtime_commands::ACTION_TIMEOUT);
        match output {
            Ok(output) => {
                for line in process_output::captured_lines(&output, &[]) {
                    process_output::send(
                        &sender,
                        line.len(),
                        CompositorMessage::RuntimeSystemActionLog {
                            runtime: "docker".into(),
                            action: action.clone(),
                            line,
                        },
                    );
                }
                let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                    runtime: "docker".into(),
                    action,
                    success: output.status.success(),
                    status: output.status.to_string(),
                });
            }
            Err(error) => {
                let _ = sender.send(CompositorMessage::RuntimeSystemActionFinished {
                    runtime: "docker".into(),
                    action,
                    success: false,
                    status: format!("Failed to switch Docker context: {}", error),
                });
            }
        }
    });
}

struct RuntimeDetailCommands {
    command: &'static str,
    info: Vec<String>,
    logs: Vec<String>,
    stats: Vec<String>,
}

fn runtime_detail_commands(runtime: &str, name: &str) -> Option<RuntimeDetailCommands> {
    match runtime.trim().to_ascii_lowercase().as_str() {
        "apple" | "container" => Some(RuntimeDetailCommands {
            command: "container",
            info: vec!["inspect".into(), name.into()],
            logs: vec!["logs".into(), "-n".into(), "20".into(), name.into()],
            stats: vec![
                "stats".into(),
                name.into(),
                "--no-stream".into(),
                "--format".into(),
                "table".into(),
            ],
        }),
        "docker" | "orb" | "orbstack" => Some(RuntimeDetailCommands {
            command: "docker",
            info: vec![
                "inspect".into(),
                "--format".into(),
                "Name: {{.Name}}\nImage: {{.Config.Image}}\nState: {{.State.Status}}\nCreated: {{.Created}}".into(),
                name.into(),
            ],
            logs: vec!["logs".into(), "--tail".into(), "20".into(), name.into()],
            stats: vec![
                "stats".into(),
                "--no-stream".into(),
                "--format".into(),
                "table {{.Name}}\t{{.CPUPerc}}\t{{.MemUsage}}\t{{.NetIO}}\t{{.BlockIO}}".into(),
                name.into(),
            ],
        }),
        _ => None,
    }
}

fn spawn_runtime_container_details(
    sender: Sender<CompositorMessage>,
    runtime: String,
    name: String,
) {
    std::thread::spawn(move || {
        let child_path = runtime_paths::build_child_path();
        let Some(commands) = runtime_detail_commands(&runtime, &name) else {
            let _ = sender.send(CompositorMessage::RuntimeContainerDetailsLoaded {
                runtime,
                name,
                info: Vec::new(),
                logs: Vec::new(),
                stats: Vec::new(),
                error: Some("Unsupported container runtime.".into()),
            });
            return;
        };
        let Some(command_path) = runtime_paths::find_command_path(commands.command, &child_path)
        else {
            let _ = sender.send(CompositorMessage::RuntimeContainerDetailsLoaded {
                runtime,
                name,
                info: Vec::new(),
                logs: Vec::new(),
                stats: Vec::new(),
                error: Some(format!("Missing command `{}`.", commands.command)),
            });
            return;
        };

        let (info, info_error) = runtime_detail_output(
            &command_path,
            &child_path,
            &commands.info,
            std::time::Duration::from_secs(3),
            8,
        );
        let (logs, logs_error) = runtime_detail_output(
            &command_path,
            &child_path,
            &commands.logs,
            std::time::Duration::from_secs(3),
            20,
        );
        let (stats, stats_error) = runtime_detail_output(
            &command_path,
            &child_path,
            &commands.stats,
            crate::apple_runtime::STATS_TIMEOUT,
            5,
        );
        let errors = [info_error, logs_error, stats_error]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        let _ = sender.send(CompositorMessage::RuntimeContainerDetailsLoaded {
            runtime,
            name,
            info,
            logs,
            stats,
            error: (!errors.is_empty()).then(|| errors.join("; ")),
        });
    });
}

fn runtime_detail_output(
    command: &std::path::Path,
    child_path: &str,
    args: &[String],
    timeout: std::time::Duration,
    max_lines: usize,
) -> (Vec<String>, Option<String>) {
    let mut process = std::process::Command::new(command);
    process.env("PATH", child_path).args(args);
    let output = runtime_commands::capture(process, timeout);
    let output = match output {
        Ok(output) => output,
        Err(error) => return (Vec::new(), Some(error.to_string())),
    };
    let mut lines = if args.first().is_some_and(|arg| arg == "inspect") {
        apple_inspect_summary(&output.stdout).unwrap_or_default()
    } else {
        Vec::new()
    };
    if lines.is_empty() {
        lines = String::from_utf8_lossy(&output.stdout)
            .lines()
            .chain(String::from_utf8_lossy(&output.stderr).lines())
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .take(max_lines)
            .map(|line| line.to_string())
            .collect::<Vec<_>>();
    }
    if lines.is_empty() {
        lines.push("No output returned.".into());
    }
    let error =
        (!output.status.success()).then(|| format!("command exited with {}", output.status));
    (lines, error)
}

fn apple_inspect_summary(output: &[u8]) -> Option<Vec<String>> {
    let value = serde_json::from_slice::<serde_json::Value>(output).ok()?;
    let item = value
        .as_array()
        .and_then(|items| items.first())
        .unwrap_or(&value);
    let configuration = item.get("configuration").unwrap_or(item);
    let status = item.get("status");
    let id = configuration
        .get("id")
        .or_else(|| item.get("id"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("unknown");
    let image = configuration
        .pointer("/image/reference")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("unknown");
    let state = status
        .and_then(|status| status.get("state"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("unknown");
    let os = configuration
        .pointer("/platform/os")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("linux");
    let architecture = configuration
        .pointer("/platform/architecture")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("unknown");
    let cpus = configuration
        .pointer("/resources/cpus")
        .and_then(serde_json::Value::as_u64)
        .map(|value| value.to_string())
        .unwrap_or_else(|| "auto".into());
    let memory = configuration
        .pointer("/resources/memoryInBytes")
        .and_then(serde_json::Value::as_u64)
        .map(|bytes| format!("{:.1} GiB", bytes as f64 / 1024.0 / 1024.0 / 1024.0))
        .unwrap_or_else(|| "auto".into());
    Some(vec![
        format!("ID: {}", id),
        format!("Image: {}", image),
        format!("State: {}", state),
        format!("Platform: {}/{}", os, architecture),
        format!("Resources: {} CPU · {}", cpus, memory),
    ])
}

fn applescript_string(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn open_runtime_container_terminal(runtime: &str, name: &str) -> Result<(), String> {
    let child_path = runtime_paths::build_child_path();
    let command = match runtime.trim().to_ascii_lowercase().as_str() {
        "apple" | "container" => "container",
        "docker" | "orb" | "orbstack" => "docker",
        _ => return Err(format!("Unsupported runtime `{}`.", runtime)),
    };
    let command_path = runtime_paths::find_command_path(command, &child_path)
        .ok_or_else(|| format!("Command `{}` was not found.", command))?;
    let terminal_command = format!(
        "{} exec -it {} sh -lc {}",
        runtime_paths::shell_single_quote(&command_path.display().to_string()),
        runtime_paths::shell_single_quote(name),
        runtime_paths::shell_single_quote("exec ${SHELL:-/bin/sh}")
    );
    let script = format!(
        "tell application \"Terminal\"\nactivate\ndo script \"{}\"\nend tell",
        applescript_string(&terminal_command)
    );
    std::process::Command::new("osascript")
        .arg("-e")
        .arg(script)
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn open_runtime_machine_terminal(runtime: &str, name: &str) -> Result<(), String> {
    if !matches!(
        runtime.trim().to_ascii_lowercase().as_str(),
        "orb" | "orbstack"
    ) {
        return Err(format!("Unsupported machine runtime `{}`.", runtime));
    }
    let child_path = runtime_paths::build_child_path();
    let command_path = runtime_paths::find_command_path("orbctl", &child_path)
        .ok_or_else(|| "Command `orbctl` was not found.".to_string())?;
    let terminal_command = format!(
        "{} run --machine {}",
        runtime_paths::shell_single_quote(&command_path.display().to_string()),
        runtime_paths::shell_single_quote(name)
    );
    let script = format!(
        "tell application \"Terminal\"\nactivate\ndo script \"{}\"\nend tell",
        applescript_string(&terminal_command)
    );
    std::process::Command::new("osascript")
        .arg("-e")
        .arg(script)
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn open_container_terminal(
    identity: &container_sessions::OwnedContainerIdentity,
) -> Result<(), String> {
    let command = format!(
        "{} exec -it {} sh -lc {}",
        runtime_paths::shell_single_quote(&identity.runtime_binary().to_string_lossy()),
        runtime_paths::shell_single_quote(identity.name()),
        runtime_paths::shell_single_quote("exec ${SHELL:-/bin/sh}")
    );
    let script = format!(
        "tell application \"Terminal\"\nactivate\ndo script \"{}\"\nend tell",
        applescript_string(&command)
    );
    std::process::Command::new("osascript")
        .arg("-e")
        .arg(script)
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[allow(deprecated)] // winit 0.30 compatibility path; ApplicationHandler migration is separate.
fn main() {
    if let Some(socket) = std::env::var_os("COCOA_WAY_ASKPASS_SOCKET") {
        let mut secret = String::new();
        let result = std::os::unix::net::UnixStream::connect(socket)
            .and_then(|mut stream| stream.read_to_string(&mut secret));
        match result {
            Ok(_) => {
                println!("{}", secret);
                return;
            }
            Err(_) => std::process::exit(1),
        }
    }

    if container_sessions::should_run_container_relay() {
        std::process::exit(container_sessions::run_container_relay_from_env());
    }

    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    if let Some(request) = command_line_request(&arguments) {
        print_command_line_request(request);
        return;
    }

    i18n::initialize();
    install_display_worker_panic_report();

    // Default filter: our code at INFO, smithay/wayland noise at WARN only.
    // Override with RUST_LOG env var.
    let filter = std::env::var("RUST_LOG").unwrap_or_else(|_| {
        "cocoa_way=info,smithay=warn,wayland_server=warn,wayland_client=warn".into()
    });
    let is_display_worker = std::env::var_os(DISPLAY_WORKER_SLOT_ENV).is_some();
    startup::initialize_logging(&filter, is_display_worker);
    if let Err(error) = startup::validate_home(std::env::var_os("HOME").as_deref()) {
        report_startup_failure(&error, is_display_worker);
        std::process::exit(1);
    }
    if let Err(error) = runtime_paths::configure_xkb_config_root() {
        report_startup_failure(&error, is_display_worker);
        std::process::exit(1);
    }
    if std::env::var_os(DISPLAY_WORKER_SLOT_ENV).is_none() {
        cleanup_stale_display_runtime_dirs();
    }
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            let error = format!("Could not initialize the macOS event loop: {error}");
            report_startup_failure(&error, is_display_worker);
            std::process::exit(1);
        }
    };
    macos_gestures::set_event_loop_proxy(event_loop.create_proxy());
    let event_proxy = event_loop.create_proxy();
    let mut event_handler = None;
    let startup_failed = std::rc::Rc::new(std::cell::Cell::new(false));
    let startup_failed_in_loop = startup_failed.clone();
    if let Err(error) = event_loop.run(move |event, target| {
        if event_handler.is_none() {
            if !matches!(event, Event::Resumed) {
                return;
            }
            match create_event_handler(target, event_proxy.clone()) {
                Ok(handler) => event_handler = Some(handler),
                Err(error) => {
                    startup_failed_in_loop.set(true);
                    report_startup_failure(&error, is_display_worker);
                    target.exit();
                    return;
                }
            }
        }
        if let Some(handler) = event_handler.as_mut() {
            handler(event, target);
        }
    }) {
        let error = format!("The macOS event loop stopped unexpectedly: {error}");
        report_startup_failure(&error, is_display_worker);
        std::process::exit(1);
    }
    if startup_failed.get() {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod display_slot_tests {
    use super::*;

    fn test_profile(name: &str) -> container_sessions::ContainerSession {
        let mut session: container_sessions::ContainerSession = toml::from_str(&format!(
            "name = '{name}'\nimage = 'test:latest'\ncommand = 'foot'\nruntime = 'container'"
        ))
        .unwrap();
        session.id = ProfileId::new().unwrap();
        session
    }

    #[test]
    fn stale_launch_generation_cannot_take_new_pending_resources() {
        let mut pending = HashMap::new();
        let index = ProfileId::new().unwrap();
        pending.insert(
            index,
            PendingProfileOperation {
                generation: 2,
                session: {
                    let mut session = test_profile("New");
                    session.id = index;
                    session
                },
                launch_requested: true,
                cancelled: false,
                _profile_activity: profile_activity::ProfileActivity::begin(index),
                identity_reservation: None,
            },
        );
        let mut workers = HashMap::from([(index, "new display worker")]);
        if current_operation(&pending, index, 1) {
            workers.remove(&index);
        }
        assert_eq!(workers.get(&index), Some(&"new display worker"));
        assert!(current_operation(&pending, index, 2));
        assert!(!current_operation(&pending, ProfileId::new().unwrap(), 2));
    }

    #[test]
    fn running_identity_does_not_change_when_profile_is_edited() {
        let mut configured = test_profile("Original");
        let launched = configured.clone();
        configured.name = "Another running profile".into();
        configured.runtime = "docker".into();
        assert_eq!(
            container_sessions::container_name(&launched),
            "cocoa-way-original"
        );
        assert!(container_sessions::terminal_command(&launched).contains("'cocoa-way-original'"));
        assert_ne!(
            container_sessions::terminal_command(&launched),
            container_sessions::terminal_command(&configured)
        );
    }

    #[test]
    fn image_load_passes_archive_bytes_without_a_daemon_visible_source_path() {
        use std::os::unix::fs::PermissionsExt;
        let archive = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(archive.path(), b"oci archive test bytes").unwrap();
        let directory = tempfile::tempdir().unwrap();
        let binary = directory.path().join("container");
        std::fs::write(&binary, "#!/bin/sh\nexec /bin/cat\n").unwrap();
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut command =
            image_load_command(&binary, "/usr/bin:/bin", archive.path().to_str().unwrap()).unwrap();
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["image", "load"]);
        let output = command.output().unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, b"oci archive test bytes");
    }

    #[test]
    fn image_load_rejects_missing_and_non_regular_inputs() {
        assert!(
            image_load_command(
                std::path::Path::new("container"),
                "/usr/bin:/bin",
                "/nonexistent/cocoa-way-test.tar",
            )
            .is_err()
        );
        let directory = tempfile::tempdir().unwrap();
        assert!(
            image_load_command(
                std::path::Path::new("container"),
                "/usr/bin:/bin",
                directory.path().to_str().unwrap(),
            )
            .is_err()
        );
    }

    #[test]
    fn apple_image_pull_uses_plain_progress_and_selected_transport_options() {
        let (command, args) = image_pull_command(
            "container",
            "docker.io/library/ubuntu:24.04".into(),
            Some("linux/arm64"),
            Some("https"),
        )
        .unwrap();
        assert_eq!(command, "container");
        assert_eq!(
            args,
            [
                "image",
                "pull",
                "--progress",
                "plain",
                "--scheme",
                "https",
                "--platform",
                "linux/arm64",
                "docker.io/library/ubuntu:24.04",
            ]
        );
    }

    #[test]
    fn apple_image_pull_leaves_registry_scheme_to_the_runtime_by_default() {
        let (_, args) = image_pull_command(
            "container",
            "docker.io/library/ubuntu:24.04".into(),
            None,
            None,
        )
        .unwrap();
        assert!(!args.iter().any(|argument| argument == "--scheme"));
    }

    #[test]
    fn docker_image_pull_uses_docker_platform_syntax() {
        let (command, args) = image_pull_command(
            "docker",
            "ghcr.io/example/gui:latest".into(),
            Some("linux/amd64"),
            Some("http"),
        )
        .unwrap();
        assert_eq!(command, "docker");
        assert_eq!(
            args,
            [
                "pull",
                "--platform",
                "linux/amd64",
                "ghcr.io/example/gui:latest",
            ]
        );
    }

    #[test]
    fn registry_login_keeps_the_password_out_of_process_arguments() {
        let args = registry_login_args("ghcr.io", "example", Some("https"));
        assert_eq!(
            args,
            [
                "registry",
                "login",
                "--password-stdin",
                "--username",
                "example",
                "--scheme",
                "https",
                "ghcr.io",
            ]
        );
        assert!(!args.iter().any(|arg| arg == "secret-token"));
    }

    fn session(name: &str, display: Option<&str>) -> container_sessions::ContainerSession {
        container_sessions::ContainerSession {
            id: ProfileId::new().unwrap(),
            name: name.into(),
            image: "example:latest".into(),
            runtime: "container".into(),
            display: display.map(str::to_owned),
            presentation: None,
            profile: None,
            app: None,
            command: Some("true".into()),
            socket: None,
            container_socket: None,
            waypipe_path: None,
            waypipe_compress: None,
            waypipe_threads: None,
            audio: false,
            runtime_args: Vec::new(),
            mounts: Vec::new(),
            env: Vec::new(),
        }
    }

    #[test]
    fn default_display_rejects_a_second_active_session() {
        let sessions = vec![session("first", Some("auto")), session("second", None)];
        assert_eq!(
            active_display_conflict_index(
                sessions[1].id,
                &sessions,
                [(sessions[0].id, "default".into())],
                false
            ),
            None
        );

        let sessions = vec![
            session("first", Some("auto")),
            session("second", Some("default")),
        ];
        assert_eq!(
            active_display_conflict_index(
                sessions[1].id,
                &sessions,
                [(sessions[0].id, "default".into())],
                false
            ),
            Some(sessions[0].id)
        );
    }

    #[test]
    fn pending_launch_and_cleanup_slots_participate_in_display_assignment() {
        let sessions = vec![
            session("first", Some("auto")),
            session("second", Some("auto")),
        ];
        let pending_display = HashMap::from([(sessions[0].id, "research".into())]);
        let pending_launch = HashMap::from([(sessions[1].id, "default".into())]);
        assert!(profile_display_pending(
            "research",
            &pending_display,
            &pending_launch
        ));
        assert!(profile_display_pending(
            "default",
            &pending_display,
            &pending_launch
        ));
        assert!(!profile_display_pending(
            "free",
            &pending_display,
            &pending_launch
        ));
        assert_eq!(
            choose_display_assignment(&sessions[0], true),
            DisplayAssignment::Dedicated("session-first".into())
        );
        assert_eq!(
            active_display_conflict_index(
                sessions[1].id,
                &sessions,
                [(sessions[0].id, "session-second".into())],
                true
            ),
            Some(sessions[0].id)
        );
    }

    #[test]
    fn managed_display_callbacks_cannot_complete_a_recreated_attempt() {
        let mut pending = HashMap::from([("research".to_string(), 10)]);
        pending.remove("research");
        pending.insert("research".into(), 11);
        assert!(!complete_managed_attempt(&mut pending, "research", 10));
        assert_eq!(pending.get("research"), Some(&11));
        assert!(complete_managed_attempt(&mut pending, "research", 11));
        assert!(!complete_managed_attempt(&mut pending, "research", 11));
    }

    #[test]
    fn automatic_managed_display_names_skip_pending_launches_and_cleanup() {
        let pending_display = HashMap::from([(ProfileId::new().unwrap(), "display-1".into())]);
        let pending_launch = HashMap::from([(ProfileId::new().unwrap(), "display-2".into())]);
        let mut cleanup = lifecycle::CleanupQueue::new(|| {});
        cleanup.enqueue(
            lifecycle::Key::Display("display-3".into()),
            (),
            |_| Ok(()),
            |_, _| {},
        );
        assert_eq!(
            next_managed_display_slot(
                &[],
                &HashMap::new(),
                &[],
                &pending_display,
                &pending_launch,
                &cleanup
            ),
            "display-4"
        );
        assert!(cleanup.finish(std::time::Duration::from_secs(1)));
    }

    #[test]
    fn relaunching_the_tracked_session_is_not_a_display_conflict() {
        let sessions = vec![session("first", Some("default"))];
        assert_eq!(
            active_display_conflict_index(
                sessions[0].id,
                &sessions,
                [(sessions[0].id, "default".into())],
                false
            ),
            None
        );
    }

    #[test]
    fn unsupported_display_does_not_claim_the_default_slot() {
        let sessions = vec![
            session("external", Some("external")),
            session("default", None),
        ];
        assert_eq!(
            active_display_conflict_index(
                sessions[0].id,
                &sessions,
                [(sessions[1].id, "default".into())],
                false
            ),
            None
        );
    }

    #[test]
    fn auto_display_uses_a_dedicated_worker_after_default_is_taken() {
        let auto = session("Second Desktop", Some("auto"));
        assert_eq!(
            choose_display_assignment(&auto, false),
            DisplayAssignment::Default
        );
        assert_eq!(
            choose_display_assignment(&auto, true),
            DisplayAssignment::Dedicated("session-second-desktop".into())
        );
    }

    #[test]
    fn named_display_is_stable_across_restarts() {
        let named = session("Desktop", Some("Research Window"));
        assert_eq!(
            choose_display_assignment(&named, false),
            DisplayAssignment::Dedicated("research-window".into())
        );
    }

    #[test]
    fn managed_display_names_are_stable_and_reserve_policy_keywords() {
        assert_eq!(
            normalize_managed_display_slot("Research Window").as_deref(),
            Ok("research-window")
        );
        for reserved in ["auto", "default", "dedicated"] {
            assert!(normalize_managed_display_slot(reserved).is_err());
        }
    }

    #[test]
    fn rootless_sessions_always_use_an_isolated_worker() {
        let mut rootless = session("Browser Window", Some("auto"));
        rootless.presentation = Some("rootless".into());

        assert_eq!(
            choose_display_assignment(&rootless, false),
            DisplayAssignment::Dedicated("rootless-browser-window".into())
        );
        assert_eq!(
            choose_display_assignment(&rootless, true),
            DisplayAssignment::Dedicated("rootless-browser-window".into())
        );
    }

    #[test]
    fn rootless_named_display_is_stable_and_namespaced() {
        let mut rootless = session("Browser", Some("Research Window"));
        rootless.presentation = Some("rootless".into());

        assert_eq!(
            choose_display_assignment(&rootless, false),
            DisplayAssignment::Dedicated("rootless-research-window".into())
        );
    }

    #[test]
    fn named_display_rejects_a_second_active_session() {
        let sessions = vec![
            session("Research", Some("Research Window")),
            session("Browser", Some("Research Window")),
        ];
        assert_eq!(
            active_display_conflict_index(
                sessions[1].id,
                &sessions,
                [(sessions[0].id, "research-window".into())],
                false
            ),
            Some(sessions[0].id)
        );
    }

    #[test]
    fn current_process_is_visible_to_display_worker_liveness_check() {
        assert!(process_exists(std::process::id()));
    }

    #[test]
    fn command_line_help_and_version_do_not_start_the_gui() {
        assert_eq!(
            command_line_request(&["--help".into()]),
            Some(CommandLineRequest::Help)
        );
        assert_eq!(
            command_line_request(&["-V".into()]),
            Some(CommandLineRequest::Version)
        );
        assert_eq!(command_line_request(&[]), None);
        assert_eq!(
            command_line_request(&["--check-environment".into()]),
            Some(CommandLineRequest::Environment)
        );
    }

    #[test]
    fn resumed_startup_registers_controls_without_opening_a_panel() {
        let source = include_str!("main.rs");
        let startup = source
            .split_once("\n            Event::Resumed => {")
            .unwrap()
            .1
            .split_once("\n            Event::Suspended => {")
            .unwrap()
            .0;
        assert!(startup.contains("menu_bar::setup_menu("));
        assert!(startup.contains("container_mode::set_event_sender(sender)"));
        assert!(!startup.contains("container_mode::show("));
    }

    #[test]
    fn display_runtime_parent_pid_supports_marker_and_legacy_directory() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir().unwrap();
        std::fs::set_permissions(directory.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::write(directory.path().join("display.parent"), "4242\n").unwrap();
        assert_eq!(display_runtime_parent_pid(directory.path()), Some(4242));
        assert_eq!(
            display_runtime_parent_pid(std::path::Path::new("/tmp/cwd-31337-8")),
            Some(31337)
        );
    }

    #[test]
    fn runtime_lifecycle_commands_use_the_native_cli() {
        assert_eq!(
            runtime_container_command("apple", "stop", "desktop"),
            Some(("container", vec!["stop".into(), "desktop".into()]))
        );
        assert_eq!(
            runtime_container_command("orbstack", "delete", "worker"),
            None
        );
        assert_eq!(
            runtime_container_command("docker", "restart", "desktop"),
            None
        );
    }

    #[test]
    fn runtime_detail_commands_match_each_cli() {
        let apple = runtime_detail_commands("container", "desktop").unwrap();
        assert_eq!(apple.command, "container");
        assert_eq!(apple.info, vec!["inspect", "desktop"]);
        assert_eq!(apple.logs, vec!["logs", "-n", "20", "desktop"]);
        assert!(apple.stats.iter().any(|arg| arg == "--no-stream"));

        let docker = runtime_detail_commands("orbstack", "desktop").unwrap();
        assert_eq!(docker.command, "docker");
        assert_eq!(docker.logs, vec!["logs", "--tail", "20", "desktop"]);
        assert!(docker.stats.iter().any(|arg| arg == "--format"));
    }

    #[test]
    fn apple_inspect_json_becomes_a_readable_summary() {
        let output = br#"[{"configuration":{"id":"desktop","image":{"reference":"example/gui:latest"},"platform":{"os":"linux","architecture":"arm64"},"resources":{"cpus":4,"memoryInBytes":4294967296}},"status":{"state":"running"}}]"#;
        let summary = apple_inspect_summary(output).unwrap();
        assert!(summary.iter().any(|line| line == "ID: desktop"));
        assert!(summary.iter().any(|line| line == "State: running"));
        assert!(summary.iter().any(|line| line.contains("4.0 GiB")));
    }

    #[test]
    fn orbstack_status_parser_distinguishes_stopped_from_running() {
        assert_eq!(parse_orbstack_running("Running"), Some(true));
        assert_eq!(parse_orbstack_running("Stopped"), Some(false));
        assert_eq!(
            parse_orbstack_running("OrbStack is not running"),
            Some(false)
        );
        assert_eq!(parse_orbstack_running("Unknown"), None);
    }
}

fn release_pressed_keys(state: &mut AppState, time: u32) {
    let Some(keyboard) = state.seat.get_keyboard() else {
        return;
    };
    for keycode in keyboard.pressed_keys() {
        keyboard.input(
            state,
            keycode,
            smithay::backend::input::KeyState::Released,
            SERIAL_COUNTER.next_serial(),
            time,
            |_, _, _| FilterResult::<()>::Forward,
        );
    }
}

fn activate_toplevel(
    state: &mut AppState,
    target_surface: Option<&smithay::reexports::wayland_server::protocol::wl_surface::WlSurface>,
) {
    let toplevels = state.toplevels.clone();
    for toplevel in toplevels {
        let active = target_surface == Some(toplevel.wl_surface());
        toplevel.with_pending_state(|pending| {
            use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State;
            if active {
                pending.states.set(State::Activated);
            } else {
                pending.states.unset(State::Activated);
            }
        });
        toplevel.send_configure();
    }
    if let Some(keyboard) = state.seat.get_keyboard() {
        keyboard.set_focus(state, target_surface.cloned(), SERIAL_COUNTER.next_serial());
    }
}

fn forward_keyboard_event(
    state: &mut AppState,
    keys: &mut input_policy::KeyTransitionReducer<winit::window::WindowId>,
    window: winit::window::WindowId,
    event: KeyEvent,
    time: u32,
) {
    let Some(scancode) = crate::keymap::map_key(event.physical_key) else {
        return;
    };
    let key_state = match event.state {
        ElementState::Pressed => smithay::backend::input::KeyState::Pressed,
        ElementState::Released => smithay::backend::input::KeyState::Released,
    };
    let keycode = smithay::input::keyboard::Keycode::from(scancode + 8);
    if let Some(keyboard) = state.seat.get_keyboard() {
        let has_focus = keyboard.current_focus().is_some();
        if !keys.key_with_focus(
            window,
            scancode,
            match event.state {
                ElementState::Pressed => input_policy::KeyTransition::Pressed,
                ElementState::Released => input_policy::KeyTransition::Released,
            },
            event.repeat,
            has_focus,
        ) {
            return;
        }
        let serial = SERIAL_COUNTER.next_serial();
        keyboard.input(state, keycode, key_state, serial, time, |_, _, _| {
            FilterResult::<()>::Forward
        });
        if has_focus && let Some(id) = state.trace_input {
            state.trace_forwarded = Some((id, u32::from(serial), time));
        }
    }
}

fn set_keyboard_owner(
    state: &mut AppState,
    keys: &mut input_policy::KeyTransitionReducer<winit::window::WindowId>,
    owner: Option<winit::window::WindowId>,
    time: u32,
) {
    if keys.owner() != owner {
        release_pressed_keys(state, time);
        let _ = keys.set_owner(owner);
    }
}

fn clear_pointer_focus(state: &mut AppState, time: u32) {
    if let Some(pointer) = state.seat.get_pointer() {
        if let Some(surface) = pointer.current_focus() {
            smithay::wayland::pointer_constraints::with_pointer_constraint::<AppState, _, _>(
                &surface,
                &pointer,
                |constraint| {
                    if let Some(constraint) = constraint {
                        constraint.deactivate();
                    }
                },
            );
        }
        for button in state.pointer_input.take_buttons() {
            pointer.button(
                state,
                &ButtonEvent {
                    button,
                    state: smithay::backend::input::ButtonState::Released,
                    serial: SERIAL_COUNTER.next_serial(),
                    time,
                },
            );
        }
        pointer.unset_grab(state, SERIAL_COUNTER.next_serial(), time);
        pointer.motion(
            state,
            None,
            &MotionEvent {
                location: pointer.current_location(),
                serial: SERIAL_COUNTER.next_serial(),
                time,
            },
        );
        pointer.frame(state);
    }
    state.pointer_input.clear_focus();
    state.drag_state = None;
    state.start_drag_request = None;
    state.refresh_native_cursor();
}

fn pointer_owner_window<'a>(
    owner: winit::window::WindowId,
    desktop: &'a winit::window::Window,
    rootless: &'a HashMap<winit::window::WindowId, presentation::RootlessWindow>,
) -> Option<&'a winit::window::Window> {
    if owner == desktop.id() {
        Some(desktop)
    } else {
        rootless
            .get(&owner)
            .map(|rootless| rootless.renderer.window.as_ref())
    }
}

fn release_pointer_lock(state: &mut AppState, window: &winit::window::Window) -> bool {
    let Some(grab) = state.pointer_input.native_grab().cloned() else {
        return true;
    };
    if let Some(pointer) = state.seat.get_pointer() {
        smithay::wayland::pointer_constraints::with_pointer_constraint::<AppState, _, _>(
            &grab.surface,
            &pointer,
            |constraint| {
                if let Some(constraint) = constraint {
                    constraint.deactivate();
                }
            },
        );
    }
    // macOS association is application-wide, so any surviving window can
    // restore it when the original owner was already destroyed.
    let result = window.set_cursor_grab(winit::window::CursorGrabMode::None);
    if let Err(error) = &result
        && state.pointer_input.status() != pointer_input::LockStatus::ReleaseFailed
    {
        log::warn!("Failed to release native pointer lock: {error}");
    }
    state.pointer_input.released(result.is_ok());
    state.refresh_native_cursor();
    result.is_ok()
}

fn reconcile_pointer_lock(
    state: &mut AppState,
    focused_owner: Option<winit::window::WindowId>,
    desktop: &winit::window::Window,
    rootless: &HashMap<winit::window::WindowId, presentation::RootlessWindow>,
) {
    use pointer_input::{ConstraintKind, ConstraintSnapshot, LockAction, LockStatus};
    use smithay::wayland::pointer_constraints::{PointerConstraint, with_pointer_constraint};
    let Some(pointer) = state.seat.get_pointer() else {
        return;
    };
    // Two passes allow a destroyed/recreated constraint to release the old
    // native grab before acquiring and activating the replacement.
    for _ in 0..2 {
        let actual = pointer.current_focus();
        let focus = state.pointer_input.focus().cloned();
        let window = focus
            .as_ref()
            .and_then(|focus| pointer_owner_window(focus.owner, desktop, rootless));
        let location = pointer.current_location();
        let local = focus
            .as_ref()
            .map(|focus| location - smithay::utils::Point::from(focus.origin));
        let (mut snapshot, in_constraint_region) =
            actual
                .as_ref()
                .map_or((ConstraintSnapshot::default(), false), |surface| {
                    with_pointer_constraint::<AppState, _, _>(surface, &pointer, |constraint| {
                        constraint.map_or((ConstraintSnapshot::default(), false), |constraint| {
                            let kind = match *constraint {
                                PointerConstraint::Locked(_) => ConstraintKind::Locked,
                                PointerConstraint::Confined(_) => ConstraintKind::Confined,
                            };
                            (
                                ConstraintSnapshot {
                                    kind,
                                    active: constraint.is_active(),
                                    ..Default::default()
                                },
                                local.is_some_and(|local| {
                                    constraint.region().is_none_or(|region| {
                                        region.contains((
                                            local.x.floor() as i32,
                                            local.y.floor() as i32,
                                        ))
                                    })
                                }),
                            )
                        })
                    })
                });
        if snapshot.kind == ConstraintKind::None && state.pointer_input.native_grab().is_none() {
            state.pointer_input.set_status(LockStatus::Idle);
            return;
        }
        if let Some(focus) = &focus
            && actual.as_ref() == Some(&focus.surface)
            && let Some(window) = window
        {
            let local = local.unwrap();
            let (live, in_region) = state.pointer_lock_region(&focus.surface, local, None);
            let origin_current = focus.owner != desktop.id()
                || state
                    .layout
                    .tile_for_surface(&focus.surface.id())
                    .is_some_and(|tile| {
                        focus.origin == (f64::from(tile.position.x), f64::from(tile.position.y))
                    });
            snapshot.live = live
                && origin_current
                && state.pointer_focus_origin_current()
                && window.is_visible() != Some(false);
            snapshot.in_region = in_region && in_constraint_region;
        }
        let owner = focused_owner.filter(|owner| {
            window.is_some_and(|window| window.id() == *owner && window.has_focus())
        });
        match state.pointer_input.action(owner, actual.as_ref(), snapshot) {
            LockAction::Release => {
                let grab_owner = state.pointer_input.native_grab().unwrap().owner;
                let window = pointer_owner_window(grab_owner, desktop, rootless).unwrap_or(desktop);
                if !release_pointer_lock(state, window) {
                    break;
                }
            }
            LockAction::ConfinementUnsupported => {
                if snapshot.active
                    && let Some(surface) = actual.as_ref()
                {
                    with_pointer_constraint::<AppState, _, _>(surface, &pointer, |constraint| {
                        if let Some(constraint) = constraint {
                            constraint.deactivate();
                        }
                    });
                }
                state
                    .pointer_input
                    .set_status(LockStatus::ConfinementUnsupported);
                break;
            }
            LockAction::Acquire => {
                let focus = focus.unwrap();
                let window = window.unwrap();
                let result = window.set_cursor_grab(winit::window::CursorGrabMode::Locked);
                let eligibility = input_policy::PointerLockEligibility {
                    focused: owner == Some(focus.owner),
                    in_region: snapshot.in_region,
                    live: snapshot.live,
                    native_acquired: result.is_ok(),
                };
                if !eligibility.can_activate() {
                    if state.pointer_input.status() != LockStatus::AcquisitionFailed {
                        log::warn!("Native pointer lock acquisition failed: {result:?}");
                    }
                    state.pointer_input.acquisition_failed();
                    break;
                }
                state.pointer_input.native_acquired(focus.clone());
                let activated = with_pointer_constraint::<AppState, _, _>(
                    &focus.surface,
                    &pointer,
                    |constraint| {
                        if let Some(constraint) = constraint
                            && matches!(*constraint, PointerConstraint::Locked(_))
                        {
                            constraint.activate();
                            true
                        } else {
                            false
                        }
                    },
                );
                if activated {
                    state.pointer_input.activated();
                    state.drag_state = None;
                    state.start_drag_request = None;
                    state.refresh_native_cursor();
                } else {
                    release_pointer_lock(state, window);
                }
                break;
            }
            LockAction::None => {
                if state.pointer_input.native_grab().is_none() {
                    if snapshot.active
                        && let Some(surface) = actual.as_ref()
                    {
                        with_pointer_constraint::<AppState, _, _>(
                            surface,
                            &pointer,
                            |constraint| {
                                if let Some(constraint) = constraint {
                                    constraint.deactivate();
                                }
                            },
                        );
                    }
                    if snapshot.kind == ConstraintKind::None {
                        state.pointer_input.set_status(LockStatus::Idle);
                    }
                }
                break;
            }
        }
    }
}

fn retire_input_window(
    state: &mut AppState,
    keys: &mut input_policy::KeyTransitionReducer<winit::window::WindowId>,
    window: &winit::window::Window,
    time: u32,
) {
    let owner = window.id();
    if state
        .pointer_input
        .native_grab()
        .is_some_and(|grab| grab.owner == owner)
    {
        release_pointer_lock(state, window);
    }
    // Smithay resets the cursor during motion(None). Retire native ownership
    // first so that reset cannot overwrite this client's explicit Hidden request.
    state.native_cursor_left_window(owner);
    if state
        .pointer_input
        .focus()
        .is_some_and(|focus| focus.owner == owner)
    {
        clear_pointer_focus(state, time);
    }
    state.pointer_input.forget_window(owner);
    if keys.owner() == Some(owner) {
        set_keyboard_owner(state, keys, None, time);
        if let Some(keyboard) = state.seat.get_keyboard() {
            keyboard.set_focus(state, None, SERIAL_COUNTER.next_serial());
        }
    }
}

fn prepare_pointer_focus(state: &mut AppState, window: &winit::window::Window, time: u32) {
    if !state.pointer_input.needs_focus_reset(window.id()) {
        return;
    }
    let old_owner = state.pointer_input.focus().map(|focus| focus.owner);
    if state
        .pointer_input
        .native_grab()
        .is_some_and(|grab| grab.owner != window.id())
    {
        release_pointer_lock(state, window);
    }
    if let Some(old_owner) = old_owner {
        state.native_cursor_left_window(old_owner);
    }
    clear_pointer_focus(state, time);
}

fn invalidate_pointer_window(state: &mut AppState, window: &winit::window::Window, time: u32) {
    if state
        .pointer_input
        .native_grab()
        .is_some_and(|grab| grab.owner == window.id())
    {
        release_pointer_lock(state, window);
        clear_pointer_focus(state, time);
    }
}

fn forward_relative_motion(
    state: &mut AppState,
    focused_owner: Option<winit::window::WindowId>,
    desktop: &winit::window::Window,
    rootless: &HashMap<winit::window::WindowId, presentation::RootlessWindow>,
    delta: (f64, f64),
    utime: u64,
) -> bool {
    let Some(pointer) = state.seat.get_pointer() else {
        return false;
    };
    let actual = pointer.current_focus();
    let Some(focus) = state
        .pointer_input
        .relative_focus(focused_owner, actual.as_ref())
        .cloned()
    else {
        return false;
    };
    let Some(window) = pointer_owner_window(focus.owner, desktop, rootless) else {
        return false;
    };
    let local = pointer.current_location() - smithay::utils::Point::from(focus.origin);
    if !window.has_focus()
        || window.is_visible() == Some(false)
        || !state.pointer_focus_origin_current()
        || !state.pointer_lock_region(&focus.surface, local, None).0
    {
        return false;
    }
    let points_per_logical = if focus.owner == desktop.id() {
        state.scale_factor / desktop.scale_factor()
    } else {
        1.0
    };
    let Some(delta) = pointer_input::relative_delta(delta, points_per_logical) else {
        return false;
    };
    pointer.relative_motion(
        state,
        Some((focus.surface, focus.origin.into())),
        &smithay::input::pointer::RelativeMotionEvent {
            delta: delta.into(),
            // Winit exposes one NSEvent-derived delta. This is an approximation,
            // not independently measured sensitivity-free hardware motion.
            delta_unaccel: delta.into(),
            utime,
        },
    );
    pointer.frame(state);
    true
}

fn rootless_pointer_motion(
    state: &mut AppState,
    rootless: &mut presentation::RootlessWindow,
    position: winit::dpi::PhysicalPosition<f64>,
    time: u32,
) {
    let pointer = state
        .seat
        .get_pointer()
        .expect("pointer seat is configured");
    if state.pointer_input.freezes_absolute() {
        return;
    }
    let logical = position.to_logical::<f64>(rootless.scale_factor);
    let location =
        smithay::utils::Point::<f64, smithay::utils::Logical>::from((logical.x, logical.y));
    let focus = presentation::surface_under(rootless, &state.popups, location)
        .or_else(|| Some((rootless.toplevel.wl_surface().clone(), (0.0, 0.0).into())));
    pointer.motion(
        state,
        focus.clone(),
        &MotionEvent {
            location,
            serial: SERIAL_COUNTER.next_serial(),
            time,
        },
    );
    state.record_pointer_motion(
        rootless.renderer.window.id(),
        focus,
        pointer.current_focus(),
    );
    pointer.frame(state);
    state.refresh_native_cursor();
    rootless.last_pointer = location;
}

fn refresh_rootless_pointer_focus(
    state: &mut AppState,
    rootless: &mut presentation::RootlessWindow,
    time: u32,
) {
    let physical =
        winit::dpi::LogicalPosition::new(rootless.last_pointer.x, rootless.last_pointer.y)
            .to_physical::<f64>(rootless.scale_factor);
    rootless_pointer_motion(state, rootless, physical, time);
}

fn window_refresh_millihertz(window: &winit::window::Window) -> Option<u32> {
    window
        .current_monitor()
        .and_then(|monitor| monitor.refresh_rate_millihertz())
}

fn sync_window_refresh(
    window_id: winit::window::WindowId,
    refresh: Option<u32>,
    window_clock: &mut frame_clock::FrameClock,
    cursor_owner: Option<winit::window::WindowId>,
    cursor_clock: &mut frame_clock::FrameClock,
) {
    window_clock.set_refresh_millihertz(refresh);
    if cursor_owner == Some(window_id) {
        cursor_clock.set_refresh_millihertz(Some(window_clock.refresh_millihertz()));
    }
}

#[cfg(test)]
mod input_refresh_tests {
    use super::{frame_clock::FrameClock, sync_window_refresh};
    use std::time::{Duration, Instant};
    use winit::window::WindowId;

    #[test]
    fn selected_window_refresh_updates_cursor_without_reentry() {
        let owner = WindowId::from(1_u64);
        for (old, new) in [(60_000, 120_000), (120_000, 60_000)] {
            let mut window = FrameClock::new(Some(old));
            let mut cursor = FrameClock::new(Some(old));
            let start = Instant::now();
            cursor.record_frame_started(start);
            sync_window_refresh(owner, Some(new), &mut window, Some(owner), &mut cursor);
            assert_eq!(window.refresh_millihertz(), new);
            assert_eq!(cursor.refresh_millihertz(), new);
            let period = Duration::from_nanos(1_000_000_000_000_u64.div_ceil(u64::from(new)));
            assert_eq!(cursor.next_due(start, true), Some(start + period));
            assert_eq!(cursor.next_due(start, false), None);
        }
    }

    #[test]
    fn another_windows_refresh_cannot_retime_the_active_cursor() {
        let owner = WindowId::from(1_u64);
        let other = WindowId::from(2_u64);
        let mut window = FrameClock::new(Some(60_000));
        let mut cursor = FrameClock::new(Some(60_000));
        sync_window_refresh(other, Some(120_000), &mut window, Some(owner), &mut cursor);
        assert_eq!(window.refresh_millihertz(), 120_000);
        assert_eq!(cursor.refresh_millihertz(), 60_000);
    }
}

fn dispatch_wayland_turn(
    display: &mut Display<AppState>,
    state: &mut AppState,
) -> std::io::Result<bool> {
    // Yield between requests and rotate clients; a slow handler is not preempted.
    display
        .backend()
        .dispatch_all_clients_with_budget(state, 128, std::time::Duration::from_millis(2), 8)
        .map(|outcome| outcome.more_pending)
}

fn flush_wayland_output(display: &mut Display<AppState>, source: &wayland_source::WaylandSource) {
    let mut clients = Vec::new();
    display
        .handle()
        .backend_handle()
        .with_all_clients(|id| clients.push(id));
    let mut blocked = Vec::new();
    for client in &clients {
        if let Err(error) = display.backend().flush(Some(client.clone())) {
            if error.kind() == std::io::ErrorKind::WouldBlock {
                blocked.push(client.clone());
            } else {
                log::debug!("Wayland output flush failed: {error}");
            }
        }
    }
    source.set_output_interest(&clients, &blocked);
}

fn rootless_pointer_button(
    state: &mut AppState,
    rootless: &presentation::RootlessWindow,
    button: winit::event::MouseButton,
    element_state: ElementState,
    time: u32,
) {
    let Some(button) = input_policy::evdev_mouse_button(button) else {
        return;
    };
    if element_state == ElementState::Pressed {
        activate_toplevel(state, Some(rootless.toplevel.wl_surface()));
    }
    let pointer = state
        .seat
        .get_pointer()
        .expect("pointer seat is configured");
    state
        .pointer_input
        .button(button, element_state == ElementState::Pressed);
    pointer.button(
        state,
        &ButtonEvent {
            button,
            state: match element_state {
                ElementState::Pressed => smithay::backend::input::ButtonState::Pressed,
                ElementState::Released => smithay::backend::input::ButtonState::Released,
            },
            serial: SERIAL_COUNTER.next_serial(),
            time,
        },
    );
    pointer.frame(state);
}

fn create_event_handler(
    target: &ActiveEventLoop,
    event_proxy: winit::event_loop::EventLoopProxy<()>,
) -> Result<impl FnMut(Event<()>, &ActiveEventLoop) + use<>, String> {
    let presentation_mode = presentation::PresentationMode::from_env();
    let display_worker_slot = std::env::var(DISPLAY_WORKER_SLOT_ENV).ok();
    let display_worker_parent = std::env::var(DISPLAY_WORKER_PARENT_ENV)
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|pid| *pid > 1);
    let runtime_dir = std::env::var_os(DISPLAY_WORKER_RUNTIME_ENV)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("cocoa-way"));
    startup::prepare_private_directory(&runtime_dir).map_err(|error| {
        format!("Could not prepare the private Wayland runtime directory '{}': {error}. Check its ownership, permissions, and available disk space.", runtime_dir.display())
    })?;
    let window_title = display_worker_slot
        .as_ref()
        .map(|slot| format!("Cocoa-Way - {}", slot))
        .unwrap_or_else(|| "Cocoa-Way".into());
    // winit 0.30 requires macOS windows to be created after the first Resumed event.
    let window_attributes = winit::window::Window::default_attributes()
        .with_title(window_title)
        .with_visible(startup::show_display_at_startup(
            display_worker_slot.is_some(),
            presentation_mode.is_rootless(),
            std::env::var(DISPLAY_WORKER_SHOW_ENV).as_deref() == Ok("1"),
        ))
        .with_inner_size(winit::dpi::LogicalSize::new(800.0f64, 600.0f64));
    let window = target
        .create_window(window_attributes)
        .map_err(|error| format!("failed to create the Cocoa-Way window: {error}"))?;
    let mut renderer = metal_renderer::MetalRenderer::new(window)
        .map_err(|error| format!("failed to initialize Metal rendering: {error}"))?;
    if !presentation_mode.is_rootless()
        && std::env::var("COCOA_WAY_NATIVE_FRAME_SOURCE").as_deref() == Ok("1")
    {
        renderer.enable_native_frame_source();
    }
    if let Err(error) = macos_gestures::install_swipe_recognizer(&renderer.window) {
        log::warn!("Three-finger swipe support is unavailable: {}", error);
    }
    info!("MetalRenderer created with Metal hardware rendering");
    let (latency_trace, mut trace_writer) = latency_trace::LatencyTrace::from_env()
        .map_err(|error| format!("could not start latency tracing: {error}"))?;
    renderer.set_trace(latency_trace.clone());
    let mut display = Display::<AppState>::new()
        .map_err(|error| format!("failed to initialize the Wayland display: {error}"))?;
    let display_handle = display.handle();
    let (loop_signal, loop_receiver) =
        event_loop_signal::channel::<CompositorMessage>(event_proxy.clone());
    let control_socket_path = if display_worker_slot.is_none() {
        let path = control_api::start(loop_signal.clone()).map_err(|error| format!(
            "Could not start Cocoa-Way's local control service: {error}. Close any other running copy of Cocoa-Way, or check the socket directory permissions."
        ))?;
        log::info!("Local control API listening on {}", path.display());
        Some(path)
    } else {
        None
    };
    if display_worker_slot.is_none() {
        diagnostics::start_resource_sampler();
    }
    let menu_signal = loop_signal.clone(); // separate sender for the menu bar
    // Use scale=1: clients render at physical pixel resolution (1600x1200).
    // This gives pixel-perfect 1:1 rendering instead of blurry 2x upscale.
    let mut state = AppState::new(
        &display_handle,
        1.0, // compositor scale=1: layout in physical pixels
        loop_signal,
        presentation_mode,
        renderer.window.inner_size().width,
        renderer.window.inner_size().height,
    )
    .map_err(|error| format!("Cocoa-Way input initialization failed: {error}"))?;
    state.latency_trace = latency_trace;
    if state.host_clipboard_enabled() {
        let clipboard_proxy = event_proxy.clone();
        state.set_host_clipboard_waker(std::sync::Arc::new(move || {
            let _ = clipboard_proxy.send_event(());
        }));
    }
    let initial_size = renderer.window.inner_size();
    let (initial_width, initial_height) = layout::sanitize_logical_size(
        f64::from(initial_size.width),
        f64::from(initial_size.height),
    );
    let initial_mode = smithay::output::Mode {
        size: (initial_width, initial_height).into(),
        refresh: frame_clock::FrameClock::new(window_refresh_millihertz(&renderer.window))
            .refresh_millihertz() as i32,
    };
    state.output.change_current_state(
        Some(initial_mode),
        Some(smithay::utils::Transform::Normal),
        Some(smithay::output::Scale::Integer(1)),
        Some((0, 0).into()),
    );
    state.output.set_preferred(initial_mode);
    unsafe {
        std::env::set_var("XDG_RUNTIME_DIR", &runtime_dir);
    }
    let listener = ListeningSocket::bind_auto("wayland", 1..10).map_err(|error| {
        format!(
            "failed to create a Wayland socket in '{}': {error}",
            runtime_dir.display()
        )
    })?;
    let socket_name = listener
        .socket_name()
        .ok_or_else(|| "the Wayland listener did not publish a socket name".to_string())?
        .to_string_lossy()
        .into_owned();
    info!("Wayland socket created: {:?}", socket_name);
    info!("XDG_RUNTIME_DIR set to: {:?}", runtime_dir);
    info!(
        "To run clients: export XDG_RUNTIME_DIR={:?} WAYLAND_DISPLAY={}",
        runtime_dir, socket_name
    );
    unsafe {
        std::env::set_var("WAYLAND_DISPLAY", &socket_name);
    }
    if let Some(ready_file) = std::env::var_os(DISPLAY_WORKER_READY_ENV) {
        let ready_file = std::path::PathBuf::from(ready_file);
        let temporary = ready_file.with_extension("tmp");
        let contents = format!("{}\n{}\n", runtime_dir.display(), socket_name);
        if let Err(error) = std::fs::write(&temporary, contents)
            .and_then(|()| std::fs::rename(&temporary, &ready_file))
        {
            log::error!("Failed to publish dedicated display readiness: {}", error);
        }
    }
    use std::os::fd::AsFd;
    let mut wayland_source = wayland_source::WaylandSource::new(
        display.as_fd(),
        listener,
        display_handle.clone(),
        event_proxy,
    )
    .map_err(|error| format!("failed to monitor Wayland readiness: {error}"))?;
    let mut hidpi_enabled = false;
    let mut desktop_background = desktop_background::DesktopBackground::default();

    // Will be installed in Event::Resumed (after winit's applicationDidFinishLaunching)
    let connections_for_menu = connections::load_connections();
    let container_sessions_for_menu = container_sessions::load_sessions();
    let container_event_signal = menu_signal.clone();
    let cleanup_signal = container_event_signal.clone();
    let mut lifecycle_cleanup = lifecycle::CleanupQueue::new(move || {
        let _ = cleanup_signal.try_send(CompositorMessage::LifecycleCleanupReady);
    });
    let mut pending_menu: Option<Sender<CompositorMessage>> = if display_worker_slot.is_some() {
        None
    } else {
        Some(menu_signal)
    };
    let mut active_container_sessions: Vec<ActiveContainerSession> = Vec::new();
    let mut active_classic_connections: Vec<ActiveClassicConnection> = Vec::new();
    let mut pending_profile_checks = HashSet::<ProfileId>::new();
    let mut pending_profile_operations = HashMap::<ProfileId, PendingProfileOperation>::new();
    let mut validated_launch_checks = HashMap::<ProfileId, container_sessions::CheckReport>::new();
    let mut pending_display_sessions: HashMap<ProfileId, String> = HashMap::new();
    let mut pending_launch_sessions: HashMap<ProfileId, String> = HashMap::new();
    let mut pending_launch_workers: HashMap<ProfileId, DisplayWorker> = HashMap::new();
    let mut managed_displays: Vec<ManagedDisplay> = Vec::new();
    let mut pending_managed_displays = HashMap::<String, u64>::new();
    let mut rootless_windows =
        HashMap::<winit::window::WindowId, presentation::RootlessWindow>::new();
    let mut rootless_clocks = HashMap::<winit::window::WindowId, frame_clock::FrameClock>::new();
    let mut pending_native_redraws = HashSet::<winit::window::WindowId>::new();
    let mut waiting_for_renderer = HashSet::<winit::window::WindowId>::new();
    let mut failed_redraw_retries = HashMap::<winit::window::WindowId, std::time::Instant>::new();
    let mut desktop_clock =
        frame_clock::FrameClock::new(window_refresh_millihertz(&renderer.window));
    let mut cursor_clock = frame_clock::FrameClock::new(Some(desktop_clock.refresh_millihertz()));
    // Like the clock, retain the last native content owner until another takes over.
    // Wayland focus may instead remain on an old surface during an implicit grab.
    let mut cursor_clock_owner = None;

    let mut last_mouse_pos =
        smithay::utils::Point::<f64, smithay::utils::Logical>::from((0.0, 0.0));
    let start_time = std::time::Instant::now();
    let maintenance_interval = std::time::Duration::from_secs(1);
    let mut next_maintenance = start_time;
    let mut last_layout_size: (i32, i32) = (0, 0); // track last logical size sent to layout
    let mut last_render_diagnostic = std::time::Instant::now() - std::time::Duration::from_secs(2);
    let mut blank_render_since: Option<std::time::Instant> = None;
    let mut perf_window_start = std::time::Instant::now();
    let mut perf_last_commits = state.commit_counter;
    let mut perf_last_redraws = 0u64;
    let mut perf_redraws = 0u64;
    let mut render_progress = render_progress::RenderProgress::default();
    let mut perf_late_redraws = 0u64;
    let mut perf_max_redraw_wait_ms = 0.0f64;
    let mut pending_redraw_since: Option<std::time::Instant> = None;
    let mut pending_input_sample: Option<(std::time::Instant, u64)> = None;
    let mut input_to_present_ms: Option<f64> = None;
    let mut last_parent_check = std::time::Instant::now();
    let mut key_transitions = input_policy::KeyTransitionReducer::default();
    let mut desktop_keyboard_focus = None;
    let mut reveal_first_desktop_client = !presentation_mode.is_rootless();
    Ok(move |event: Event<()>, target: &ActiveEventLoop| {
        if matches!(&event, Event::AboutToWait) {
            lifecycle_cleanup.poll();
        }
        if !matches!(&event, Event::LoopExiting)
            && let Some(error) = wayland_source.take_failure()
        {
            log::error!("Wayland readiness cannot continue safely: {error}");
            target.exit();
            return;
        }
        let input_trace = if state.latency_trace.enabled()
            && matches!(
                &event,
                Event::WindowEvent {
                    event: WindowEvent::KeyboardInput { .. }
                        | WindowEvent::MouseInput { .. }
                        | WindowEvent::CursorMoved { .. }
                        | WindowEvent::MouseWheel { .. },
                    ..
                } | Event::DeviceEvent {
                    event: DeviceEvent::MouseMotion { .. },
                    ..
                }
            ) {
            let id = latency_trace::next_id();
            state.latency_trace.record(
                latency_trace::Stage::HostNativeInput,
                latency_trace::Tags {
                    correlation_id: Some(latency_trace::Tag::U64(id)),
                    ..Default::default()
                },
            );
            Some(id)
        } else {
            None
        };
        state.trace_input = input_trace;
        state.trace_forwarded = None;
        if matches!(&event, Event::UserEvent(())) {
            state.poll_host_clipboard_results();
        }
        // Winit delivers pending redraws before AboutToWait. Drain ready commits
        // before rendering so an already-arrived update is not delayed a frame.
        if matches!(
            &event,
            Event::UserEvent(())
                | Event::WindowEvent {
                    event: WindowEvent::RedrawRequested,
                    ..
                }
        ) {
            // AboutToWait runs another bounded turn and schedules its continuation.
            if let Err(error) = dispatch_wayland_turn(&mut display, &mut state) {
                log::error!("Wayland dispatch cannot continue safely: {error}");
                target.exit();
                return;
            }
            state.request_pending_guest_clipboard();
            reconcile_pointer_lock(
                &mut state,
                key_transitions.owner(),
                &renderer.window,
                &rootless_windows,
            );
            state.refresh_native_cursor();
            flush_wayland_output(&mut display, &wayland_source);
            // Rearm only in AboutToWait. Replenishing proxy events here could
            // keep Winit's user-event drain busy forever before native redraws.
        }
        let input_event = matches!(
            &event,
            Event::WindowEvent {
                event: WindowEvent::KeyboardInput { .. }
                    | WindowEvent::MouseInput { .. }
                    | WindowEvent::CursorMoved { .. }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::PinchGesture { .. }
                    | WindowEvent::RotationGesture { .. }
                    | WindowEvent::Focused(_)
                    | WindowEvent::CursorLeft { .. },
                ..
            } | Event::DeviceEvent {
                event: DeviceEvent::MouseMotion { .. },
                ..
            }
        );
        let paste_press = match &event {
            Event::WindowEvent {
                event: WindowEvent::KeyboardInput { event, .. },
                ..
            } => {
                let mods = state
                    .seat
                    .get_keyboard()
                    .map(|keyboard| keyboard.modifier_state());
                crate::keymap::map_key(event.physical_key)
                    .zip(mods)
                    .is_some_and(|(key, mods)| {
                        input_policy::requests_clipboard_refresh(
                            key,
                            if event.state == ElementState::Pressed {
                                input_policy::KeyTransition::Pressed
                            } else {
                                input_policy::KeyTransition::Released
                            },
                            event.repeat,
                            mods.ctrl,
                            mods.logo,
                            mods.shift,
                        )
                    })
            }
            _ => false,
        };
        if paste_press
            || matches!(
                &event,
                Event::WindowEvent {
                    event: WindowEvent::Focused(true),
                    ..
                }
            )
        {
            state.refresh_host_clipboard();
        }
        for gesture in macos_gestures::drain_swipe_events() {
            let time = start_time.elapsed().as_millis() as u32;
            if macos_gestures::window_number(&renderer.window) == Some(gesture.window_number) {
                state.handle_swipe_gesture(gesture.delta, gesture.phase, time);
                continue;
            }
            if let Some(rootless) = rootless_windows.values_mut().find(|rootless| {
                macos_gestures::window_number(&rootless.renderer.window)
                    == Some(gesture.window_number)
            }) {
                if gesture.phase == winit::event::TouchPhase::Started {
                    refresh_rootless_pointer_focus(&mut state, rootless, time);
                }
                state.handle_swipe_gesture(gesture.delta, gesture.phase, time);
            }
        }
        let mut message_budget =
            event_turn::ControlWorkBudget::new(input_event, std::time::Instant::now());
        let mut profile_ownership_changed = false;
        // Only AboutToWait consumes control work. Device precursors/NewEvents
        // precede native input; UserEvent must yield out of Winit's proxy drain.
        while input_policy::admit_control_work(
            &event,
            &mut message_budget,
            std::time::Instant::now(),
        ) {
            let Ok(msg) = loop_receiver.try_recv() else {
                break;
            };
            container_event_signal.message_received();
            let msg = match msg {
                CompositorMessage::ProcessOutput { message, _permit } => *message,
                message => message,
            };
            let msg = match msg {
                CompositorMessage::ResumeContainerSession {
                    profile_id: index,
                    generation,
                } => {
                    if !current_operation(&pending_profile_operations, index, generation)
                        || pending_profile_operations[&index].cancelled
                    {
                        continue;
                    }
                    CompositorMessage::StartContainerSession(index)
                }
                CompositorMessage::StartContainerSessionIfCurrent {
                    profile_id: index,
                    signature,
                } => {
                    let target = container_sessions::ProfileActionTarget {
                        id: index,
                        signature,
                    };
                    if target
                        .resolve(&container_sessions::load_sessions())
                        .is_none()
                    {
                        let _ = container_event_signal.send(CompositorMessage::ReloadMenu);
                        log::warn!(
                            "Ignored a stale application menu item; select the updated profile."
                        );
                        continue;
                    }
                    CompositorMessage::StartContainerSession(index)
                }
                message => message,
            };
            // Publish once after the batch, including branches that continue early.
            profile_ownership_changed |= matches!(
                &msg,
                CompositorMessage::CheckContainerSession(_)
                    | CompositorMessage::StartContainerSession(_)
                    | CompositorMessage::ContainerSessionChecked { .. }
                    | CompositorMessage::DedicatedDisplayStarted { .. }
                    | CompositorMessage::DedicatedDisplayFailed { .. }
                    | CompositorMessage::ContainerSessionLaunchFinished { .. }
                    | CompositorMessage::StopContainerSession(_)
                    | CompositorMessage::ForceStopContainerSession(_)
                    | CompositorMessage::CreateManagedDisplay(_)
            );
            match msg {
                CompositorMessage::LifecycleCleanupReady => lifecycle_cleanup.poll(),
                CompositorMessage::ProcessOutput { .. } => {
                    unreachable!("output envelopes cannot be nested")
                }
                CompositorMessage::ResumeContainerSession { .. }
                | CompositorMessage::StartContainerSessionIfCurrent { .. } => {
                    unreachable!("launch messages are normalized above")
                }
                CompositorMessage::GuestClipboard {
                    generation,
                    pasteboard_change_count,
                    payload,
                } => {
                    state.install_guest_clipboard(generation, pasteboard_change_count, payload);
                }
                CompositorMessage::Maximize(max) => {
                    if desktop_background.is_active() {
                        if let Err(error) = desktop_background.restore(&renderer.window) {
                            log::warn!("Could not restore desktop role before maximizing: {error}");
                            continue;
                        }
                        menu_bar::set_desktop_background_active(false);
                    }
                    log::info!("Handling Maximize: {}", max);
                    renderer.window.set_maximized(max);
                }
                CompositorMessage::Fullscreen(full) => {
                    if desktop_background.is_active() {
                        if let Err(error) = desktop_background.restore(&renderer.window) {
                            log::warn!(
                                "Could not restore desktop role before full-screen: {error}"
                            );
                            continue;
                        }
                        menu_bar::set_desktop_background_active(false);
                    }
                    log::info!("Handling Fullscreen: {}", full);
                    if full {
                        renderer
                            .window
                            .set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
                    } else {
                        renderer.window.set_fullscreen(None);
                    }
                }
                CompositorMessage::StartupDiagnosticsFinished(report) => {
                    container_mode::finish_startup_diagnostics(report);
                }
                CompositorMessage::AppReleaseChecked { latest, fresh } => {
                    if display_worker_slot.is_none()
                        && !lifecycle_producers::GLOBAL.closing()
                        && let Some(mtm) = objc2_foundation::MainThreadMarker::new()
                    {
                        menu_bar::set_update(app_update::finish(latest, fresh), mtm);
                    }
                }
                CompositorMessage::AppleContainerUpdateAvailable(version) => {
                    if display_worker_slot.is_none()
                        && let Some(mtm) = objc2_foundation::MainThreadMarker::new()
                    {
                        apple_update_notice::present(&version, mtm);
                    }
                }
                CompositorMessage::OpenPanel(page) => menu_bar::open_panel(page),
                CompositorMessage::MachinesChanged => {
                    if let Some(mtm) = objc2_foundation::MainThreadMarker::new() {
                        menu_bar::refresh_machines(mtm);
                        container_mode::machines_changed();
                    }
                }
                CompositorMessage::ShowDefaultDisplay => {
                    if display_worker_slot.is_none() {
                        reveal_first_desktop_client = false;
                        if let Err(error) = desktop_background.restore(&renderer.window) {
                            log::warn!("Could not restore the desktop window: {error}");
                        }
                        menu_bar::set_desktop_background_active(desktop_background.is_active());
                        renderer.window.set_visible(true);
                        renderer.window.focus_window();
                    }
                }
                CompositorMessage::HideDefaultDisplay => {
                    if display_worker_slot.is_none() {
                        reveal_first_desktop_client = false;
                        retire_input_window(
                            &mut state,
                            &mut key_transitions,
                            &renderer.window,
                            start_time.elapsed().as_millis() as u32,
                        );
                        if let Err(error) = desktop_background.restore(&renderer.window) {
                            log::warn!("Could not restore desktop role before hiding: {error}");
                        }
                        menu_bar::set_desktop_background_active(desktop_background.is_active());
                        renderer.window.set_visible(false);
                    }
                }
                CompositorMessage::DesktopToplevelCreated => {
                    if reveal_first_desktop_client {
                        reveal_first_desktop_client = false;
                        renderer.window.set_visible(true);
                        renderer.window.request_redraw();
                        state.needs_redraw = true;
                    }
                }
                CompositorMessage::ToggleDesktopBackground => {
                    if !presentation_mode.is_rootless() {
                        retire_input_window(
                            &mut state,
                            &mut key_transitions,
                            &renderer.window,
                            start_time.elapsed().as_millis() as u32,
                        );
                        match desktop_background.toggle(&renderer.window) {
                            Ok(active) => log::info!("Interactive desktop background: {active}"),
                            Err(error) => log::warn!("Could not change desktop role: {error}"),
                        }
                        state.needs_redraw = true;
                        renderer.request_redraw();
                    } else {
                        log::warn!("Desktop background is available only for desktop presentation");
                    }
                    menu_bar::set_desktop_background_active(desktop_background.is_active());
                }
                CompositorMessage::RestoreDesktopWindow => {
                    if desktop_background.is_active() {
                        retire_input_window(
                            &mut state,
                            &mut key_transitions,
                            &renderer.window,
                            start_time.elapsed().as_millis() as u32,
                        );
                    }
                    if let Err(error) = desktop_background.restore(&renderer.window) {
                        log::warn!("Could not restore the desktop window: {error}");
                    }
                    menu_bar::set_desktop_background_active(desktop_background.is_active());
                    if !presentation_mode.is_rootless() {
                        renderer.window.set_visible(true);
                        renderer.window.focus_window();
                        state.needs_redraw = true;
                        renderer.request_redraw();
                    }
                }
                CompositorMessage::RootlessToplevelCreated(surface_id) => {
                    if !presentation_mode.is_rootless()
                        || rootless_windows
                            .values()
                            .any(|window| window.surface_id() == surface_id)
                    {
                        continue;
                    }
                    let Some(toplevel) = state
                        .toplevels
                        .iter()
                        .find(|toplevel| toplevel.wl_surface().id() == surface_id)
                        .cloned()
                    else {
                        continue;
                    };
                    // Clients that never negotiated xdg-decoration (GTK4: gnome-terminal, Files;
                    // Firefox) draw their own header bar; a native title bar on top doubles it.
                    // Hide it but keep the window titled: a borderless NSWindow can't be resized
                    // from its edges. Move requests already start a native drag.
                    use winit::platform::macos::WindowAttributesExtMacOS;
                    let client_side_decorations = !(toplevel.with_committed_state(|state| {
                        state.is_some_and(|state| state.decoration_mode.is_some())
                    }) || toplevel
                        .with_pending_state(|state| state.decoration_mode.is_some()));
                    let attributes = winit::window::Window::default_attributes()
                        .with_title(presentation::toplevel_title(&toplevel))
                        .with_titlebar_transparent(client_side_decorations)
                        .with_title_hidden(client_side_decorations)
                        .with_titlebar_buttons_hidden(client_side_decorations)
                        .with_fullsize_content_view(client_side_decorations)
                        .with_visible(true)
                        .with_inner_size(winit::dpi::LogicalSize::new(960.0f64, 720.0f64));
                    let rootless_renderer = target
                        .create_window(attributes)
                        .map_err(|error| error.to_string())
                        .and_then(metal_renderer::MetalRenderer::new);
                    match rootless_renderer {
                        Ok(mut rootless_renderer) => {
                            rootless_renderer.set_trace(state.latency_trace.clone());
                            if let Err(error) =
                                macos_gestures::install_swipe_recognizer(&rootless_renderer.window)
                            {
                                log::warn!(
                                    "Three-finger swipe support is unavailable for a rootless window: {}",
                                    error
                                );
                            }
                            rootless_renderer.window.set_visible(true);
                            rootless_renderer.window.request_redraw();
                            rootless_renderer.window.focus_window();
                            let scale_factor = rootless_renderer.window.scale_factor();
                            let size = rootless_renderer.window.inner_size();
                            presentation::configure_toplevel(
                                &toplevel,
                                size.width,
                                size.height,
                                scale_factor,
                                rootless_renderer.window.is_maximized(),
                                rootless_renderer.window.fullscreen().is_some(),
                            );
                            let window_id = rootless_renderer.window.id();
                            rootless_clocks.insert(
                                window_id,
                                frame_clock::FrameClock::new(window_refresh_millihertz(
                                    &rootless_renderer.window,
                                )),
                            );
                            pending_native_redraws.insert(window_id);
                            rootless_windows.insert(
                                window_id,
                                presentation::RootlessWindow {
                                    renderer: rootless_renderer,
                                    toplevel,
                                    scale_factor,
                                    last_pointer: (0.0, 0.0).into(),
                                    presented_once: false,
                                    last_geometry: None,
                                    last_render_metrics: None,
                                },
                            );
                            state.needs_redraw = true;
                            log::info!(
                                "Created rootless macOS window for surface {:?}",
                                surface_id
                            );
                        }
                        Err(error) => {
                            log::error!(
                                "Failed to create rootless window for {:?}: {}",
                                surface_id,
                                error
                            );
                            toplevel.send_close();
                        }
                    }
                }
                CompositorMessage::SurfaceDestroyed(surface_id) => {
                    renderer.evict_texture(&surface_id);
                    for window in rootless_windows.values_mut() {
                        window.renderer.evict_texture(&surface_id);
                    }
                }
                CompositorMessage::RootlessToplevelDestroyed(surface_id) => {
                    let removed_window_numbers = rootless_windows
                        .values()
                        .filter(|window| window.surface_id() == surface_id)
                        .filter_map(|window| macos_gestures::window_number(&window.renderer.window))
                        .collect::<Vec<_>>();
                    for window in rootless_windows
                        .values()
                        .filter(|window| window.surface_id() == surface_id)
                    {
                        retire_input_window(
                            &mut state,
                            &mut key_transitions,
                            &window.renderer.window,
                            start_time.elapsed().as_millis() as u32,
                        );
                    }
                    rootless_windows.retain(|_, window| window.surface_id() != surface_id);
                    for window_number in removed_window_numbers {
                        macos_gestures::uninstall_swipe_recognizer(window_number);
                    }
                }
                CompositorMessage::RootlessToplevelTitleChanged(surface_id) => {
                    if let Some(window) = rootless_windows
                        .values()
                        .find(|window| window.surface_id() == surface_id)
                    {
                        window
                            .renderer
                            .window
                            .set_title(&presentation::toplevel_title(&window.toplevel));
                    }
                }
                CompositorMessage::RootlessMaximize { surface, maximized } => {
                    if let Some(window) = rootless_windows
                        .values_mut()
                        .find(|window| window.surface_id() == surface)
                    {
                        if presentation::honor_rootless_maximize(window.presented_once, maximized) {
                            window.renderer.window.set_maximized(maximized);
                        } else {
                            let size = window.renderer.window.inner_size();
                            presentation::configure_toplevel(
                                &window.toplevel,
                                size.width,
                                size.height,
                                window.scale_factor,
                                false,
                                false,
                            );
                            log::info!(
                                "Deferred startup maximize for rootless surface {:?} to avoid an immediate full-screen SHM workload",
                                surface
                            );
                        }
                    }
                }
                CompositorMessage::RootlessFullscreen {
                    surface,
                    fullscreen,
                } => {
                    if let Some(window) = rootless_windows
                        .values()
                        .find(|window| window.surface_id() == surface)
                    {
                        window.renderer.window.set_fullscreen(if fullscreen {
                            Some(winit::window::Fullscreen::Borderless(None))
                        } else {
                            None
                        });
                    }
                }
                CompositorMessage::RootlessMinimize(surface) => {
                    if let Some(window) = rootless_windows
                        .values()
                        .find(|window| window.surface_id() == surface)
                    {
                        retire_input_window(
                            &mut state,
                            &mut key_transitions,
                            &window.renderer.window,
                            start_time.elapsed().as_millis() as u32,
                        );
                        window.renderer.window.set_minimized(true);
                    }
                }
                CompositorMessage::RootlessBeginMove(surface) => {
                    if !state.pointer_input.freezes_absolute()
                        && let Some(window) = rootless_windows
                            .values()
                            .find(|window| window.surface_id() == surface)
                        && let Err(error) = window.renderer.window.drag_window()
                    {
                        log::debug!("Native rootless window drag was rejected: {}", error);
                    }
                }
                CompositorMessage::ToggleHiDpi => {
                    invalidate_pointer_window(
                        &mut state,
                        &renderer.window,
                        start_time.elapsed().as_millis() as u32,
                    );
                    hidpi_enabled = !hidpi_enabled;
                    // Two modes:
                    //  • HiDPI (scale=2): configure clients at logical (800×600).
                    //    HiDPI-aware clients render 1600×1200 at buf_scale=2 → 1:1 sharp.
                    //  • Normal (scale=1): configure clients at physical (1600×1200).
                    //    All clients render 1600×1200 at buf_scale=1 → 1:1 sharp.
                    let sys_scale = renderer.window.scale_factor();
                    let new_scale = if hidpi_enabled { sys_scale } else { 1.0 };
                    state.scale_factor = new_scale;
                    state.set_native_cursor_point_scale(new_scale / sys_scale);
                    // Advertise new output scale to clients.
                    state.output.change_current_state(
                        None,
                        None,
                        Some(smithay::output::Scale::Integer(new_scale.round() as i32)),
                        None,
                    );
                    // Recalculate layout for new logical viewport.
                    let (log_w, log_h) =
                        layout::logical_size_from_physical(state.width, state.height, new_scale);
                    state.layout.set_view_size(log_w, log_h);
                    // Relayout sends new configure to every client.
                    for tile in state.layout.tiles.iter() {
                        tile.request_size();
                    }
                    renderer.request_redraw();
                    log::info!(
                        "Mode: {} (compositor scale={}, logical={}x{})",
                        if hidpi_enabled {
                            "HiDPI 2x"
                        } else {
                            "Normal 1x"
                        },
                        new_scale as i32,
                        log_w,
                        log_h
                    );
                }
                CompositorMessage::Connect(i) => {
                    log::info!("Connecting to machine #{}", i);
                    if let Some(conn) = connections::load_connections().get(i) {
                        let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_default();
                        let disp = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
                        if let Err(error) = start_classic_connection(
                            conn,
                            &rt,
                            &disp,
                            &mut active_classic_connections,
                        ) {
                            log::error!("Connection '{}' failed: {}", conn.name, error);
                            let mtm =
                                unsafe { objc2_foundation::MainThreadMarker::new_unchecked() };
                            menu_bar::show_connection_error(&error, mtm);
                        }
                    }
                }
                CompositorMessage::ConnectMachine(conn) => {
                    log::info!("Connecting to machine '{}'", conn.name);
                    let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_default();
                    let disp = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
                    if let Err(error) =
                        start_classic_connection(&conn, &rt, &disp, &mut active_classic_connections)
                    {
                        log::error!("Connection '{}' failed: {}", conn.name, error);
                        let mtm = unsafe { objc2_foundation::MainThreadMarker::new_unchecked() };
                        menu_bar::show_connection_error(&error, mtm);
                    }
                }
                CompositorMessage::ReloadMenu => {
                    let mtm = unsafe { objc2_foundation::MainThreadMarker::new_unchecked() };
                    menu_bar::setup_menu(
                        &connections::load_connections(),
                        &container_sessions::load_sessions(),
                        container_event_signal.clone(),
                        mtm,
                    );
                    log::info!("macOS menu bar reloaded");
                }
                CompositorMessage::DisconnectClassicConnections => {
                    log::info!(
                        "Disconnecting {} classic waypipe connection(s)",
                        active_classic_connections.len()
                    );
                    for connection in active_classic_connections.drain(..) {
                        session_lifecycle::queue_classic_child(
                            connection.child,
                            &mut lifecycle_cleanup,
                        );
                    }
                }
                CompositorMessage::CheckContainerSession(i) => {
                    log::info!("Checking container session #{}", i);
                    let activity = profile_activity::ProfileActivity::begin(i);
                    if !pending_profile_operations.contains_key(&i)
                        && pending_profile_checks.insert(i)
                    {
                        if let Some(session) = container_sessions::resolve_session(i).ok() {
                            let generation =
                                PROFILE_OPERATION_SEQUENCE.fetch_add(1, Ordering::Relaxed);
                            pending_profile_operations.insert(
                                i,
                                PendingProfileOperation {
                                    generation,
                                    session: session.clone(),
                                    launch_requested: false,
                                    cancelled: false,
                                    _profile_activity: activity,
                                    identity_reservation: None,
                                },
                            );
                            spawn_container_session_check(
                                i,
                                generation,
                                session,
                                false,
                                container_event_signal.clone(),
                            );
                        } else {
                            pending_profile_checks.remove(&i);
                        }
                    }
                }
                CompositorMessage::ContainerSessionChecked {
                    profile_id: index,
                    generation,
                    result,
                } => {
                    if !current_operation(&pending_profile_operations, index, generation) {
                        continue;
                    }
                    pending_profile_checks.remove(&index);
                    let operation = &pending_profile_operations[&index];
                    if operation.cancelled {
                        pending_profile_operations.remove(&index);
                        container_mode::record_launch_cancelled(
                            index,
                            "Launch cancelled; profile check finished without owned resources.",
                        );
                        continue;
                    }
                    let launch_after = operation.launch_requested;
                    let configured = container_sessions::resolve_session(index).ok();
                    if configured.is_none() {
                        pending_profile_operations.remove(&index);
                        continue;
                    }
                    if let Some(configured) = configured
                        && container_sessions::session_to_toml(&configured)
                            != container_sessions::session_to_toml(&operation.session)
                    {
                        let operation = pending_profile_operations.get_mut(&index).unwrap();
                        operation.session = configured.clone();
                        operation.identity_reservation = None;
                        operation.generation =
                            PROFILE_OPERATION_SEQUENCE.fetch_add(1, Ordering::Relaxed);
                        if launch_after && let Err(error) = operation.reserve_runtime() {
                            container_mode::record_launch_blocked(index, &error);
                            pending_profile_operations.remove(&index);
                            continue;
                        }
                        pending_profile_checks.insert(index);
                        spawn_container_session_check(
                            index,
                            operation.generation,
                            configured,
                            launch_after,
                            container_event_signal.clone(),
                        );
                        continue;
                    }
                    match result {
                        Ok(report) => {
                            container_mode::record_check_success(index, &report);
                            if launch_after {
                                container_mode::record_launch_progress(
                                    index,
                                    application_model::LaunchStep::CheckImage,
                                    "Runtime, image, command, and transport checks passed",
                                );
                                validated_launch_checks.insert(index, report);
                                let _ = container_event_signal.send(
                                    CompositorMessage::ResumeContainerSession {
                                        profile_id: index,
                                        generation,
                                    },
                                );
                            } else {
                                pending_profile_operations.remove(&index);
                            }
                        }
                        Err(error) => {
                            if error.is_apple_container_transport_blocked() {
                                log::info!("Container session #{} is blocked: {}", index, error);
                            } else {
                                log::warn!("Container session #{} check failed: {}", index, error);
                            }
                            container_mode::record_check_failure(index, &error);
                            if launch_after {
                                container_mode::record_launch_failure(index, &error);
                            }
                            pending_profile_operations.remove(&index);
                        }
                    }
                }
                CompositorMessage::StartContainerSession(i) => {
                    log::info!("Starting container session #{}", i);
                    let activity = profile_activity::ProfileActivity::begin(i);
                    let sessions = container_sessions::load_sessions();
                    if let Some(configured_session) =
                        sessions.iter().find(|session| session.id == i)
                    {
                        container_mode::ensure_launch_task(i, &configured_session.name);
                        if lifecycle_cleanup.session_busy(i) {
                            container_mode::record_launch_blocked(
                                i,
                                "Previous instance is still releasing its resources. Wait for cleanup before launching again.",
                            );
                            continue;
                        }
                        reap_exited_container_sessions(
                            &mut active_container_sessions,
                            &mut lifecycle_cleanup,
                        );
                        sync_active_container_sessions(&active_container_sessions);
                        if active_container_sessions
                            .iter()
                            .any(|active| active.profile_id == i)
                        {
                            if !pending_profile_checks.contains(&i) {
                                validated_launch_checks.remove(&i);
                                pending_profile_operations.remove(&i);
                            }
                            container_mode::record_launch_already_running(i);
                            continue;
                        }
                        if let Some(operation) = pending_profile_operations.get_mut(&i) {
                            if operation.cancelled {
                                container_mode::record_launch_blocked(
                                    i,
                                    "The cancelled launch is still releasing its resources. Wait for cleanup before launching again.",
                                );
                                continue;
                            }
                            if pending_profile_checks.contains(&i) {
                                if let Err(error) = operation.reserve_runtime() {
                                    container_mode::record_launch_blocked(i, &error);
                                    continue;
                                }
                                operation.launch_requested = true;
                                container_mode::record_launch_progress(
                                    i,
                                    application_model::LaunchStep::ValidateProfile,
                                    "Launch queued behind the profile check already in progress",
                                );
                                continue;
                            }
                        }
                        if pending_display_sessions.contains_key(&i)
                            || pending_launch_sessions.contains_key(&i)
                        {
                            log::info!(
                                "Container session #{} launch ignored because launch work is already pending",
                                i
                            );
                            continue;
                        }
                        let operation = pending_profile_operations.entry(i).or_insert_with(|| {
                            PendingProfileOperation {
                                generation: PROFILE_OPERATION_SEQUENCE
                                    .fetch_add(1, Ordering::Relaxed),
                                session: configured_session.clone(),
                                launch_requested: true,
                                cancelled: false,
                                _profile_activity: activity,
                                identity_reservation: None,
                            }
                        });
                        let generation = operation.generation;
                        let session = operation.session.clone();
                        if let Err(error) = operation.reserve_runtime() {
                            container_mode::record_launch_blocked(i, &error);
                            validated_launch_checks.remove(&i);
                            pending_profile_operations.remove(&i);
                            continue;
                        }
                        let Some(check) = validated_launch_checks.remove(&i) else {
                            pending_profile_checks.insert(i);
                            spawn_container_session_check(
                                i,
                                generation,
                                session.clone(),
                                true,
                                container_event_signal.clone(),
                            );
                            continue;
                        };
                        let mut launch_profiles = sessions.clone();
                        if let Some(configured) =
                            launch_profiles.iter_mut().find(|profile| profile.id == i)
                        {
                            *configured = session.clone();
                        }
                        if let Some(conflict_index) = active_display_conflict_index(
                            i,
                            &launch_profiles,
                            active_container_sessions
                                .iter()
                                .map(|active| (active.profile_id, active.display_slot.clone()))
                                .chain(
                                    pending_display_sessions
                                        .iter()
                                        .map(|(index, slot)| (*index, slot.clone())),
                                )
                                .chain(
                                    pending_launch_sessions
                                        .iter()
                                        .map(|(id, slot)| (*id, slot.clone())),
                                ),
                            lifecycle_cleanup.display_busy("default"),
                        ) {
                            let conflict_name = sessions
                                .iter()
                                .find(|session| session.id == conflict_index)
                                .map(|session| session.name.as_str())
                                .unwrap_or("another session");
                            let message = format!(
                                "The requested display is already used by '{}'. Stop that session or choose another display before launching.",
                                conflict_name
                            );
                            log::warn!("Container session #{} launch blocked: {}", i, message);
                            container_mode::record_launch_blocked(i, &message);
                            pending_profile_operations.remove(&i);
                            continue;
                        }
                        container_mode::record_launch_progress(
                            i,
                            application_model::LaunchStep::CreateContainer,
                            "Preparing the runtime instance identity, sockets, mounts, and environment",
                        );
                        container_mode::record_launch_progress(
                            i,
                            application_model::LaunchStep::AllocateDisplay,
                            "Resolving and reserving the target Cocoa-Way display",
                        );
                        let default_in_use = active_container_sessions
                            .iter()
                            .any(|active| active.display_slot == "default")
                            || profile_display_pending(
                                "default",
                                &pending_display_sessions,
                                &pending_launch_sessions,
                            )
                            || lifecycle_cleanup.display_busy("default");
                        let assignment = choose_display_assignment(&session, default_in_use);
                        let assigned_slot = match &assignment {
                            DisplayAssignment::Default => "default",
                            DisplayAssignment::Dedicated(slot) => slot.as_str(),
                        };
                        if lifecycle_cleanup.display_busy(assigned_slot) {
                            container_mode::record_launch_blocked(
                                i,
                                "This display is still releasing its previous resources. Wait for cleanup and retry.",
                            );
                            pending_profile_operations.remove(&i);
                            continue;
                        }
                        match assignment {
                            DisplayAssignment::Default => {
                                pending_launch_sessions.insert(i, "default".into());
                                spawn_container_session_on_display(
                                    i,
                                    generation,
                                    session.clone(),
                                    check,
                                    std::env::var("XDG_RUNTIME_DIR").unwrap_or_default(),
                                    std::env::var("WAYLAND_DISPLAY").unwrap_or_default(),
                                    "default".into(),
                                    container_event_signal.clone(),
                                );
                            }
                            DisplayAssignment::Dedicated(slot) => {
                                if pending_managed_displays.contains_key(&slot) {
                                    let message = format!(
                                        "Managed display '{}' is still starting. Wait for it to become ready, then launch this session again.",
                                        slot
                                    );
                                    container_mode::record_launch_blocked(i, &message);
                                    pending_profile_operations.remove(&i);
                                } else if let Some(managed) =
                                    managed_displays.iter().find(|display| display.slot == slot)
                                {
                                    pending_launch_sessions.insert(i, slot.clone());
                                    spawn_container_session_on_display(
                                        i,
                                        generation,
                                        session.clone(),
                                        check,
                                        managed.runtime_dir.clone(),
                                        managed.display.clone(),
                                        slot,
                                        container_event_signal.clone(),
                                    );
                                } else {
                                    validated_launch_checks.insert(i, check);
                                    pending_display_sessions.insert(i, slot.clone());
                                    spawn_display_worker_async(
                                        i,
                                        generation,
                                        slot,
                                        session.presentation_mode(),
                                        container_event_signal.clone(),
                                    );
                                }
                            }
                        }
                    }
                }
                CompositorMessage::DedicatedDisplayStarted {
                    profile_id: index,
                    generation,
                    display_slot,
                    runtime_dir,
                    display,
                    worker_child,
                    worker_runtime_dir,
                } => {
                    let display_worker = DisplayWorker {
                        child: worker_child,
                        runtime_dir: worker_runtime_dir,
                    };
                    if !current_operation(&pending_profile_operations, index, generation)
                        || pending_display_sessions.get(&index).map(String::as_str)
                            != Some(display_slot.as_str())
                    {
                        log::info!(
                            "Discarding dedicated display '{}' for cancelled session #{}",
                            display_slot,
                            index
                        );
                        queue_display_cleanup(
                            display_worker,
                            display_slot,
                            false,
                            &mut lifecycle_cleanup,
                        );
                        continue;
                    }
                    pending_display_sessions.remove(&index);
                    if pending_profile_operations[&index].cancelled {
                        validated_launch_checks.remove(&index);
                        let operation = pending_profile_operations.remove(&index);
                        queue_launch_cleanup(
                            index,
                            display_slot,
                            None,
                            Some(display_worker),
                            operation,
                            &mut lifecycle_cleanup,
                        );
                        continue;
                    }

                    if lifecycle_cleanup.display_busy(&display_slot)
                        || profile_display_pending(
                            &display_slot,
                            &pending_display_sessions,
                            &pending_launch_sessions,
                        )
                        || pending_managed_displays.contains_key(&display_slot)
                        || managed_displays
                            .iter()
                            .any(|display| display.slot == display_slot)
                    {
                        container_mode::record_launch_blocked(
                            index,
                            "The dedicated display slot is reserved by another launch or cleanup. Retry after it finishes.",
                        );
                        validated_launch_checks.remove(&index);
                        let operation = pending_profile_operations.remove(&index);
                        queue_launch_cleanup(
                            index,
                            display_slot,
                            None,
                            Some(display_worker),
                            operation,
                            &mut lifecycle_cleanup,
                        );
                        continue;
                    }

                    reap_exited_container_sessions(
                        &mut active_container_sessions,
                        &mut lifecycle_cleanup,
                    );
                    sync_active_container_sessions(&active_container_sessions);
                    if active_container_sessions
                        .iter()
                        .any(|active| active.profile_id == index)
                    {
                        container_mode::record_launch_already_running(index);
                        validated_launch_checks.remove(&index);
                        let operation = pending_profile_operations.remove(&index);
                        queue_launch_cleanup(
                            index,
                            display_slot,
                            None,
                            Some(display_worker),
                            operation,
                            &mut lifecycle_cleanup,
                        );
                        continue;
                    }
                    if let Some(conflict) = active_container_sessions
                        .iter()
                        .find(|active| active.display_slot == display_slot)
                    {
                        let conflict_name = conflict.launched_session.name.as_str();
                        let message = format!(
                            "The dedicated display '{}' became occupied by '{}'. Stop that session or launch again with another display.",
                            display_slot, conflict_name
                        );
                        container_mode::record_launch_blocked(index, &message);
                        validated_launch_checks.remove(&index);
                        let operation = pending_profile_operations.remove(&index);
                        queue_launch_cleanup(
                            index,
                            display_slot,
                            None,
                            Some(display_worker),
                            operation,
                            &mut lifecycle_cleanup,
                        );
                        continue;
                    }

                    let session = pending_profile_operations[&index].session.clone();
                    let Some(check) = validated_launch_checks.remove(&index) else {
                        container_mode::record_launch_blocked(
                            index,
                            "The validated launch context expired. Launch the application again.",
                        );
                        let operation = pending_profile_operations.remove(&index);
                        queue_launch_cleanup(
                            index,
                            display_slot,
                            None,
                            Some(display_worker),
                            operation,
                            &mut lifecycle_cleanup,
                        );
                        continue;
                    };
                    pending_launch_workers.insert(index, display_worker);
                    pending_launch_sessions.insert(index, display_slot.clone());
                    spawn_container_session_on_display(
                        index,
                        generation,
                        session.clone(),
                        check,
                        runtime_dir,
                        display,
                        display_slot,
                        container_event_signal.clone(),
                    );
                }
                CompositorMessage::DedicatedDisplayFailed {
                    profile_id: index,
                    generation,
                    display_slot,
                    error,
                } => {
                    if !current_operation(&pending_profile_operations, index, generation)
                        || pending_display_sessions.get(&index).map(String::as_str)
                            != Some(display_slot.as_str())
                    {
                        continue;
                    }
                    pending_display_sessions.remove(&index);
                    validated_launch_checks.remove(&index);
                    let cancelled = pending_profile_operations
                        .remove(&index)
                        .is_some_and(|operation| operation.cancelled);
                    if cancelled {
                        container_mode::record_launch_cancelled(
                            index,
                            "Launch cancelled; failed display startup left no owned resources.",
                        );
                        continue;
                    }
                    log::error!(
                        "Container session #{} dedicated display '{}' failed: {}",
                        index,
                        display_slot,
                        error
                    );
                    container_mode::record_launch_blocked(index, &error);
                }
                CompositorMessage::ContainerSessionLaunchProgress {
                    profile_id: index,
                    generation,
                    step,
                    detail,
                } => {
                    if !current_operation(&pending_profile_operations, index, generation)
                        || pending_profile_operations[&index].cancelled
                    {
                        continue;
                    }
                    container_mode::record_launch_progress(index, step, &detail);
                }
                CompositorMessage::ContainerSessionLaunchFinished {
                    profile_id: index,
                    generation,
                    display_slot,
                    result,
                } => {
                    if !current_operation(&pending_profile_operations, index, generation)
                        || pending_launch_sessions.get(&index).map(String::as_str)
                            != Some(display_slot.as_str())
                    {
                        queue_launch_cleanup(
                            index,
                            display_slot,
                            result.ok(),
                            None,
                            None,
                            &mut lifecycle_cleanup,
                        );
                        continue;
                    }
                    pending_launch_sessions.remove(&index);
                    let display_worker = pending_launch_workers.remove(&index);
                    let operation = pending_profile_operations.remove(&index).unwrap();
                    if operation.cancelled {
                        queue_launch_cleanup(
                            index,
                            display_slot,
                            result.ok(),
                            display_worker,
                            Some(operation),
                            &mut lifecycle_cleanup,
                        );
                        continue;
                    }
                    let show_default_display = display_slot == "default" && result.is_ok();
                    complete_container_session_launch(
                        index,
                        &operation.session,
                        operation.identity_reservation,
                        operation._profile_activity,
                        display_slot,
                        display_worker,
                        result,
                        &container_event_signal,
                        &mut active_container_sessions,
                        &mut lifecycle_cleanup,
                    );
                    if show_default_display {
                        renderer.window.set_visible(true);
                        renderer.window.focus_window();
                        renderer.window.request_redraw();
                        state.needs_redraw = true;
                    }
                }
                CompositorMessage::CreateManagedDisplay(requested_slot) => {
                    reap_exited_managed_displays(
                        &mut managed_displays,
                        &mut active_container_sessions,
                        &mut lifecycle_cleanup,
                    );
                    let slot = if let Some(requested_slot) = requested_slot {
                        requested_slot
                    } else {
                        next_managed_display_slot(
                            &managed_displays,
                            &pending_managed_displays,
                            &active_container_sessions,
                            &pending_display_sessions,
                            &pending_launch_sessions,
                            &lifecycle_cleanup,
                        )
                    };
                    if pending_managed_displays.contains_key(&slot)
                        || profile_display_pending(
                            &slot,
                            &pending_display_sessions,
                            &pending_launch_sessions,
                        )
                        || lifecycle_cleanup.display_busy(&slot)
                        || managed_displays.iter().any(|display| display.slot == slot)
                        || active_container_sessions
                            .iter()
                            .any(|session| session.display_slot == slot)
                    {
                        container_mode::record_managed_display_failure(
                            &slot,
                            "This display slot is already starting or in use.",
                        );
                        continue;
                    }
                    let generation = DISPLAY_WORKER_SEQUENCE.fetch_add(1, Ordering::Relaxed);
                    pending_managed_displays.insert(slot.clone(), generation);
                    container_mode::record_managed_display_starting(&slot);
                    spawn_managed_display_worker_async(
                        slot,
                        generation,
                        container_event_signal.clone(),
                    );
                }
                CompositorMessage::ManagedDisplayStarted {
                    generation,
                    display_slot,
                    runtime_dir,
                    display,
                    worker_child,
                    worker_runtime_dir,
                } => {
                    let worker = DisplayWorker {
                        child: worker_child,
                        runtime_dir: worker_runtime_dir,
                    };
                    if !complete_managed_attempt(
                        &mut pending_managed_displays,
                        &display_slot,
                        generation,
                    ) {
                        queue_display_cleanup(worker, display_slot, false, &mut lifecycle_cleanup);
                        continue;
                    }
                    if lifecycle_cleanup.display_busy(&display_slot)
                        || profile_display_pending(
                            &display_slot,
                            &pending_display_sessions,
                            &pending_launch_sessions,
                        )
                        || managed_displays
                            .iter()
                            .any(|managed| managed.slot == display_slot)
                        || active_container_sessions
                            .iter()
                            .any(|active| active.display_slot == display_slot)
                    {
                        let message = format!(
                            "Display slot '{}' became occupied while the managed window was starting.",
                            display_slot
                        );
                        queue_display_cleanup(
                            worker,
                            display_slot.clone(),
                            false,
                            &mut lifecycle_cleanup,
                        );
                        container_mode::record_managed_display_failure(&display_slot, &message);
                        continue;
                    }
                    log::info!(
                        "Managed display '{}' is ready at {}/{}",
                        display_slot,
                        runtime_dir,
                        display
                    );
                    managed_displays.push(ManagedDisplay {
                        slot: display_slot,
                        runtime_dir,
                        display,
                        worker,
                    });
                    sync_managed_displays(&managed_displays);
                }
                CompositorMessage::ManagedDisplayFailed {
                    generation,
                    display_slot,
                    error,
                } => {
                    if complete_managed_attempt(
                        &mut pending_managed_displays,
                        &display_slot,
                        generation,
                    ) {
                        log::error!(
                            "Managed display '{}' failed to start: {}",
                            display_slot,
                            error
                        );
                        container_mode::record_managed_display_failure(&display_slot, &error);
                    }
                }
                CompositorMessage::CloseManagedDisplay(display_slot) => {
                    if lifecycle_cleanup.display_busy(&display_slot)
                        || profile_display_pending(
                            &display_slot,
                            &pending_display_sessions,
                            &pending_launch_sessions,
                        )
                    {
                        container_mode::record_managed_display_failure(
                            &display_slot,
                            "This display has a pending application launch or cleanup. Wait for it to finish before closing the display.",
                        );
                        continue;
                    }
                    if let Some(active) = active_container_sessions
                        .iter()
                        .find(|active| active.display_slot == display_slot)
                    {
                        let session_name = active.launched_session.name.as_str();
                        let message = format!(
                            "Managed display '{}' is still used by '{}'. Stop the session before closing the display.",
                            display_slot, session_name
                        );
                        container_mode::record_managed_display_failure(&display_slot, &message);
                        continue;
                    }
                    if pending_managed_displays.remove(&display_slot).is_some() {
                        container_mode::record_managed_display_exit(
                            &display_slot,
                            "startup cancelled",
                        );
                        continue;
                    }
                    let Some(position) = managed_displays
                        .iter()
                        .position(|managed| managed.slot == display_slot)
                    else {
                        container_mode::record_managed_display_failure(
                            &display_slot,
                            "Display no longer exists.",
                        );
                        continue;
                    };
                    let managed = managed_displays.remove(position);
                    queue_display_cleanup(
                        managed.worker,
                        display_slot,
                        true,
                        &mut lifecycle_cleanup,
                    );
                    sync_managed_displays(&managed_displays);
                }
                CompositorMessage::StopContainerSession(i) => {
                    log::info!("Stopping container session #{}", i);
                    let name = active_container_sessions
                        .iter()
                        .find(|session| session.profile_id == i)
                        .map(|session| session.launched_session.name.as_str())
                        .or_else(|| {
                            pending_profile_operations
                                .get(&i)
                                .map(|operation| operation.session.name.as_str())
                        })
                        .unwrap_or("Application");
                    container_mode::ensure_stop_task(i, name);
                    if pending_profile_operations.contains_key(&i) {
                        if let Some(operation) = pending_profile_operations.get_mut(&i) {
                            operation.cancelled = true;
                        }
                        let worker_pending = pending_profile_checks.contains(&i)
                            || pending_display_sessions.contains_key(&i)
                            || pending_launch_sessions.contains_key(&i);
                        if !worker_pending {
                            validated_launch_checks.remove(&i);
                            pending_profile_operations.remove(&i);
                        }
                        if !active_container_sessions
                            .iter()
                            .any(|active| active.profile_id == i)
                        {
                            if worker_pending || lifecycle_cleanup.session_busy(i) {
                                container_mode::record_launch_cancelling(
                                    i,
                                    "Cancelling launch; waiting for its worker and rollback before releasing owned runtime and display resources.",
                                );
                            } else {
                                container_mode::record_launch_cancelled(
                                    i,
                                    "Launch cancelled before workers or owned resources were started.",
                                );
                            }
                            continue;
                        }
                    }
                    container_mode::record_stop_progress(
                        i,
                        "Ask application to exit",
                        "Requesting a graceful exit from the running application",
                    );
                    match request_graceful_container_stop(&mut active_container_sessions, i) {
                        Ok(()) => {
                            sync_active_container_sessions(&active_container_sessions);
                            container_mode::record_stop_progress(
                                i,
                                "Stop application process",
                                "Exit signal delivered; waiting up to four seconds for the application to stop",
                            );
                        }
                        Err(error) => {
                            log::warn!("Container session #{} graceful stop failed: {}", i, error);
                            container_mode::record_stop_failure(i, &error);
                        }
                    }
                }
                CompositorMessage::ForceStopContainerSession(i) => {
                    if pending_profile_operations.contains_key(&i) {
                        let _ =
                            container_event_signal.send(CompositorMessage::StopContainerSession(i));
                        continue;
                    }
                    log::warn!("Force stopping container session #{}", i);
                    container_mode::record_stop_progress(
                        i,
                        "Stop application process",
                        "Terminating owned resources in the background",
                    );
                    match stop_active_container_session(
                        &mut active_container_sessions,
                        i,
                        &mut lifecycle_cleanup,
                    ) {
                        Ok(()) => sync_active_container_sessions(&active_container_sessions),
                        Err(error) => container_mode::record_stop_failure(i, &error),
                    }
                }
                CompositorMessage::OpenContainerTerminal(i) => {
                    log::info!("Opening terminal for container session #{}", i);
                    let launched = active_container_sessions
                        .iter()
                        .find(|active| active.profile_id == i)
                        .map(|active| &active.owned_identity);
                    let result = launched
                        .ok_or_else(|| "No active instance is tracked for this profile".to_string())
                        .and_then(open_container_terminal);
                    match result {
                        Ok(()) => container_mode::record_terminal_opened(i),
                        Err(error) => {
                            log::warn!(
                                "Opening terminal for container session #{} failed: {}",
                                i,
                                error
                            );
                            container_mode::record_terminal_open_failed(i, &error);
                        }
                    }
                }
                CompositorMessage::ContainerSessionLog {
                    profile_id: index,
                    source,
                    line,
                } => {
                    container_mode::record_session_log(index, &source, &line);
                }
                CompositorMessage::PullContainerImage {
                    runtime,
                    image,
                    platform,
                    scheme,
                    configure_session,
                } => match diagnostics::ensure_storage_growth_allowed() {
                    Ok(_) => {
                        container_mode::record_image_pull_started(
                            &runtime,
                            &image,
                            configure_session,
                        );
                        spawn_image_pull(
                            container_event_signal.clone(),
                            runtime,
                            image,
                            platform,
                            scheme,
                        );
                    }
                    Err(error) => {
                        container_mode::record_storage_growth_blocked("pull an image", &error)
                    }
                },
                CompositorMessage::LoginContainerRegistry {
                    server,
                    username,
                    password,
                    scheme,
                } => {
                    let action = format!("registry login {}", server);
                    container_mode::record_runtime_system_action_started("apple", &action);
                    spawn_registry_login(
                        container_event_signal.clone(),
                        server,
                        username,
                        password,
                        scheme,
                    );
                }
                CompositorMessage::LoadContainerImage { path } => {
                    match diagnostics::ensure_storage_growth_allowed() {
                        Ok(_) => {
                            container_mode::record_image_load_started(&path);
                            spawn_image_load(container_event_signal.clone(), path);
                        }
                        Err(error) => container_mode::record_storage_growth_blocked(
                            "load an OCI archive",
                            &error,
                        ),
                    }
                }
                CompositorMessage::BuildContainerImage {
                    image,
                    containerfile,
                    context,
                } => match diagnostics::ensure_storage_growth_allowed() {
                    Ok(_) => {
                        container_mode::record_image_build_started(&image, &containerfile);
                        spawn_image_build(
                            container_event_signal.clone(),
                            image,
                            containerfile,
                            context,
                        );
                    }
                    Err(error) => {
                        container_mode::record_storage_growth_blocked("build an image", &error)
                    }
                },
                CompositorMessage::StartAppleContainerSystem => {
                    container_mode::record_apple_container_system_start_started();
                    spawn_apple_container_system_start(container_event_signal.clone());
                }
                CompositorMessage::DeleteContainerImage { runtime, image } => {
                    container_mode::record_image_delete_started(&runtime, &image);
                    spawn_image_delete(container_event_signal.clone(), runtime, image);
                }
                CompositorMessage::DeleteContainerVolume { runtime, volume } => {
                    container_mode::record_volume_delete_started(&runtime, &volume);
                    spawn_volume_delete(container_event_signal.clone(), runtime, volume);
                }
                CompositorMessage::CreateContainerVolume { runtime, volume } => {
                    container_mode::record_volume_create_started(&runtime, &volume);
                    spawn_volume_create(container_event_signal.clone(), runtime, volume);
                }
                CompositorMessage::StopRuntimeContainer {
                    runtime,
                    name,
                    docker_target,
                } => {
                    container_mode::record_runtime_container_action_started(
                        &runtime, &name, "stop",
                    );
                    spawn_runtime_container_action(
                        container_event_signal.clone(),
                        runtime,
                        name,
                        "stop".into(),
                        docker_target,
                    );
                }
                CompositorMessage::StartRuntimeContainer {
                    runtime,
                    name,
                    docker_target,
                } => {
                    container_mode::record_runtime_container_action_started(
                        &runtime, &name, "start",
                    );
                    spawn_runtime_container_action(
                        container_event_signal.clone(),
                        runtime,
                        name,
                        "start".into(),
                        docker_target,
                    );
                }
                CompositorMessage::RestartRuntimeContainer {
                    runtime,
                    name,
                    docker_target,
                } => {
                    container_mode::record_runtime_container_action_started(
                        &runtime, &name, "restart",
                    );
                    spawn_runtime_container_action(
                        container_event_signal.clone(),
                        runtime,
                        name,
                        "restart".into(),
                        docker_target,
                    );
                }
                CompositorMessage::DeleteRuntimeContainer {
                    runtime,
                    name,
                    docker_target,
                } => {
                    container_mode::record_runtime_container_action_started(
                        &runtime, &name, "delete",
                    );
                    spawn_runtime_container_delete(
                        container_event_signal.clone(),
                        runtime,
                        name,
                        docker_target,
                    );
                }
                CompositorMessage::OpenRuntimeContainerTerminal { runtime, name } => {
                    match open_runtime_container_terminal(&runtime, &name) {
                        Ok(()) => container_mode::record_runtime_container_terminal_opened(
                            &runtime, &name,
                        ),
                        Err(error) => container_mode::record_runtime_container_terminal_failed(
                            &runtime, &name, &error,
                        ),
                    }
                }
                CompositorMessage::RuntimeMachineAction {
                    runtime,
                    name,
                    action,
                } => {
                    let activity_action = format!("machine {} {}", action, name);
                    container_mode::record_runtime_system_action_started(
                        &runtime,
                        &activity_action,
                    );
                    spawn_runtime_machine_action(
                        container_event_signal.clone(),
                        runtime,
                        name,
                        action,
                    );
                }
                CompositorMessage::OpenRuntimeMachineTerminal { runtime, name } => {
                    match open_runtime_machine_terminal(&runtime, &name) {
                        Ok(()) => {
                            container_mode::record_runtime_machine_terminal_opened(&runtime, &name)
                        }
                        Err(error) => container_mode::record_runtime_machine_terminal_failed(
                            &runtime, &name, &error,
                        ),
                    }
                }
                CompositorMessage::RefreshRuntimeContainerDetails { runtime, name } => {
                    spawn_runtime_container_details(container_event_signal.clone(), runtime, name);
                }
                CompositorMessage::RuntimeSystemAction { runtime, action } => {
                    container_mode::record_runtime_system_action_started(&runtime, &action);
                    spawn_runtime_system_action(container_event_signal.clone(), runtime, action);
                }
                CompositorMessage::UseDockerContext { name } => {
                    let action = format!("context use {}", name);
                    container_mode::record_runtime_system_action_started("docker", &action);
                    spawn_docker_context_switch(container_event_signal.clone(), name);
                }
                CompositorMessage::ContainerImagePullLog {
                    runtime,
                    image,
                    line,
                } => {
                    if runtime == "load" {
                        container_mode::record_image_load_log(&image, &line);
                    } else if runtime == "build" {
                        container_mode::record_image_build_log(&image, &line);
                    } else if runtime == "system" {
                        container_mode::record_apple_container_system_start_log(&line);
                    } else if let Some(delete_runtime) = runtime.strip_prefix("delete:") {
                        container_mode::record_image_delete_log(delete_runtime, &image, &line);
                    } else {
                        container_mode::record_image_pull_log(&runtime, &image, &line);
                    }
                }
                CompositorMessage::ContainerImagePullFinished {
                    runtime,
                    image,
                    success,
                    status,
                } => {
                    if runtime == "load" {
                        container_mode::record_image_load_finished(&image, success, &status);
                    } else if runtime == "build" {
                        container_mode::record_image_build_finished(&image, success, &status);
                    } else if runtime == "system" {
                        container_mode::record_apple_container_system_start_finished(
                            success, &status,
                        );
                    } else if let Some(delete_runtime) = runtime.strip_prefix("delete:") {
                        container_mode::record_image_delete_finished(
                            delete_runtime,
                            &image,
                            success,
                            &status,
                        );
                    } else {
                        container_mode::record_image_pull_finished(
                            &runtime, &image, success, &status,
                        );
                    }
                }
                CompositorMessage::ContainerVolumeDeleteLog {
                    runtime,
                    volume,
                    line,
                } => {
                    container_mode::record_volume_delete_log(&runtime, &volume, &line);
                }
                CompositorMessage::ContainerVolumeDeleteFinished {
                    runtime,
                    volume,
                    success,
                    status,
                } => {
                    container_mode::record_volume_delete_finished(
                        &runtime, &volume, success, &status,
                    );
                }
                CompositorMessage::ContainerVolumeCreateLog {
                    runtime,
                    volume,
                    line,
                } => {
                    container_mode::record_volume_create_log(&runtime, &volume, &line);
                }
                CompositorMessage::ContainerVolumeCreateFinished {
                    runtime,
                    volume,
                    success,
                    status,
                } => {
                    container_mode::record_volume_create_finished(
                        &runtime, &volume, success, &status,
                    );
                }
                CompositorMessage::RuntimeContainerActionLog {
                    runtime,
                    name,
                    action,
                    line,
                } => {
                    container_mode::record_runtime_container_action_log(
                        &runtime, &name, &action, &line,
                    );
                }
                CompositorMessage::RuntimeContainerActionFinished {
                    runtime,
                    name,
                    action,
                    success,
                    status,
                } => {
                    container_mode::record_runtime_container_action_finished(
                        &runtime, &name, &action, success, &status,
                    );
                }
                CompositorMessage::RuntimeContainerDetailsLoaded {
                    runtime,
                    name,
                    info,
                    logs,
                    stats,
                    error,
                } => {
                    container_mode::record_runtime_container_details_loaded(
                        &runtime, &name, info, logs, stats, error,
                    );
                }
                CompositorMessage::ContainerModeCommandCacheUpdated => {
                    container_mode::record_command_cache_updated();
                }
                CompositorMessage::ContainerModeCommandCacheRefreshDue => {
                    container_mode::record_command_cache_refresh_due();
                }
                CompositorMessage::RuntimeSystemActionLog {
                    runtime,
                    action,
                    line,
                } => {
                    container_mode::record_runtime_system_action_log(&runtime, &action, &line);
                }
                CompositorMessage::RuntimeSystemActionFinished {
                    runtime,
                    action,
                    success,
                    status,
                } => {
                    container_mode::record_runtime_system_action_finished(
                        &runtime, &action, success, &status,
                    );
                }
            }
        }
        if profile_ownership_changed {
            sync_stoppable_profiles(&active_container_sessions, &pending_profile_operations);
        }
        reconcile_pointer_lock(
            &mut state,
            key_transitions.owner(),
            &renderer.window,
            &rootless_windows,
        );
        match event {
            Event::DeviceEvent {
                event: DeviceEvent::MouseMotion { delta },
                ..
            } => {
                if forward_relative_motion(
                    &mut state,
                    key_transitions.owner(),
                    &renderer.window,
                    &rootless_windows,
                    delta,
                    start_time.elapsed().as_micros().min(u128::from(u64::MAX)) as u64,
                ) && pending_input_sample.is_none()
                {
                    pending_input_sample = Some((std::time::Instant::now(), state.commit_counter));
                }
            }
            Event::WindowEvent { window_id, event }
                if rootless_windows.contains_key(&window_id) =>
            {
                let mut rootless = rootless_windows
                    .remove(&window_id)
                    .expect("rootless window disappeared during event dispatch");
                let mut keep_window = true;
                let event_time = start_time.elapsed().as_millis() as u32;
                if matches!(
                    &event,
                    WindowEvent::Resized(_)
                        | WindowEvent::ScaleFactorChanged { .. }
                        | WindowEvent::Moved(_)
                ) {
                    sync_window_refresh(
                        window_id,
                        window_refresh_millihertz(&rootless.renderer.window),
                        rootless_clocks.entry(window_id).or_default(),
                        cursor_clock_owner,
                        &mut cursor_clock,
                    );
                }
                match event {
                    WindowEvent::Resized(size) => {
                        waiting_for_renderer.remove(&window_id);
                        invalidate_pointer_window(
                            &mut state,
                            &rootless.renderer.window,
                            event_time,
                        );
                        log::debug!(
                            "Rootless native resize {:?}: physical={}x{} logical={}x{} scale={}",
                            rootless.surface_id(),
                            size.width,
                            size.height,
                            (f64::from(size.width) / rootless.scale_factor).round() as u32,
                            (f64::from(size.height) / rootless.scale_factor).round() as u32,
                            rootless.scale_factor
                        );
                        rootless.renderer.resize(size.width, size.height);
                        presentation::configure_toplevel(
                            &rootless.toplevel,
                            size.width,
                            size.height,
                            rootless.scale_factor,
                            rootless.renderer.window.is_maximized(),
                            rootless.renderer.window.fullscreen().is_some(),
                        );
                        state.rootless_dirty_surfaces.insert(rootless.surface_id());
                        state.needs_redraw = true;
                    }
                    WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                        waiting_for_renderer.remove(&window_id);
                        invalidate_pointer_window(
                            &mut state,
                            &rootless.renderer.window,
                            event_time,
                        );
                        rootless.scale_factor = scale_factor;
                        rootless.renderer.set_scale_factor(scale_factor);
                        let size = rootless.renderer.window.inner_size();
                        presentation::configure_toplevel(
                            &rootless.toplevel,
                            size.width,
                            size.height,
                            scale_factor,
                            rootless.renderer.window.is_maximized(),
                            rootless.renderer.window.fullscreen().is_some(),
                        );
                        state.rootless_dirty_surfaces.insert(rootless.surface_id());
                        state.needs_redraw = true;
                    }
                    WindowEvent::CloseRequested => {
                        retire_input_window(
                            &mut state,
                            &mut key_transitions,
                            &rootless.renderer.window,
                            event_time,
                        );
                        rootless.toplevel.send_close();
                        rootless.renderer.window.set_visible(false);
                    }
                    WindowEvent::Destroyed => {
                        retire_input_window(
                            &mut state,
                            &mut key_transitions,
                            &rootless.renderer.window,
                            event_time,
                        );
                        keep_window = false;
                    }
                    WindowEvent::Focused(true) => {
                        prepare_pointer_focus(&mut state, &rootless.renderer.window, event_time);
                        state.pointer_input.request_reconcile();
                        set_keyboard_owner(
                            &mut state,
                            &mut key_transitions,
                            Some(window_id),
                            event_time,
                        );
                        activate_toplevel(&mut state, Some(rootless.toplevel.wl_surface()));
                    }
                    WindowEvent::Focused(false) => {
                        let owned_keyboard = key_transitions.owner() == Some(window_id);
                        retire_input_window(
                            &mut state,
                            &mut key_transitions,
                            &rootless.renderer.window,
                            event_time,
                        );
                        if owned_keyboard {
                            activate_toplevel(&mut state, None);
                        }
                    }
                    WindowEvent::KeyboardInput { event, .. } => {
                        if pending_input_sample.is_none() {
                            pending_input_sample =
                                Some((std::time::Instant::now(), state.commit_counter));
                        }
                        forward_keyboard_event(
                            &mut state,
                            &mut key_transitions,
                            window_id,
                            event,
                            event_time,
                        );
                    }
                    WindowEvent::CursorEntered { .. }
                        if state.pointer_input.native_grab().is_none() =>
                    {
                        rootless.renderer.window.set_cursor_visible(true);
                        cursor_clock_owner = Some(window_id);
                        cursor_clock.set_refresh_millihertz(Some(
                            rootless_clocks
                                .entry(window_id)
                                .or_default()
                                .refresh_millihertz(),
                        ));
                        state.set_native_cursor_point_scale(1.0);
                        state.native_cursor_entered(&rootless.renderer.window);
                    }
                    WindowEvent::CursorLeft { .. } => {
                        state.native_cursor_left_window(window_id);
                        if state
                            .pointer_input
                            .native_grab()
                            .is_some_and(|grab| grab.owner == window_id)
                        {
                            release_pointer_lock(&mut state, &rootless.renderer.window);
                        }
                        if state
                            .pointer_input
                            .focus()
                            .is_some_and(|focus| focus.owner == window_id)
                        {
                            clear_pointer_focus(&mut state, event_time);
                        }
                    }
                    WindowEvent::CursorMoved { position, .. }
                        if !state.pointer_input.freezes_absolute() =>
                    {
                        if pending_input_sample.is_none() {
                            pending_input_sample =
                                Some((std::time::Instant::now(), state.commit_counter));
                        }
                        if cursor_clock_owner != Some(window_id) {
                            cursor_clock_owner = Some(window_id);
                            cursor_clock.set_refresh_millihertz(Some(
                                rootless_clocks
                                    .entry(window_id)
                                    .or_default()
                                    .refresh_millihertz(),
                            ));
                        }
                        state.native_cursor_motion(&rootless.renderer.window, window_id);
                        rootless_pointer_motion(&mut state, &mut rootless, position, event_time);
                    }
                    WindowEvent::MouseInput {
                        state: press,
                        button,
                        ..
                    } if state
                        .pointer_input
                        .native_grab()
                        .is_none_or(|grab| grab.owner == window_id)
                        && input_policy::evdev_mouse_button(button).is_some() =>
                    {
                        if pending_input_sample.is_none() {
                            pending_input_sample =
                                Some((std::time::Instant::now(), state.commit_counter));
                        }
                        rootless_pointer_button(&mut state, &rootless, button, press, event_time);
                    }
                    WindowEvent::MouseWheel { delta, phase, .. } => {
                        if phase == winit::event::TouchPhase::Started {
                            refresh_rootless_pointer_focus(&mut state, &mut rootless, event_time);
                        }
                        state.handle_pointer_axis(rootless.scale_factor, delta, phase, event_time);
                    }
                    WindowEvent::PinchGesture { delta, phase, .. } => {
                        if phase == winit::event::TouchPhase::Started {
                            refresh_rootless_pointer_focus(&mut state, &mut rootless, event_time);
                        }
                        state.handle_pinch_gesture(delta, phase, event_time);
                    }
                    WindowEvent::RotationGesture { delta, phase, .. } => {
                        if phase == winit::event::TouchPhase::Started {
                            refresh_rootless_pointer_focus(&mut state, &mut rootless, event_time);
                        }
                        state.handle_rotation_gesture(delta, phase, event_time);
                    }
                    WindowEvent::RedrawRequested if !rootless.renderer.ready_for_redraw() => {
                        pending_native_redraws.remove(&window_id);
                        failed_redraw_retries.remove(&window_id);
                        waiting_for_renderer.insert(window_id);
                        state.rootless_dirty_surfaces.insert(rootless.surface_id());
                        state.needs_redraw = true;
                        if rootless.renderer.uses_native_frame_source() {
                            rootless.renderer.request_redraw();
                        }
                    }
                    WindowEvent::RedrawRequested => {
                        waiting_for_renderer.remove(&window_id);
                        pending_native_redraws.remove(&window_id);
                        rootless_clocks
                            .entry(window_id)
                            .or_default()
                            .record_frame_started(std::time::Instant::now());
                        let traced = state.trace_frames_for(Some(&rootless.surface_id()));
                        rootless.renderer.begin_trace_frame(traced.clone());
                        let outcome =
                            presentation::render_rootless_window(&mut rootless, &state.popups);
                        if let presentation::RootlessRenderOutcome::Submitted(rendered) = outcome {
                            render_progress.record_submission(true, rendered);
                            state.retire_trace_frames(&traced);
                            failed_redraw_retries.remove(&window_id);
                            if rendered > 0 && !rootless.presented_once {
                                log::info!(
                                    "Presented first rootless frame for {:?} from {} surface buffer(s)",
                                    rootless.surface_id(),
                                    rendered
                                );
                                // AppKit may still report a freshly created window as hidden,
                                // causing the earlier focus request to be ignored. Activate once
                                // after real client content has reached the native window.
                                rootless.presented_once = true;
                                let parent = rootless.toplevel.parent().and_then(|parent| {
                                    rootless_windows
                                        .values()
                                        .find(|window| window.toplevel.wl_surface() == &parent)
                                        .map(|window| window.renderer.window.as_ref())
                                });
                                presentation::fit_rootless_window_to_client(&rootless, parent);
                                rootless.renderer.window.set_visible(true);
                                rootless.renderer.window.focus_window();
                            }
                            if rendered == 0 && rootless.toplevel.wl_surface().is_alive() {
                                log::debug!(
                                    "Rootless surface {:?} has not committed a drawable buffer yet",
                                    rootless.surface_id()
                                );
                            }
                            let presented_at = std::time::Instant::now();
                            rootless_clocks
                                .entry(window_id)
                                .or_default()
                                .record_submission(presented_at);
                            state.rootless_dirty_surfaces.remove(&rootless.surface_id());
                            state.needs_redraw = !state.rootless_dirty_surfaces.is_empty();
                            if let Some(redraw_since) = pending_redraw_since.take() {
                                let wait_ms =
                                    presented_at.duration_since(redraw_since).as_secs_f64()
                                        * 1000.0;
                                perf_max_redraw_wait_ms = perf_max_redraw_wait_ms.max(wait_ms);
                                if wait_ms > 25.0 {
                                    perf_late_redraws = perf_late_redraws.saturating_add(1);
                                }
                            }
                            if let Some((input_at, commit_baseline)) = pending_input_sample
                                && state.commit_counter > commit_baseline
                            {
                                let sample =
                                    presented_at.duration_since(input_at).as_secs_f64() * 1000.0;
                                input_to_present_ms = Some(
                                    input_to_present_ms
                                        .map(|previous| previous * 0.8 + sample * 0.2)
                                        .unwrap_or(sample),
                                );
                                pending_input_sample = None;
                            }
                            perf_redraws = perf_redraws.saturating_add(1);
                            let callback_time = state.start_time.elapsed().as_millis() as u32;
                            let root_surface = rootless.surface_id();
                            state.send_frame_callbacks_for(Some(&root_surface), callback_time);
                            flush_wayland_output(&mut display, &wayland_source);
                        } else {
                            state.rootless_dirty_surfaces.insert(rootless.surface_id());
                            state.needs_redraw = true;
                            if outcome == presentation::RootlessRenderOutcome::DeferredSubmission {
                                waiting_for_renderer.insert(window_id);
                                failed_redraw_retries.remove(&window_id);
                            } else if outcome == presentation::RootlessRenderOutcome::RetryDrawable
                            {
                                failed_redraw_retries.insert(
                                    window_id,
                                    std::time::Instant::now()
                                        + std::time::Duration::from_millis(100),
                                );
                            }
                        }
                    }
                    _ => {}
                }
                if keep_window {
                    rootless_windows.insert(window_id, rootless);
                } else {
                    rootless_clocks.remove(&window_id);
                    pending_native_redraws.remove(&window_id);
                    waiting_for_renderer.remove(&window_id);
                    // A closing window produces no CursorLeft for the pointer above it.
                    state.native_cursor_left_window(window_id);
                    if let Some(window_number) =
                        macos_gestures::window_number(&rootless.renderer.window)
                    {
                        macos_gestures::uninstall_swipe_recognizer(window_number);
                    }
                }
            }
            Event::WindowEvent { window_id, event } if window_id == renderer.window.id() => {
                if matches!(
                    &event,
                    WindowEvent::Resized(_)
                        | WindowEvent::ScaleFactorChanged { .. }
                        | WindowEvent::Moved(_)
                ) {
                    sync_window_refresh(
                        window_id,
                        window_refresh_millihertz(&renderer.window),
                        &mut desktop_clock,
                        cursor_clock_owner,
                        &mut cursor_clock,
                    );
                    // Resize publishes the new size and rate together below.
                    if !matches!(&event, WindowEvent::Resized(_))
                        && let Some(mut mode) = state.output.current_mode()
                        && mode.refresh != desktop_clock.refresh_millihertz() as i32
                    {
                        mode.refresh = desktop_clock.refresh_millihertz() as i32;
                        state
                            .output
                            .change_current_state(Some(mode), None, None, None);
                    }
                }
                match event {
                    WindowEvent::Resized(size) => {
                        invalidate_pointer_window(
                            &mut state,
                            &renderer.window,
                            start_time.elapsed().as_millis() as u32,
                        );
                        waiting_for_renderer.remove(&window_id);
                        renderer.resize(size.width, size.height);
                        state.width = size.width;
                        state.height = size.height;
                        // Preserve whatever scale mode was active (HiDPI or normal).
                        let cur_scale = state.scale_factor;
                        let (width, height) = layout::sanitize_logical_size(
                            f64::from(size.width),
                            f64::from(size.height),
                        );
                        if (width as u32, height as u32) != (size.width, size.height) {
                            log::warn!(
                                "Window reported unsafe output size {}x{}; advertising {}x{} to Wayland clients",
                                size.width,
                                size.height,
                                width,
                                height
                            );
                        }
                        let mode = smithay::output::Mode {
                            size: (width, height).into(),
                            refresh: desktop_clock.refresh_millihertz() as i32,
                        };
                        state.output.change_current_state(
                            Some(mode),
                            Some(smithay::utils::Transform::Normal),
                            Some(smithay::output::Scale::Integer(cur_scale.round() as i32)),
                            Some((0, 0).into()),
                        );
                        // Recalculate layout and tell all clients their new size.
                        let (log_w, log_h) =
                            layout::logical_size_from_physical(size.width, size.height, cur_scale);
                        state.layout.set_view_size(log_w, log_h);
                        for tile in state.layout.tiles.iter() {
                            tile.request_size();
                        }
                        state.needs_redraw = true;
                    }
                    WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                        invalidate_pointer_window(
                            &mut state,
                            &renderer.window,
                            start_time.elapsed().as_millis() as u32,
                        );
                        waiting_for_renderer.remove(&window_id);
                        log::info!("ScaleFactorChanged: {}", scale_factor);
                        state.update_scale_factor(scale_factor);
                        renderer.set_scale_factor(scale_factor);
                        state.set_native_cursor_point_scale(state.scale_factor / scale_factor);
                        state.needs_redraw = true;
                    }
                    WindowEvent::CloseRequested => {
                        retire_input_window(
                            &mut state,
                            &mut key_transitions,
                            &renderer.window,
                            start_time.elapsed().as_millis() as u32,
                        );
                        if let Err(error) = desktop_background.restore(&renderer.window) {
                            log::warn!("Could not restore desktop role before closing: {error}");
                        }
                        menu_bar::set_desktop_background_active(desktop_background.is_active());
                        if display_worker_slot.is_some() {
                            target.exit();
                        } else {
                            reveal_first_desktop_client = false;
                            state.native_cursor_left_window(window_id);
                            renderer.window.set_cursor_visible(true);
                            renderer.window.set_visible(false);
                        }
                    }
                    WindowEvent::Destroyed => {
                        retire_input_window(
                            &mut state,
                            &mut key_transitions,
                            &renderer.window,
                            start_time.elapsed().as_millis() as u32,
                        );
                    }
                    WindowEvent::CursorEntered { .. }
                        if state.pointer_input.native_grab().is_none() =>
                    {
                        renderer.window.set_cursor_visible(true);
                        cursor_clock_owner = Some(window_id);
                        cursor_clock
                            .set_refresh_millihertz(Some(desktop_clock.refresh_millihertz()));
                        state.set_native_cursor_point_scale(
                            state.scale_factor / renderer.window.scale_factor(),
                        );
                        state.native_cursor_entered(&renderer.window);
                    }
                    WindowEvent::CursorLeft { .. } => {
                        state.native_cursor_left_window(window_id);
                        renderer.window.set_cursor_visible(true);
                        if state
                            .pointer_input
                            .native_grab()
                            .is_some_and(|grab| grab.owner == window_id)
                        {
                            release_pointer_lock(&mut state, &renderer.window);
                        }
                        if state
                            .pointer_input
                            .focus()
                            .is_some_and(|focus| focus.owner == window_id)
                        {
                            clear_pointer_focus(
                                &mut state,
                                start_time.elapsed().as_millis() as u32,
                            );
                        }
                    }
                    WindowEvent::Focused(false) => {
                        if key_transitions.owner() == Some(window_id) {
                            desktop_keyboard_focus = state
                                .seat
                                .get_keyboard()
                                .and_then(|keyboard| keyboard.current_focus());
                        }
                        retire_input_window(
                            &mut state,
                            &mut key_transitions,
                            &renderer.window,
                            start_time.elapsed().as_millis() as u32,
                        );
                    }
                    WindowEvent::Focused(true) => {
                        prepare_pointer_focus(
                            &mut state,
                            &renderer.window,
                            start_time.elapsed().as_millis() as u32,
                        );
                        state.pointer_input.request_reconcile();
                        set_keyboard_owner(
                            &mut state,
                            &mut key_transitions,
                            Some(window_id),
                            start_time.elapsed().as_millis() as u32,
                        );
                        if let Some(keyboard) = state.seat.get_keyboard() {
                            let selected = input_policy::resume_focus(
                                &mut desktop_keyboard_focus,
                                keyboard.current_focus().is_some(),
                                |surface| {
                                    surface.is_alive()
                                        && state.layout.tile_for_surface(&surface.id()).is_some()
                                },
                            );
                            if let Some(surface) = selected {
                                keyboard.set_focus(
                                    &mut state,
                                    Some(surface),
                                    SERIAL_COUNTER.next_serial(),
                                );
                            }
                        }
                    }
                    WindowEvent::KeyboardInput { event, .. } => {
                        if pending_input_sample.is_none() {
                            pending_input_sample =
                                Some((std::time::Instant::now(), state.commit_counter));
                        }
                        forward_keyboard_event(
                            &mut state,
                            &mut key_transitions,
                            window_id,
                            event,
                            start_time.elapsed().as_millis() as u32,
                        );
                    }
                    WindowEvent::CursorMoved { position, .. }
                        if !state.pointer_input.freezes_absolute() =>
                    {
                        if pending_input_sample.is_none() {
                            pending_input_sample =
                                Some((std::time::Instant::now(), state.commit_counter));
                        }
                        if cursor_clock_owner != Some(window_id) {
                            cursor_clock_owner = Some(window_id);
                            cursor_clock
                                .set_refresh_millihertz(Some(desktop_clock.refresh_millihertz()));
                        }
                        state.native_cursor_motion(&renderer.window, window_id);
                        let scale = state.scale_factor;
                        let logical_pos = position.to_logical::<f64>(scale);
                        log::debug!(
                            "CursorMoved: Physical({:?}) -> Logical({:?})",
                            position,
                            logical_pos
                        );
                        let serial = SERIAL_COUNTER.next_serial();
                        let pointer = state.seat.get_pointer().unwrap();
                        let cursor_logical_point =
                            smithay::utils::Point::<f64, smithay::utils::Logical>::from((
                                logical_pos.x,
                                logical_pos.y,
                            ));
                        if let Some(target_id) = state.start_drag_request.take() {
                            let (cur_x, cur_y) = state
                                .layout
                                .tile_for_surface(&target_id)
                                .map(|t| (t.position.x, t.position.y))
                                .unwrap_or((0, 0));
                            let offset_x = logical_pos.x - cur_x as f64;
                            let offset_y = logical_pos.y - cur_y as f64;
                            state.drag_state = Some((target_id.clone(), (offset_x, offset_y)));
                            log::info!("Drag Started for {:?}", target_id);
                        }
                        if let Some((target_id, (offset_x, offset_y))) = state.drag_state.clone() {
                            let new_x = (logical_pos.x - offset_x) as i32;
                            let new_y = (logical_pos.y - offset_y) as i32;
                            state.layout.move_tile(&target_id, new_x, new_y);
                            state.needs_redraw = true;
                            renderer.request_redraw();
                        }
                        let focus = presentation::desktop_surface_under(
                            &renderer,
                            &state.layout.tiles,
                            &state.popups,
                            cursor_logical_point,
                        );
                        if focus.is_none() && !state.layout.tiles.is_empty() {
                            log::debug!(
                                "HitTest: cursor at ({:.0}, {:.0}) not in any tile",
                                logical_pos.x,
                                logical_pos.y
                            );
                        }
                        let time = start_time.elapsed().as_millis() as u32;
                        let event = MotionEvent {
                            location: cursor_logical_point,
                            serial,
                            time,
                        };
                        pointer.motion(&mut state, focus.clone(), &event);
                        state.record_pointer_motion(window_id, focus, pointer.current_focus());
                        pointer.frame(&mut state);
                        state.refresh_native_cursor();
                        last_mouse_pos = cursor_logical_point;
                    }
                    WindowEvent::MouseInput {
                        state: el_state,
                        button,
                        ..
                    } if state
                        .pointer_input
                        .native_grab()
                        .is_none_or(|grab| grab.owner == window_id)
                        && input_policy::evdev_mouse_button(button).is_some() =>
                    {
                        if pending_input_sample.is_none() {
                            pending_input_sample =
                                Some((std::time::Instant::now(), state.commit_counter));
                        }
                        if el_state == ElementState::Pressed {
                            // Desktop-level windows can receive a click without becoming key.
                            // Focus only in response to that click, never on render/timer activity.
                            if desktop_background.is_active() && !renderer.window.has_focus() {
                                renderer.window.focus_window();
                            }
                            if renderer.window.has_focus() {
                                set_keyboard_owner(
                                    &mut state,
                                    &mut key_transitions,
                                    Some(window_id),
                                    start_time.elapsed().as_millis() as u32,
                                );
                            }
                        }
                        log::info!("MouseInput: {:?} {:?}", button, el_state);
                        let serial = SERIAL_COUNTER.next_serial();
                        let pointer = state.seat.get_pointer().unwrap();
                        let keyboard = state.seat.get_keyboard().unwrap();
                        let button_code = input_policy::evdev_mouse_button(button)
                            .expect("mouse button was checked by the event guard");
                        let p_state = match el_state {
                            ElementState::Pressed => smithay::backend::input::ButtonState::Pressed,
                            ElementState::Released => {
                                smithay::backend::input::ButtonState::Released
                            }
                        };
                        let time = start_time.elapsed().as_millis() as u32;
                        if p_state == smithay::backend::input::ButtonState::Pressed
                            && button == winit::event::MouseButton::Left
                        {
                            let mut focus_surface = None;
                            if let Some(pointer_state) = state.seat.get_pointer() {
                                if let Some(surface) = pointer_state.current_focus() {
                                    focus_surface = Some(surface);
                                }
                            }
                            if let Some(surface) = focus_surface {
                                log::info!(
                                    "Click-Focus: Setting keyboard focus to {:?}",
                                    surface.id()
                                );
                                keyboard.set_focus(&mut state, Some(surface.clone()), serial);
                                if let Some(toplevel) =
                                    state.toplevels.iter().find(|t| t.wl_surface() == &surface)
                                {
                                    toplevel.with_pending_state(|state| {
	                                        state.states.set(smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State::Activated);
	                                    });
                                    toplevel.send_configure();
                                    state.needs_redraw = true;
                                }
                            } else {
                                keyboard.set_focus(&mut state, None, serial);
                            }
                        }
                        if p_state == smithay::backend::input::ButtonState::Pressed
                            && button == winit::event::MouseButton::Left
                            && !state.pointer_input.freezes_absolute()
                        {
                            if let Some(target_id) = state.start_drag_request.take() {
                                let (cur_x, cur_y) = state
                                    .layout
                                    .tile_for_surface(&target_id)
                                    .map(|t| (t.position.x, t.position.y))
                                    .unwrap_or((0, 0));
                                let offset_x = last_mouse_pos.x - cur_x as f64;
                                let offset_y = last_mouse_pos.y - cur_y as f64;
                                state.drag_state = Some((target_id, (offset_x, offset_y)));
                                state.needs_redraw = true;
                            }
                        }
                        if p_state == smithay::backend::input::ButtonState::Released
                            && button == winit::event::MouseButton::Left
                        {
                            state.drag_state = None;
                            state.needs_redraw = true;
                        }
                        let event = ButtonEvent {
                            button: button_code,
                            state: p_state,
                            serial,
                            time,
                        };
                        state
                            .pointer_input
                            .button(button_code, el_state == ElementState::Pressed);
                        pointer.button(&mut state, &event);
                        pointer.frame(&mut state);
                    }
                    WindowEvent::MouseWheel { delta, phase, .. } => {
                        let time = start_time.elapsed().as_millis() as u32;
                        let scale_factor = state.scale_factor;
                        state.handle_pointer_axis(scale_factor, delta, phase, time);
                    }
                    WindowEvent::PinchGesture { delta, phase, .. } => {
                        let time = start_time.elapsed().as_millis() as u32;
                        state.handle_pinch_gesture(delta, phase, time);
                    }
                    WindowEvent::RotationGesture { delta, phase, .. } => {
                        let time = start_time.elapsed().as_millis() as u32;
                        state.handle_rotation_gesture(delta, phase, time);
                    }
                    WindowEvent::RedrawRequested if !renderer.ready_for_redraw() => {
                        pending_native_redraws.remove(&window_id);
                        failed_redraw_retries.remove(&window_id);
                        waiting_for_renderer.insert(window_id);
                        state.needs_redraw = true;
                        if renderer.uses_native_frame_source() {
                            renderer.request_redraw();
                        }
                    }
                    WindowEvent::RedrawRequested => {
                        waiting_for_renderer.remove(&window_id);
                        pending_native_redraws.remove(&renderer.window.id());
                        let (width, height) = {
                            let size = renderer.window.inner_size();
                            (size.width, size.height)
                        };
                        if width > 0 && height > 0 && renderer.ready_for_redraw() {
                            desktop_clock.record_frame_started(std::time::Instant::now());
                            let traced = state.trace_frames_for(None);
                            renderer.begin_trace_frame(traced.clone());
                            if width != renderer.width || height != renderer.height {
                                renderer.resize(width, height);
                            }
                            if renderer.clear(0.1, 0.1, 0.15, 1.0) {
                                failed_redraw_retries.remove(&window_id);
                                use smithay::reexports::wayland_server::Resource;
                                let mut rendered_count = 0;
                                let before_toplevels = state.toplevels.len();
                                let before_tiles = state.layout.tiles.len();
                                for tile in state.layout.tiles.iter() {
                                    if !tile.toplevel.wl_surface().is_alive() {
                                        renderer.evict_texture(&tile.toplevel.wl_surface().id());
                                    }
                                }
                                state.toplevels.retain(|t| t.wl_surface().is_alive());
                                state
                                    .layout
                                    .tiles
                                    .retain(|t| t.toplevel.wl_surface().is_alive());
                                if state.toplevels.len() != before_toplevels
                                    || state.layout.tiles.len() != before_tiles
                                {
                                    log::warn!(
                                        "CLEANUP: toplevels {} -> {}, tiles {} -> {}",
                                        before_toplevels,
                                        state.toplevels.len(),
                                        before_tiles,
                                        state.layout.tiles.len()
                                    );
                                }
                                let scale = state.scale_factor;
                                let (logical_width, logical_height) =
                                    layout::logical_size_from_physical(width, height, scale);
                                if (logical_width, logical_height) != last_layout_size {
                                    last_layout_size = (logical_width, logical_height);
                                    state.layout.set_view_size(logical_width, logical_height);
                                }
                                if state.layout.tiles.is_empty() {
                                    log::debug!("RENDER: No tiles to render");
                                } else {
                                    log::debug!("RENDER: {} tiles", state.layout.tiles.len());
                                }
                                state.popups.retain(|popup| popup.wl_surface().is_alive());
                                for tile in state.layout.tiles.iter() {
                                    let wl_surface = tile.toplevel.wl_surface();
                                    let x_offset = tile.position.x;
                                    let y_offset = tile.position.y;
                                    let phys_x = (x_offset as f64 * scale) as i32;
                                    let phys_y = (y_offset as f64 * scale) as i32;
                                    let phys_w = (tile.size.w as f64 * scale) as i32;
                                    let phys_h = (tile.size.h as f64 * scale) as i32;
                                    rendered_count += presentation::render_toplevel_tree(
                                        &mut renderer,
                                        &tile.toplevel,
                                        (x_offset, y_offset),
                                        scale,
                                    );
                                    rendered_count += presentation::render_toplevel_popups(
                                        &mut renderer,
                                        wl_surface,
                                        &state.popups,
                                        (x_offset, y_offset),
                                        scale,
                                    );
                                    let is_focused = state
                                        .seat
                                        .get_keyboard()
                                        .and_then(|k| k.current_focus())
                                        .map(|s| &s == wl_surface)
                                        .unwrap_or(false);
                                    let border_width = 4;
                                    // Only draw border when tile has enough margin — same NDC
                                    // clipping issue as shadow if we go negative.
                                    if is_focused
                                        && phys_x >= border_width
                                        && phys_y >= border_width
                                    {
                                        renderer.draw_border(
                                            phys_x - border_width,
                                            phys_y - border_width,
                                            phys_w + border_width * 2,
                                            phys_h + border_width * 2,
                                            border_width as f32,
                                        );
                                    }
                                }
                                if rendered_count > 0 || state.layout.tiles.is_empty() {
                                    blank_render_since = None;
                                } else {
                                    let now = std::time::Instant::now();
                                    let blank_since = *blank_render_since.get_or_insert(now);
                                    if now.duration_since(blank_since)
                                        >= std::time::Duration::from_secs(5)
                                        && now.duration_since(last_render_diagnostic)
                                            >= std::time::Duration::from_secs(5)
                                    {
                                        last_render_diagnostic = now;
                                        log::warn!(
                                            "RENDER: {} tiles have not produced a drawable surface for {}s",
                                            state.layout.tiles.len(),
                                            now.duration_since(blank_since).as_secs()
                                        );
                                    }
                                }
                                let mut completed_roots = Vec::new();
                                let mut deferred = false;
                                for tile in &state.layout.tiles {
                                    if presentation::toplevel_has_pending_buffer_uploads(
                                        &tile.toplevel,
                                        &state.popups,
                                    ) {
                                        deferred = true;
                                    } else {
                                        completed_roots.push(tile.toplevel.wl_surface().id());
                                    }
                                }
                                // One retained upload must not suppress another owner's
                                // submitted frame or make its callback wait for that upload.
                                let submitted_traces: Vec<_> = if deferred {
                                    completed_roots
                                        .iter()
                                        .flat_map(|root| state.trace_frames_for(Some(root)))
                                        .collect()
                                } else {
                                    traced.clone()
                                };
                                renderer.retain_trace_frames(&submitted_traces);
                                let submitted = match renderer.swap_buffers() {
                                    Ok(submitted) => submitted,
                                    Err(error) => {
                                        log::error!("Failed to swap buffers: {error}");
                                        false
                                    }
                                };
                                render_progress.record_submission(submitted, rendered_count);
                                if submitted {
                                    state.retire_trace_frames(&submitted_traces);
                                }
                                let presented_at = std::time::Instant::now();
                                if submitted {
                                    desktop_clock.record_submission(presented_at);
                                }
                                if let Some(redraw_since) = pending_redraw_since.take() {
                                    let wait_ms =
                                        presented_at.duration_since(redraw_since).as_secs_f64()
                                            * 1000.0;
                                    perf_max_redraw_wait_ms = perf_max_redraw_wait_ms.max(wait_ms);
                                    if wait_ms > 25.0 {
                                        perf_late_redraws = perf_late_redraws.saturating_add(1);
                                    }
                                }
                                if let Some((input_at, commit_baseline)) = pending_input_sample
                                    && state.commit_counter > commit_baseline
                                    && submitted
                                    && !deferred
                                {
                                    let sample =
                                        presented_at.duration_since(input_at).as_secs_f64()
                                            * 1000.0;
                                    input_to_present_ms = Some(
                                        input_to_present_ms
                                            .map(|previous| previous * 0.8 + sample * 0.2)
                                            .unwrap_or(sample),
                                    );
                                    pending_input_sample = None;
                                }
                                perf_redraws = perf_redraws.saturating_add(u64::from(submitted));
                                state.needs_redraw = deferred || !submitted;
                                if deferred && submitted {
                                    let t = state.start_time.elapsed().as_millis() as u32;
                                    for root in &completed_roots {
                                        state.send_frame_callbacks_for(Some(root), t);
                                    }
                                    flush_wayland_output(&mut display, &wayland_source);
                                    waiting_for_renderer.insert(window_id);
                                } else if submitted {
                                    let t = state.start_time.elapsed().as_millis() as u32;
                                    state.send_frame_callbacks_for(None, t);
                                    flush_wayland_output(&mut display, &wayland_source);
                                } else {
                                    failed_redraw_retries.insert(
                                        window_id,
                                        std::time::Instant::now()
                                            + std::time::Duration::from_millis(100),
                                    );
                                }
                            } else {
                                state.needs_redraw = true;
                                failed_redraw_retries.insert(
                                    window_id,
                                    std::time::Instant::now()
                                        + std::time::Duration::from_millis(100),
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::AboutToWait => {
                renderer.trim_retired_textures();
                let now = std::time::Instant::now();
                if let Some(parent_pid) = display_worker_parent
                    && now.duration_since(last_parent_check) >= std::time::Duration::from_secs(1)
                {
                    last_parent_check = now;
                    if !process_exists(parent_pid) {
                        log::info!(
                            "Dedicated display parent {} exited; closing worker",
                            parent_pid
                        );
                        target.exit();
                        return;
                    }
                }
                if now >= next_maintenance {
                    if state.host_clipboard_enabled() {
                        state.poll_host_clipboard();
                    }
                    reap_classic_connections(&mut active_classic_connections);
                    let previous_active_count = active_container_sessions.len();
                    reap_exited_managed_displays(
                        &mut managed_displays,
                        &mut active_container_sessions,
                        &mut lifecycle_cleanup,
                    );
                    sync_managed_displays(&managed_displays);
                    reap_exited_container_sessions(
                        &mut active_container_sessions,
                        &mut lifecycle_cleanup,
                    );
                    sync_active_container_sessions(&active_container_sessions);
                    if active_container_sessions.len() != previous_active_count {
                        sync_stoppable_profiles(
                            &active_container_sessions,
                            &pending_profile_operations,
                        );
                    }
                    next_maintenance = now + maintenance_interval;
                }
                let wayland_dispatch_pending = match dispatch_wayland_turn(&mut display, &mut state)
                {
                    Ok(pending) => pending,
                    Err(error) => {
                        log::error!("Wayland dispatch cannot continue safely: {error}");
                        target.exit();
                        return;
                    }
                };
                state.request_pending_guest_clipboard();
                reconcile_pointer_lock(
                    &mut state,
                    key_transitions.owner(),
                    &renderer.window,
                    &rootless_windows,
                );
                flush_wayland_output(&mut display, &wayland_source);
                wayland_source.rearm();
                state.refresh_native_cursor();
                let now = std::time::Instant::now();
                if state.needs_redraw && pending_redraw_since.is_none() {
                    pending_redraw_since = Some(now);
                }
                if pending_input_sample.is_some_and(|(input_at, _)| {
                    now.duration_since(input_at) >= std::time::Duration::from_millis(500)
                }) {
                    pending_input_sample = None;
                }
                if now.duration_since(perf_window_start) >= std::time::Duration::from_secs(1) {
                    let elapsed = now.duration_since(perf_window_start).as_secs_f64();
                    let redraw_delta = perf_redraws.saturating_sub(perf_last_redraws);
                    let commit_delta = state.commit_counter.saturating_sub(perf_last_commits);
                    render_progress.surface_commits = state.commit_counter;
                    render_progress.surface_upload = Some(metal_renderer::upload::transfers());
                    container_mode::record_performance_snapshot(
                        redraw_delta as f64 / elapsed,
                        commit_delta as f64 / elapsed,
                        if presentation_mode.is_rootless() {
                            rootless_windows.len()
                        } else {
                            state.layout.tiles.len()
                        },
                        state.needs_redraw,
                        state.pending_frame_callbacks.len(),
                        perf_late_redraws as f64 / elapsed,
                        perf_max_redraw_wait_ms,
                        input_to_present_ms,
                        state.native_cursor_diagnostics(),
                        render_progress,
                    );
                    perf_window_start = now;
                    perf_last_redraws = perf_redraws;
                    perf_last_commits = state.commit_counter;
                    perf_late_redraws = 0;
                    perf_max_redraw_wait_ms = 0.0;
                }
                let needs_maintenance = display_worker_parent.is_some()
                    || state.has_pending_host_clipboard_image()
                    || !state.toplevels.is_empty()
                    || !active_classic_connections.is_empty()
                    || !active_container_sessions.is_empty()
                    || !managed_displays.is_empty()
                    || !pending_launch_workers.is_empty()
                    || perf_redraws != perf_last_redraws
                    || pending_input_sample.is_some();
                let mut next_wakeup = needs_maintenance.then_some(next_maintenance);
                if let Some(due) = lifecycle_cleanup.next_wakeup() {
                    next_wakeup = Some(next_wakeup.map_or(due, |next| next.min(due)));
                }
                if let Some(due) =
                    cursor_clock.next_due(now, !state.cursor_frame_callbacks.is_empty())
                {
                    if due <= now {
                        cursor_clock.record_frame_started(now);
                        let time = state.start_time.elapsed().as_millis() as u32;
                        for callback in state.take_cursor_frame_callbacks() {
                            callback.done(time);
                        }
                        cursor_clock.record_submission(now);
                        flush_wayland_output(&mut display, &wayland_source);
                    } else {
                        next_wakeup = Some(next_wakeup.map_or(due, |next| next.min(due)));
                    }
                }
                if presentation_mode.is_rootless() {
                    rootless_clocks.retain(|id, _| rootless_windows.contains_key(id));
                    pending_native_redraws.retain(|id| rootless_windows.contains_key(id));
                    waiting_for_renderer.retain(|id| rootless_windows.contains_key(id));
                    if state.needs_redraw && state.rootless_dirty_surfaces.is_empty() {
                        state.rootless_dirty_surfaces.extend(
                            rootless_windows
                                .values()
                                .map(presentation::RootlessWindow::surface_id),
                        );
                    }
                    for (id, window) in &rootless_windows {
                        window.renderer.trim_retired_textures();
                        if pending_native_redraws.contains(id) || waiting_for_renderer.contains(id)
                        {
                            continue;
                        }
                        let root = window.surface_id();
                        let has_work = state.rootless_dirty_surfaces.contains(&root)
                            || state
                                .pending_frame_callbacks
                                .iter()
                                .any(|callback| callback.root_surface.as_ref() == Some(&root));
                        if !has_work {
                            continue;
                        }
                        let size = window.renderer.window.inner_size();
                        if size.width == 0 || size.height == 0 {
                            continue;
                        }
                        let clock = rootless_clocks.entry(*id).or_default();
                        if let Some(due) = clock.next_due(now, has_work) {
                            let due = failed_redraw_retries
                                .get(id)
                                .map_or(due, |retry| due.max(*retry));
                            if due <= now {
                                window.renderer.request_redraw();
                                pending_native_redraws.insert(*id);
                                state.rootless_dirty_surfaces.remove(&root);
                            } else {
                                next_wakeup = Some(next_wakeup.map_or(due, |next| next.min(due)));
                            }
                        }
                    }
                    state.needs_redraw = !state.rootless_dirty_surfaces.is_empty();
                } else if !pending_native_redraws.contains(&renderer.window.id())
                    && !waiting_for_renderer.contains(&renderer.window.id())
                    && renderer.width > 0
                    && renderer.height > 0
                {
                    let has_work = state.needs_redraw || !state.pending_frame_callbacks.is_empty();
                    let due = if renderer.uses_native_frame_source() {
                        has_work.then_some(now)
                    } else {
                        desktop_clock.next_due(now, has_work)
                    };
                    if let Some(due) = due {
                        let due = failed_redraw_retries
                            .get(&renderer.window.id())
                            .map_or(due, |retry| due.max(*retry));
                        if due <= now {
                            renderer.request_redraw();
                            pending_native_redraws.insert(renderer.window.id());
                        } else {
                            next_wakeup = Some(next_wakeup.map_or(due, |next| next.min(due)));
                        }
                    }
                }
                // A yielded backend may hold complete requests in userspace even
                // after its socket FD was drained. One next-turn continuation is
                // necessary until it reports no pending work; never idle-poll it.
                if container_event_signal.finish_turn() || wayland_dispatch_pending {
                    let due = std::time::Instant::now() + std::time::Duration::from_millis(1);
                    next_wakeup = Some(next_wakeup.map_or(due, |next| next.min(due)));
                }
                target.set_control_flow(
                    next_wakeup.map_or(ControlFlow::Wait, ControlFlow::WaitUntil),
                );
            }
            Event::Resumed => {
                // Install menu bar once, after winit's applicationDidFinishLaunching.
                if let Some(sender) = pending_menu.take() {
                    // SAFETY: Resumed always fires on the main thread
                    let mtm = unsafe { objc2_foundation::MainThreadMarker::new_unchecked() };
                    menu_bar::setup_menu(
                        &connections_for_menu,
                        &container_sessions_for_menu,
                        sender.clone(),
                        mtm,
                    );
                    if display_worker_slot.is_none() {
                        machines::initialize(sender.clone());
                    }
                    if !startup::is_developer_preview() {
                        apple_update_notice::probe(sender.clone());
                        app_update::probe(sender.clone());
                    }
                    container_mode::set_event_sender(sender);
                    // Disable macOS tab bar via NSView -> NSWindow
                    {
                        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                        if let Ok(handle) = renderer.window.window_handle() {
                            if let RawWindowHandle::AppKit(h) = handle.as_raw() {
                                let ns_view = h.ns_view.as_ptr() as *mut objc2::runtime::AnyObject;
                                // -[NSView window] returns id (@), not *mut c_void (^v)
                                let ns_win: *mut objc2::runtime::AnyObject =
                                    unsafe { objc2::msg_send![ns_view, window] };
                                if !ns_win.is_null() {
                                    menu_bar::disable_window_tabbing(
                                        ns_win as *mut std::ffi::c_void,
                                    );
                                }
                            }
                        }
                    }
                    log::info!("macOS menu bar installed");
                }
            }
            Event::Suspended => {
                if desktop_background.is_active() {
                    retire_input_window(
                        &mut state,
                        &mut key_transitions,
                        &renderer.window,
                        start_time.elapsed().as_millis() as u32,
                    );
                    if let Err(error) = desktop_background.restore(&renderer.window) {
                        log::warn!("Could not restore suspended desktop role: {error}");
                    }
                    menu_bar::set_desktop_background_active(desktop_background.is_active());
                    renderer.window.set_visible(false);
                }
            }
            Event::LoopExiting => {
                lifecycle_producers::GLOBAL.close();
                if display_worker_slot.is_none() {
                    machines::shutdown();
                    if let Some(mtm) = objc2_foundation::MainThreadMarker::new() {
                        menu_bar::remove_status_item(mtm);
                    }
                }
                if let Err(error) = desktop_background.restore(&renderer.window) {
                    log::warn!("Could not restore desktop role during shutdown: {error}");
                }
                menu_bar::set_desktop_background_active(desktop_background.is_active());
                release_pointer_lock(&mut state, &renderer.window);
                wayland_source.stop();
                macos_gestures::uninstall_all_swipe_recognizers();
                for connection in active_classic_connections.drain(..) {
                    session_lifecycle::queue_classic_child(
                        connection.child,
                        &mut lifecycle_cleanup,
                    );
                }
                while let Some(index) = active_container_sessions
                    .first()
                    .map(|session| session.profile_id)
                {
                    let _ = stop_active_container_session(
                        &mut active_container_sessions,
                        index,
                        &mut lifecycle_cleanup,
                    );
                }
                for managed in managed_displays.drain(..) {
                    queue_display_cleanup(
                        managed.worker,
                        managed.slot,
                        false,
                        &mut lifecycle_cleanup,
                    );
                }
                let producer_deadline =
                    std::time::Instant::now() + std::time::Duration::from_secs(60);
                loop {
                    let producers_idle_before_drain = lifecycle_producers::GLOBAL.active() == 0;
                    let drained = shutdown::drain_owned_results(
                        &loop_receiver,
                        &container_event_signal,
                        &mut pending_profile_operations,
                        &mut pending_launch_workers,
                        &mut lifecycle_cleanup,
                    );
                    lifecycle_cleanup.poll();
                    if producers_idle_before_drain && drained == 0 {
                        break;
                    }
                    if std::time::Instant::now() >= producer_deadline {
                        log::error!(
                            "Shutdown producer deadline exceeded; retaining unresolved attempt ownership"
                        );
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                shutdown::retain_remainders(
                    std::mem::take(&mut pending_profile_operations),
                    std::mem::take(&mut pending_launch_workers),
                    &mut lifecycle_cleanup,
                );
                if display_worker_slot.is_some() {
                    session_lifecycle::queue_runtime_directory_cleanup(
                        runtime_dir.clone(),
                        &mut lifecycle_cleanup,
                    );
                }
                if !lifecycle_cleanup.finish(std::time::Duration::from_secs(15)) {
                    log::warn!(
                        "Shutdown cleanup exceeded its deadline; runtime ownership labels are retained for diagnosis"
                    );
                }
                sync_managed_displays(&managed_displays);
                if let Some(path) = control_socket_path.as_deref() {
                    control_api::remove_socket(path);
                }
                if let Some(mut writer) = trace_writer.take() {
                    match writer.finish_timeout(std::time::Duration::from_millis(500)) {
                        Ok(Some(_)) => {}
                        Ok(None) => log::warn!(
                            "Latency capture drain timed out; final trace persistence is unconfirmed"
                        ),
                        Err(error) => log::warn!("Latency capture could not be finalized: {error}"),
                    }
                }
            }
            _ => {}
        }
        reconcile_pointer_lock(
            &mut state,
            key_transitions.owner(),
            &renderer.window,
            &rootless_windows,
        );
        if input_event {
            flush_wayland_output(&mut display, &wayland_source);
            if let Some(id) = input_trace {
                state.latency_trace.record(
                    latency_trace::Stage::HostInputHandled,
                    latency_trace::Tags {
                        correlation_id: Some(latency_trace::Tag::U64(id)),
                        ..Default::default()
                    },
                );
                if let Some(tags) =
                    latency_trace::forwarded_keyboard_tags(id, state.trace_forwarded)
                {
                    state
                        .latency_trace
                        .record(latency_trace::Stage::Forwarded, tags);
                }
            }
        }
    })
}
