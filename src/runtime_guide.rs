//! Offline runtime candidates shared by the CLI and MCP. No access to host files.
use serde_json::{Value, json};

pub(crate) const HEADER_LIMIT: usize = 64 * 1024;
pub(crate) const FORMATS: &[&str] = &[
    "pe", "msi", "elf", "appimage", "desktop", "flatpak", "unknown",
];
pub(crate) const ARCHES: &[&str] = &["arm64", "x86_64", "x86", "unknown"];
pub const MACHINES: &[&str] = &[
    "linux",
    "linux-rosetta",
    "macos",
    "windows-hvf",
    "windows-tcg",
];

pub fn machine(name: Option<&str>) -> Result<Value, String> {
    let mut items = Vec::new();
    for &profile in MACHINES {
        if name.is_some_and(|n| n != profile) {
            continue;
        }
        let mut item = match profile {
            "linux" | "linux-rosetta" => json!({
                "provider":"linux","arch":if profile=="linux" { "host-native" } else { "arm64" },
                "backend":"Virtualization.framework", "media":"EFI Linux ISO",
                "translation":if profile=="linux" { "native" } else { "rosetta" },
                "viewer":{
                    "default":false, "source_only":true, "with_catalog":false,
                    "panel":"Build the source kit with --panel. In its Virtual Machines page choose Start + App Windows on an installed ARM64 Linux VM.",
                    "panel_guest":"./cocoa-way-bridge app /absolute/program",
                    "panel_animation":"Optional in Linux: ./cocoa-way-bridge app --paced /absolute/program for continuous animation. Omit --paced for typing and browsing.",
                    "panel_motion":"Optional: ./cocoa-way-bridge app --paired-motion /absolute/program on a matching kit. If the focused app asks for lock, F8 captures and Esc releases. Unmatched events use regular motion.",
                    "panel_window":"Optional: ./cocoa-way-bridge app --window-state /absolute/program on a matching kit. Use the Mac window controls to zoom, enter fullscreen or restore. This does not let Linux change Spaces.",
                    "panel_check":"./cocoa-way-bridge check /absolute/program",
                    "panel_media":"Copy cocoa-way-bridge from the read-only COCOA_WAY disk if available. No host folders are shared.",
                    "panel_keyboard":"Embedded US layout. Use run-virtio with --keymap for other layouts.",
                    "panel_scaling":"The paired app preset supports wp_viewporter and fractional scale v1. It advertises the main display's integer backing scale at connection time, not per-monitor updates.",
                    "requires_local_confirmation":true, "mcp_can_approve":false,
                    "guide":"cocoa-wayctl transport-plan vm rootless native",
                    "scope":"One guest-selected app at a time. Use Receive Next App in the kit panel or viewer-rearm on the worker pipe after disconnect. Installed VM defaults are unchanged."
                },
                "guest_catalog":{
                    "default":false, "read_only":true, "once_per_boot":true,
                    "host":"On an installed, stopped VM choose Start + Guest Tools. Normal starts and installers do not expose this port.",
                    "requires":"The Linux guest binary and access to the org.cocoaway.guest.v1 VirtIO port for the chosen non-root user. Not installed automatically.",
                    "guest_command":"cocoa-way-guest --publish-apps",
                    "visibility":"Names stay in the local panel. The inventory reports phase, count and truncation, not names or commands."
                },
                "notes":if profile=="linux" {
                    "Install, shut down, then start from disk. Closing the console does not power off Linux."
                } else {
                    "Apple silicon only. Select an ARM64 Linux installer. The rosetta VirtIO FS share needs guest setup. Check the x86_64 loader and libraries separately; this does not enable 32-bit binaries."
                }
            }),
            "macos" => json!({
                "provider":"macos","arch":"arm64","backend":"Virtualization.framework",
                "media":"Compatible macOS restore IPSW", "translation":"native",
                "notes":"Apple silicon only. Keep the same machine identity and auxiliary storage. Wait for installation to finish before starting from disk."
            }),
            "windows-hvf" | "windows-tcg" => json!({
                "provider":profile, "arch":if profile=="windows-hvf" { "arm64" } else { "x86_64" },
                "backend":if profile=="windows-hvf" { "QEMU + Hypervisor.framework" } else { "QEMU TCG" },
                "media":"Matching Windows EFI ISO or a read-only FAT32 setup disk (.raw, one bootable MBR partition at LBA 2048). Not an installed system disk.",
                "translation":"native", "experimental":true,
                "tpm":false,"secure_boot":false,"network":false,"hardware_3d_verified":false,
                "notes":"Requires local Homebrew QEMU with EDK2. Offline, separate QEMU window. Closing it may stop the guest. Does not satisfy Windows 11 installation requirements."
            }),
            _ => unreachable!(),
        };
        item["profile"] = json!(profile);
        items.push(item);
    }
    if items.is_empty() {
        return Err("Unknown VM profile. Use machine-plan for accepted names.".into());
    }
    Ok(json!({
        "profiles":items, "read_only":true, "host_probed":false, "execution":"none",
        "preflight":"Use machines for cached host availability. Reload Virtual Machines for the latest results. Availability does not verify media, OS boot or graphics acceleration."
    }))
}

