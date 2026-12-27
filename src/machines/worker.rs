//! Only the signed sibling helper owns VZ objects. One child, one ordered
//! command pipe, and one bounded event stream per running machine.
use serde::Deserialize;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use super::{Boot, Entry, GuestCatalog, Provider, State, Translation, viewer};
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
}

impl Limits {
    pub fn availability(
        &self,
        provider: Provider,
        translation: Translation,
    ) -> Option<&Availability> {
        match (provider, translation) {
            (Provider::Linux, Translation::Native) => None,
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
    pub console: bool,
    #[serde(default)]
    pub shutdown_requested: bool,
    pub install_percent: Option<u8>,
    pub message: Option<String>,
    #[serde(skip)]
    pub guest_catalog: Option<GuestCatalog>,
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
        let limits: Limits = serde_json::from_value(self.query(cmd, "ready")?).map_err(invalid)?;
        if limits.arch != super::library::architecture()
            || limits.min_cpus == 0
            || limits.min_cpus > limits.max_cpus
            || limits.min_memory_mib == 0
            || limits.min_memory_mib > limits.max_memory_mib
        {
            return Err(invalid("Unsupported virtualization capabilities."));
        }
        Ok(limits)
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
    ) -> io::Result<Command> {
        if boot == Boot::GuestTools && entry.spec.provider != Provider::Linux {
            return Err(invalid("Guest Tools require a Linux disk boot."));
        }
        if boot == Boot::Viewer {
            viewer::check_boot(entry)?;
        }
        let mut cmd = self.command()?;
        cmd.arg("--run")
            .arg(&entry.bundle)
            .arg(entry.spec.id.to_string())
            .env("COCOA_WAY_VM_STORAGE", entry.storage_binding()?);
        select(&mut cmd, entry.spec.provider, entry.spec.translation);
        match boot {
            Boot::Disk => {}
            Boot::Installer => {
                cmd.arg("--installer");
            }
            Boot::GuestTools => {
                cmd.arg("--guest-tools");
            }
            Boot::Viewer => {
                cmd.args(["--surface-viewer", "--on-demand"]);
                if limits.bridge_media {
                    cmd.arg("--bridge-media");
                }
                cmd.arg("--manual-start");
            }
        }
        Ok(cmd)
    }

    pub fn start(
        &self,
        entry: &Entry,
        boot: Boot,
        limits: &Limits,
        mut report: impl FnMut(Option<io::Result<Event>>) -> bool + Send + 'static,
    ) -> io::Result<Process> {
        let mut cmd = self.run_command(entry, boot, limits)?;
        let guest_arch = entry.spec.arch.clone();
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
                    match read_event(&mut reader, boot, &guest_arch) {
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
    if boot == Boot::GuestTools {
        event.guest_catalog = GuestCatalog::decode(&line, guest_arch);
    } else if boot == Boot::Viewer
        && guest_arch == "arm64"
        && event.state == State::Running
        && !event.shutdown_requested
    {
        event.viewer = viewer::Report::decode(&line, &mut event.message);
    }
    Ok(Some(event))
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
