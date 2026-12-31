//! Only the signed sibling helper owns VZ objects. One child, one ordered
//! command pipe, and one bounded event stream per running machine.
use serde::Deserialize;
use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use super::{
    Boot, Entry, GuestCatalog, Provider, State, Translation, WindowsD3D12, WindowsGraphics,
    WindowsReport, viewer,
};
use crate::config_file::invalid;
use crate::container_sessions::ProfileId;

#[derive(Debug, Clone, Default, Deserialize, serde::Serialize)]
pub(crate) struct Availability {
    pub available: bool,
    // Provider errors can contain local paths. Keep them off the control socket.
    #[serde(default, skip_serializing)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, serde::Serialize)]
pub(crate) struct Limits {
    pub arch: String,
    pub min_cpus: u32,
    pub max_cpus: u32,
    pub min_memory_mib: u64,
    pub max_memory_mib: u64,
    // Older helpers only returned "ready" after successfully creating a VZ host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vz: Option<Availability>,
    #[serde(default)]
    pub macos: Availability,
    #[serde(default)]
    pub rosetta: Availability,
    #[serde(default)]
    pub windows_hvf: Availability,
    #[serde(default)]
    pub windows_tcg: Availability,
    #[serde(default)]
    pub surface_viewer: bool,
    #[serde(default)]
    pub bridge_media: bool,
    #[serde(default)]
    pub viewer_choices: bool,
    #[serde(default)]
    pub viewer_clipboard: bool,
    #[serde(default)]
    pub viewer_playback: bool,
    #[serde(default)]
    pub data_iso: bool,
    #[serde(default)]
    pub windows_diagnostics_iso: bool,
    #[serde(default)]
    pub linux_offline: bool,
    #[serde(default)]
    pub installer_once: bool,
}

// The chooser grants one open file, never a path for the worker to resolve later.
#[derive(Clone)]
pub(crate) struct SelectedMedia {
    file: Arc<File>,
    stamp: String,
    purpose: MediaPurpose,
}

#[derive(Clone)]
enum MediaPurpose {
    Data,
    Installer(String),
    WindowsDiagnostics(String, Option<&'static str>),
}

impl std::fmt::Debug for SelectedMedia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SelectedMedia")
    }
}

impl SelectedMedia {
    fn stamp(meta: &Metadata) -> String {
        format!(
            "{}:{}:{}:{}:{}:{}:{}",
            meta.dev() as u32,
            meta.ino(),
            meta.len(),
            meta.mtime(),
            meta.mtime_nsec(),
            meta.ctime(),
            meta.ctime_nsec()
        )
    }

