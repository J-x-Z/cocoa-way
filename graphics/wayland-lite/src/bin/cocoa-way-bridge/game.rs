//! Dedicated offline UMU launch. The host still authorizes each start.
use super::{OutputConfig, invalid};
use std::{ffi::OsString, fs, io};

pub(super) const USAGE: &str = "cocoa-way-bridge check /bin/bash | app --private-display --window-state --paired-motion /bin/bash /host/Ready/primary.sh --prepared umu11 PID";

pub(super) fn prepared(args: &[OsString]) -> bool {
    // This is the Wine server PID. The primary Wayland peer registers its
    // own PID later over CW_PRIMARY_FD; it must never be inferred from argv.
    let Some((pid, command)) = args.split_last() else {
        return false;
    };
    command
        == [
            "app",
            "--private-display",
            "--window-state",
            "--paired-motion",
            "/bin/bash",
            "/host/Ready/primary.sh",
            "--prepared",
            "umu11",
        ]
        && pid.to_str().is_some_and(|s| {
            !s.starts_with('0')
                && s.bytes().all(|b| b.is_ascii_digit())
                && s.parse::<i32>().is_ok_and(|n| n > 1)
        })
}

pub(super) fn namespace(cmdline: &str) -> bool {
    let unique = |key: &str, word: &str| {
        cmdline
            .split_ascii_whitespace()
            .filter(|s| s.split('=').next() == Some(key))
            .eq([word])
    };
    unique("g2.phase", "g2.phase=venus-icd")
        && unique(
            "g2.namespace",
            "g2.namespace=metal-vz-graphics-app-fte-ready-a1",
        )
}

pub(super) fn loopback_only(mut names: impl Iterator<Item = io::Result<OsString>>) -> bool {
    matches!(names.next(), Some(Ok(name)) if name == "lo") && names.next().is_none()
}

pub(super) fn offline() -> io::Result<()> {
    // Non-interactive bash would source this before the fixed primary script.
    if std::env::var_os("BASH_ENV").is_some() {
        return Err(invalid("unexpected shell startup file"));
    }
    if !cfg!(target_os = "linux")
        || !namespace(&fs::read_to_string("/proc/cmdline")?)
        || !loopback_only(fs::read_dir("/sys/class/net")?.map(|e| e.map(|d| d.file_name())))
    {
        return Err(invalid("expected the offline UMU guest with loopback only"));
    }
    Ok(())
}

// Wine's guest driver has a single SDR EDID. The Mac's drawable and display
// clock remain native; both Wayland peer roles must see this same mode.
pub(super) fn game_monitor(host: OutputConfig) -> OutputConfig {
    let monitor = OutputConfig {
        width: 1920,
        height: 1080,
        scale: 1,
        refresh_millihz: 74973,
    };
    if host != monitor {
        eprintln!("cocoa-way-bridge: using UMU virtual SDR output {monitor:?} (host {host:?})");
    }
    monitor
}