fn policy() -> Value {
    json!({
        "selection": "manual",
        "ranked": false,
        "compatibility": "unverified",
        "performance": "unmeasured",
        "auto_install": false,
        "auto_run": false,
        "changes_default": false
    })
}

pub fn catalog() -> Value {
    json!({
        "formats": FORMATS,
        "architectures": ARCHES,
        "providers": {
            "linux": "Linux environment matching the application and its userspace",
            "linux-arm64": "ARM64 Linux environment with compatible userspace",
            "linux-x86-translation": "Linux with a translator and libraries for this x86 ABI",
            "windows-arm": "Windows on ARM with compatible native or guest translation support",
            "windows-x86-emulation": "Emulated x64 Windows with the required application ABI",
            "wine": "Compatible Wine build, CPU environment and prefix",
            "proton": "Compatible Windows game and Linux Steam environment",
            "remote-machine": "Separately configured matching remote environment"
        },
        "inspection": {"local_only": true, "max_header_bytes": HEADER_LIMIT},
        "policy": policy()
    })
}

fn canonical(input: &str, names: &'static [&str]) -> Option<&'static str> {
    names
        .iter()
        .copied()
        .find(|name| name.eq_ignore_ascii_case(input))
}

/// Candidates are conditional, not a fallback order. No path or host state is
/// consulted, including for a format/architecture supplied directly by a caller.
pub fn plan(format: &str, arch: &str) -> Result<Value, String> {
    let format = match format {
        s if s.eq_ignore_ascii_case("exe") => "pe",
        s => canonical(s, FORMATS).ok_or("Invalid application format.")?,
    };
    let arch = match arch {
        s if s.eq_ignore_ascii_case("aarch64") => "arm64",
        s if s.eq_ignore_ascii_case("amd64") => "x86_64",
        s if s.eq_ignore_ascii_case("i386") => "x86",
        s => canonical(s, ARCHES).ok_or("Invalid application architecture.")?,
    };
    let mut candidates = Vec::new();
    match (format, arch) {
        ("unknown", "unknown") | ("pe" | "elf" | "appimage", "unknown") => {}
        ("unknown", _) => return Err("Unknown format requires unknown architecture.".into()),
        ("pe" | "msi", _) => {
            candidates.push("windows-arm");
            if arch != "arm64" {
                candidates.push("windows-x86-emulation");
            }
            if matches!(arch, "x86" | "x86_64") {
                candidates.push("wine");
                if format == "pe" {
                    candidates.push("proton");
                }
            }
        }
        _ => {
            candidates.push(match arch {
                "arm64" => "linux-arm64",
                "x86" | "x86_64" => "linux-x86-translation",
                _ => "linux",
            });
            if matches!(arch, "x86" | "x86_64") {
                candidates.push("linux");
            }
        }
    }
    if !candidates.is_empty() {
        candidates.push("remote-machine");
    }
    let prerequisite = match format {
        "msi" => "Verify installer architecture and Windows Installer compatibility.",
        "flatpak" => "Verify Flatpak application, architecture and runtime in the target.",
        "desktop" => "Verify the desktop entry target and dependencies in the target.",
        "appimage" => "Verify the payload ABI and AppImage mount or extraction requirements.",
        "elf" => "Verify Linux ABI, loader and libraries.",
        "pe" => "Verify Windows ABI, dependencies and application compatibility.",
        _ => "Identify the application before choosing a runtime.",
    };
    Ok(json!({
        "format": format, "arch": arch, "candidates": candidates,
        "prerequisite": prerequisite, "policy": policy()
    }))
}