    pub(super) fn open(path: &Path, install: Option<&Entry>) -> io::Result<Self> {
        let rejected = || {
            invalid(if install.is_some() {
                "Choose a local, unlinked installer for this guest (up to 32 GiB)."
            } else {
                "Choose a local, unlinked, non-bootable data ISO (up to 8 GiB)."
            })
        };
        let raw = path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("raw"));
        let iso = path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("iso"));
        if !path.is_absolute()
            || !(iso || raw && install.is_some_and(|e| e.spec.provider.windows()))
        {
            return Err(rejected());
        }
        let purpose = if let Some(entry) = install {
            Boot::InstallerOnce.check_provider(entry)?;
            MediaPurpose::Installer(entry.storage_binding()?)
        } else {
            MediaPurpose::Data
        };
        let min = if raw { 256u64 << 20 } else { 65536 };
        let max = if install.is_some() {
            32u64 << 30
        } else {
            8u64 << 30
        };
        let sector = if raw { 512 } else { 2048 };
        let named = path.symlink_metadata().map_err(|_| rejected())?;
        if !named.is_file()
            || named.nlink() != 1
            || !(min..=max).contains(&named.len())
            || named.len() % sector != 0
        {
            return Err(rejected());
        }
        // Darwin O_NOFOLLOW_ANY rejects symlinks in parent components too.
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(0x2000_0000 | libc::O_CLOEXEC | libc::O_NONBLOCK | libc::O_NOCTTY)
            .open(path)
            .map_err(|_| rejected())?;
        let meta = file.metadata()?;
        let stamp = Self::stamp(&meta);
        if file.as_raw_fd() < 3
            || !meta.is_file()
            || meta.nlink() != 1
            || Self::stamp(&named) != stamp
        {
            return Err(rejected());
        }
        let mut volume = std::mem::MaybeUninit::<libc::statfs>::uninit();
        // fstatfs fills the structure on success. Never hand a remote descriptor
        // to the helper, even if a network volume appears under a local path.
        if unsafe { libc::fstatfs(file.as_raw_fd(), volume.as_mut_ptr()) } != 0
            || unsafe { volume.assume_init() }.f_flags & libc::MNT_LOCAL as u32 == 0
        {
            return Err(rejected());
        }
        Ok(Self {
            file: Arc::new(file),
            stamp,
            purpose,
        })
    }

    pub(super) fn open_windows_diagnostics(
        path: &Path,
        entry: &Entry,
        pin: Option<&'static str>,
    ) -> io::Result<Self> {
        Boot::WindowsDiagnosticsIso.check_provider(entry)?;
        let storage = entry.storage_binding()?;
        let mut grant = Self::open(path, None).map_err(|e| {
            if pin.is_some() {
                invalid(TOOLS_MISMATCH)
            } else {
                e
            }
        })?;
        grant.purpose = MediaPurpose::WindowsDiagnostics(storage, pin);
        Ok(grant)
    }

    // This runs on the machine worker, not the AppKit thread. Hash only the
    // granted local descriptor, leaving its offset unchanged for inheritance.
    fn check_tools(&self, pin: &str) -> io::Result<()> {
        use sha2::{Digest, Sha256};
        use std::os::unix::fs::FileExt;
        let len = self.file.metadata()?.len();
        if len > 32 << 20 {
            return Err(invalid(TOOLS_MISMATCH));
        }
        let mut hash = Sha256::new();
        let mut buffer = [0u8; 65536];
        let mut pos = 0;
        while pos < len {
            let size = buffer.len().min((len - pos) as usize);
            self.file
                .read_exact_at(&mut buffer[..size], pos)
                .map_err(|_| invalid(TOOLS_MISMATCH))?;
            hash.update(&buffer[..size]);
            pos += size as u64;
        }
        if format!("{:x}", hash.finalize()) != pin {
            return Err(invalid(TOOLS_MISMATCH));
        }
        Ok(())
    }

    pub(super) fn boot(&self) -> Boot {
        match &self.purpose {
            MediaPurpose::Data => Boot::DataIso,
            MediaPurpose::Installer(_) => Boot::InstallerOnce,
            MediaPurpose::WindowsDiagnostics(..) => Boot::WindowsDiagnosticsIso,
        }
    }

    fn inherit(&self, cmd: &mut Command, storage: &str) -> io::Result<()> {
        if matches!(&self.purpose, MediaPurpose::Installer(target) | MediaPurpose::WindowsDiagnostics(target, _)
                    if target.as_str() != storage)
        {
            return Err(invalid("Virtual machine files changed during setup."));
        }
        if let MediaPurpose::WindowsDiagnostics(_, Some(pin)) = &self.purpose {
            self.check_tools(pin)?;
        }
        if Self::stamp(&self.file.metadata()?) != self.stamp {
            return Err(invalid("The selected image changed. Choose it again."));
        }
        let file = Arc::clone(&self.file);
        cmd.arg(format!("{}:{}", file.as_raw_fd(), self.stamp));
        // Only the forked child changes its descriptor flags. No parent-wide
        // inheritance window, and only async-signal-safe operations after fork.
        unsafe {
            cmd.pre_exec(move || {
                if libc::fcntl(file.as_raw_fd(), libc::F_SETFD, 0) == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Ok(())
    }
}

const TOOLS_MISMATCH: &str = "The included Windows tools disc is missing or does not match this build. Restore the matching ISO beside Cocoa-Way.";
const UNSUPPORTED: &str = "Unsupported virtualization capabilities.";

// Only Host.Unavailable diagnostics may reach the picker from a failed VZ probe.
fn vz_diagnostic(reason: &str) -> &str {
    match reason {
        "Rebuild or re-sign cocoa-way-vm with com.apple.security.virtualization enabled."
        | "Run the native arm64 cocoa-way-vm helper instead of using Rosetta."
        | "Virtualization is unavailable. Run the native helper on a supported Mac with virtualization enabled." => {
            reason
        }
        _ => UNSUPPORTED,
    }
}

impl Limits {
    pub const GUESTS: [(Provider, Translation); 5] = [
        (Provider::Linux, Translation::Native),
        (Provider::Linux, Translation::Rosetta),
        (Provider::MacOS, Translation::Native),
        (Provider::WindowsHvf, Translation::Native),
        (Provider::WindowsTcg, Translation::Native),
    ];

    pub fn first_supported(&self) -> Option<usize> {
        Self::GUESTS.iter().position(|&(p, t)| self.supports(p, t))
    }

    pub(super) fn from_probe(reply: serde_json::Value) -> io::Result<Self> {
        // Only an omitted field has the legacy meaning, not an explicit null.
        if reply.get("vz").is_some_and(serde_json::Value::is_null) {
            return Err(invalid(UNSUPPORTED));
        }
        let mut limits: Self = serde_json::from_value(reply).map_err(|_| invalid(UNSUPPORTED))?;
        if limits.arch != super::library::architecture()
            || limits.min_cpus == 0
            || limits.min_cpus > limits.max_cpus
            || limits.min_memory_mib == 0
            || limits.min_memory_mib > limits.max_memory_mib
            || limits.first_supported().is_none()
        {
            return Err(invalid(UNSUPPORTED));
        }
        if let Some(vz) = limits.vz.as_mut().filter(|v| !v.available) {
            vz.reason = Some(vz_diagnostic(vz.reason.as_deref().unwrap_or_default()).into());
            limits.macos = vz.clone();
            limits.rosetta = vz.clone();
            limits.surface_viewer = false;
            limits.bridge_media = false;
        }
        limits.viewer_choices = limits.supports_viewer_choices();
        limits.viewer_clipboard &= limits.viewer_choices;
        limits.viewer_playback &= limits.viewer_choices;
        limits.windows_diagnostics_iso = limits.supports_windows_diagnostics_iso();
        Ok(limits)
    }

    pub(super) fn supports_windows_diagnostics_iso(&self) -> bool {
        self.windows_diagnostics_iso
            && self.data_iso
            && self.supports(Provider::WindowsHvf, Translation::Native)
    }

    fn supports_viewer_choices(&self) -> bool {
        self.viewer_choices && self.surface_viewer && self.bridge_media && self.arch == "arm64"
    }

    pub(super) fn supports_viewer_clipboard(&self) -> bool {
        self.viewer_clipboard && self.supports_viewer_choices()
    }

    pub(super) fn supports_viewer_playback(&self) -> bool {
        self.viewer_playback && self.supports_viewer_choices()
    }

    pub fn availability(
        &self,
        provider: Provider,
        translation: Translation,
    ) -> Option<&Availability> {
        if !provider.windows() && self.vz.as_ref().is_some_and(|vz| !vz.available) {
            return self.vz.as_ref();
        }
        match (provider, translation) {
            (Provider::Linux, Translation::Native) => self.vz.as_ref(),
            (Provider::Linux, Translation::Rosetta) => Some(&self.rosetta),
            (Provider::MacOS, _) => Some(&self.macos),
            (Provider::WindowsHvf, _) => Some(&self.windows_hvf),
            (Provider::WindowsTcg, _) => Some(&self.windows_tcg),
        }
    }

    pub fn supports(&self, provider: Provider, translation: Translation) -> bool {
        (provider == Provider::Linux || translation == Translation::Native)
            && (provider == Provider::WindowsTcg || provider.guest_arch(&self.arch) == self.arch)
            && (translation != Translation::Rosetta || self.arch == "arm64")
            && self
                .availability(provider, translation)
                .is_none_or(|c| c.available)
    }
}

fn select(cmd: &mut Command, provider: Provider, translation: Translation) {
    let option = match (provider, translation) {
        (Provider::Linux, Translation::Native) => return,
        (Provider::Linux, Translation::Rosetta) => "--linux-rosetta",
        (Provider::MacOS, _) => "--macos",
        (Provider::WindowsHvf, _) => "--windows-hvf",
        (Provider::WindowsTcg, _) => "--windows-tcg",
    };
    cmd.arg(option);
}

#[derive(Debug, Deserialize)]
pub(super) struct Event {
    pub state: State,
    #[serde(default)]
    pub data_iso_attached: bool,
    #[serde(default)]
    windows_diagnostics_iso: bool,
    #[serde(default)]
    pub linux_offline: bool,
    #[serde(default)]
    pub installer_once: bool,
    #[serde(default)]
    pub console: bool,
    #[serde(default)]
    pub shutdown_requested: bool,
    pub install_percent: Option<u8>,
    pub message: Option<String>,
    #[serde(skip)]
    pub guest_catalog: Option<GuestCatalog>,
    #[serde(skip)]
    pub windows_graphics: Option<WindowsReport>,
    #[serde(skip)]
    pub viewer: Option<viewer::Report>,
}

impl Event {
    pub(super) fn issue(&mut self, previous: Option<String>) -> Option<String> {
        // Port release immediately follows a viewer error. It is cleanup,
        // not recovery. A new command or round clears the diagnostic.
        self.message.take().or_else(|| {
            previous.filter(|_| self.viewer.as_ref().is_some_and(viewer::Report::released))
        })
    }
}

pub(super) struct Helper(pub PathBuf);

impl Helper {
    fn command(&self) -> io::Result<Command> {
        if objc2_foundation::NSProcessInfo::processInfo()
            .operatingSystemVersion()
            .majorVersion
            < 13
        {
            return Err(invalid("Virtual machines require macOS 13 or later."));
        }
        if !self.0.is_absolute() || !self.0.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Err(invalid(
                "Virtualization helper missing. Install the complete Cocoa-Way app.",
            ));
        }
        let mut cmd = Command::new(&self.0);
        cmd.env_remove("COCOA_WAY_VM_STORAGE");
        cmd.current_dir("/");
        Ok(cmd)
    }

    fn query(&self, cmd: Command, want: &str) -> io::Result<serde_json::Value> {
        let out =
            crate::runtime_commands::capture(cmd, Duration::from_secs(15)).map_err(invalid)?;
        let result = serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap_or_default();
        if !out.status.success() || result["state"] != want {
            let detail = result["message"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    String::from_utf8_lossy(&out.stderr)
                        .chars()
                        .take(512)
                        .collect()
                });
            if detail.trim().is_empty() {
                return Err(invalid(format!(
                    "Virtualization helper: {}. Check macOS support and signing.",
                    out.status
                )));
            }
            return Err(invalid(detail));
        }
        Ok(result)
    }

    pub fn probe(&self) -> io::Result<Limits> {
        let mut cmd = self.command()?;
        cmd.arg("--probe");
        let reply = self
            .query(cmd, "ready")
            .map_err(|e| invalid(vz_diagnostic(&e.to_string())))?;
        Limits::from_probe(reply)
    }

    pub fn prepare(
        &self,
        bundle: &Path,
        id: ProfileId,
        provider: Provider,
        translation: Translation,
    ) -> io::Result<[u64; 2]> {
        let mut cmd = self.command()?;
        cmd.arg("--prepare").arg(bundle).arg(id.to_string());
        select(&mut cmd, provider, translation);
        let mut reply = self.query(cmd, "prepared")?;
        serde_json::from_value(reply["prepared_inodes"].take()).map_err(invalid)
    }

    pub(super) fn run_command(
        &self,
        entry: &Entry,
        boot: Boot,
        limits: &Limits,
        media: Option<&SelectedMedia>,
    ) -> io::Result<Command> {
        boot.check_provider(entry)?;
        boot.check_options(Some(limits))?;
        if boot == Boot::DataIso && !limits.data_iso {
            return Err(invalid(
                "This VM helper does not support data ISO attachment.",
            ));
        }
        if boot == Boot::WindowsDiagnosticsIso && !limits.supports_windows_diagnostics_iso() {
            return Err(invalid(
                "This VM helper does not support Windows diagnostics with a data ISO.",
            ));
        }
        if boot == Boot::InstallerOnce && !limits.installer_once {
            return Err(invalid(
                "This VM helper does not support one-time installers.",
            ));
        }
        let mut cmd = self.command()?;
        let storage = entry.storage_binding()?;
        // Older workers must reject these verbs, not silently boot the saved media.
        cmd.arg(match boot {
            Boot::DataIso => "--run-data-iso-v1",
            Boot::WindowsDiagnosticsIso => "--run-windows-diagnostics-iso-v1",
            Boot::InstallerOnce => "--run-installer-once-v1",
            _ => "--run",
        })
        .arg(&entry.bundle)
        .arg(entry.spec.id.to_string())
        .env("COCOA_WAY_VM_STORAGE", &storage);
        select(&mut cmd, entry.spec.provider, entry.spec.translation);
        if entry.offline {
            if entry.spec.provider != Provider::Linux || !limits.linux_offline {
                return Err(invalid("This VM helper does not support offline Linux."));
            }
            cmd.arg("--linux-offline-v1");
        }
        match boot {
            Boot::Disk | Boot::DataIso | Boot::WindowsDiagnosticsIso | Boot::InstallerOnce => {}
            Boot::Installer => {
                cmd.arg("--installer");
            }
            Boot::GuestTools => {
                cmd.arg("--guest-tools");
            }
            Boot::WindowsDiagnostics => {
                cmd.arg("--windows-diagnostics");
            }
            Boot::Viewer | Boot::ViewerClipboard | Boot::ViewerAudio { .. } => {
                cmd.arg("--surface-viewer");
                if boot.clipboard() {
                    cmd.args(["--clipboard-text", "--clipboard-png"]);
                }
                cmd.arg("--on-demand");
                if boot.playback() {
                    cmd.arg("--audio-output");
                }
                if limits.bridge_media {
                    cmd.arg("--bridge-media");
                }
                cmd.arg("--manual-start");
            }
        }
        match (boot, media) {
            (_, Some(grant)) if boot == grant.boot() => grant.inherit(&mut cmd, &storage)?,
            (Boot::DataIso | Boot::WindowsDiagnosticsIso | Boot::InstallerOnce, None)
            | (_, Some(_)) => return Err(invalid("Invalid one-time media boot mode.")),
            _ => {}
        }
        Ok(cmd)
    }

    pub fn start(
        &self,
        entry: &Entry,
        boot: Boot,
        limits: &Limits,
        media: Option<SelectedMedia>,
        mut report: impl FnMut(Option<io::Result<Event>>) -> bool + Send + 'static,
    ) -> io::Result<Process> {
        let mut cmd = self.run_command(entry, boot, limits, media.as_ref())?;
        let guest_arch = entry.spec.arch.clone();
        let offline = entry.offline;
        let mut proc = Process(
            cmd.stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit())
                .spawn()?,
        );
        let fd = proc.0.stdin.as_ref().unwrap().as_raw_fd();
        // A wedged macOS guest or modal console must not stall other VMs.
        if unsafe { libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK) } < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut reader = BufReader::new(proc.0.stdout.take().unwrap());
        thread::Builder::new()
            .name("cw-vm-events".into())
            .spawn(move || {
                loop {
                    match read_event(&mut reader, boot, &guest_arch, offline) {
                        Ok(Some(event)) => {
                            if !report(Some(Ok(event))) {
                                return;
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            if !report(Some(Err(e))) {
                                return;
                            }
                            // Protocol failure requests a graceful stop. Do not
                            // report EOF until the helper actually closes stdout.
                            let _ = io::copy(&mut reader, &mut io::sink());
                            break;
                        }
                    }
                }
                report(None);
            })?;
        Ok(proc)
    }
}

pub(super) fn read_event(
    reader: &mut impl BufRead,
    boot: Boot,
    guest_arch: &str,
    offline: bool,
) -> io::Result<Option<Event>> {
    let mut line = Vec::new();
    if reader.take(16 * 1024).read_until(b'\n', &mut line)? == 0 {
        return Ok(None);
    }
    if !line.ends_with(b"\n") {
        return Err(invalid("Incomplete virtual machine event."));
    }
    // Decode the optional payload separately: bad guest data must never enter
    // the helper protocol failure path, which closes the VM's command pipe.
    let mut event: Event = serde_json::from_slice(&line).map_err(invalid)?;
    let live = matches!(
        event.state,
        State::Running | State::Paused | State::Pausing | State::Resuming | State::Stopping
    );
    if event.linux_offline != (offline && live) || (offline && event.state == State::Installing) {
        return Err(invalid(
            "The VM helper did not confirm the Linux network mode.",
        ));
    }
    if event.installer_once != (boot == Boot::InstallerOnce && live)
        || (boot == Boot::InstallerOnce && event.state == State::Installing)
    {
        return Err(invalid(
            "The VM helper did not confirm one-time installer mode.",
        ));
    }
    let combined = boot == Boot::WindowsDiagnosticsIso;
    let data_iso = boot == Boot::DataIso || combined;
    if event.data_iso_attached != (data_iso && live)
        || (data_iso && event.state == State::Installing)
    {
        return Err(invalid(
            "The VM helper did not confirm the requested data ISO mode.",
        ));
    }
    if event.windows_diagnostics_iso != (combined && live)
        || (combined && (guest_arch != "arm64" || offline))
    {
        return Err(invalid(
            "The VM helper did not confirm Windows diagnostics with a data ISO.",
        ));
    }
    if boot == Boot::GuestTools {
        event.guest_catalog = GuestCatalog::decode(&line, guest_arch);
    } else if (boot == Boot::WindowsDiagnostics || (combined && live)) && guest_arch == "arm64" {
        event.windows_graphics = read_windows_report(&line);
    } else if boot.is_viewer()
        && guest_arch == "arm64"
        && event.state == State::Running
        && !event.shutdown_requested
    {
        event.viewer = viewer::Report::decode(&line, &mut event.message);
    }
    Ok(Some(event))
}

// A malformed optional DX12 field must neither discard a valid DX11 result
// nor tear down the VM. Only consume both results from the same event.
fn read_windows_report(line: &[u8]) -> Option<WindowsReport> {
    #[derive(Deserialize)]
    struct Report {
        windows_graphics: Option<WindowsGraphics>,
    }
    #[derive(Deserialize)]
    struct Extension {
        windows_d3d12: WindowsD3D12,
    }
    use WindowsGraphics::*;
    let d3d11 = match serde_json::from_slice::<Report>(line) {
        Ok(report) => report.windows_graphics?,
        Err(_) => Unavailable,
    };
    let d3d12 = match d3d11 {
        Waiting | Unsupported | Unavailable => None,
        _ => serde_json::from_slice::<Extension>(line)
            .ok()
            .map(|row| row.windows_d3d12),
    };
    Some(WindowsReport { d3d11, d3d12 })
}

pub(super) struct Process(Child);
impl Process {
    pub fn send(&mut self, command: &str) -> io::Result<()> {
        let input = self
            .0
            .stdin
            .as_mut()
            .ok_or_else(|| invalid("Console has disconnected."))?;
        input.write_all(format!("{command}\n").as_bytes())
    }

    pub fn close(&mut self) {
        self.0.stdin.take();
    }

    pub fn finish(&mut self, deadline: Instant) -> io::Result<()> {
        self.close();
        loop {
            if let Some(status) = self.0.try_wait()? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(invalid(format!("Virtual machine helper exited: {status}")))
                };
            }
            if Instant::now() >= deadline {
                return Err(invalid("Virtual machine helper did not exit in time."));
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

// FVPROV1 26168 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiY2FlZTYzNzZmMWE5NDQ0ZmVlNWU4NDk4ZWZiNzMzODcwMTlhOTU5YzIxZjFiMzNiMmVlNjQwODhmZjIyN2ZiNiIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2Uvc3JjL21hY2hpbmVzL3dvcmtlci5ycyJ9LCJzaWduYXR1cmVzIjpbeyJrZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwicHVibGljX2tleV9oZXgiOiJhZGIzZTE3Y2QxMmY5NTZkMDA3MGUxNjYzZjUzMTUzN2ZjZWRmNzMwOGQwMTY1OGZlYTQ1NmZlZWE4ZjdmYmM1Iiwic2lnbmF0dXJlX2hleCI6IjE0YjZkMTAyYzczZWU0MDA1MGVlYTJjNGUyNTUwOGMxZjU3YmI0OTBiNTBlODIxYWY1M2MzM2Y0Y2MwMWI0MTEzYWNlMWY2ZGQxOGQzZjU2ODc3OTdjNDVhNzMzZGY3NWRiODFmODliZThhMTFmMTRiM2M5MWNkZjhmNzg1NDAyIn1dfV0= FVPROV1-END
