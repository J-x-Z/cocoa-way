//! Static guest guidance only. A VM console is not a Waypipe connection, and
//! neither a window nor a package build establishes a Linux login session.
use serde_json::{Value, json};

pub(crate) const MODES: [&str; 4] = ["window", "session", "login", "preview"];
pub(crate) const LAYOUTS: [&str; 5] = ["auto", "phone", "landscape", "tablet", "desktop"];
pub(crate) const DESKTOPS: [(&str, &str, &str); 8] = [
    (
        "headless",
        "Headless",
        "No graphical session requested. Keep the existing Linux console or terminal.",
    ),
    (
        "seamless",
        "Cocoa-Way Seamless",
        "Forward individual native Wayland applications, not a desktop session.",
    ),
    (
        "plyra-mobile",
        "Plyra Mobile",
        "Handheld UI in a guest window. The handheld build cannot create a standalone seat.",
    ),
    (
        "plyra-desktop",
        "Plyra Desktop",
        "Desktop canvas from Plyra Mobile, not a separate distribution or an installed session.",
    ),
    (
        "kde",
        "KDE Plasma",
        "No managed Plasma launcher. Use the guest's session chooser if Plasma is already configured.",
    ),
    (
        "gnome",
        "GNOME",
        "No managed GNOME launcher. Use the guest's session chooser if GNOME is already configured.",
    ),
    (
        "niri",
        "Niri",
        "Nested compositor in a Cocoa-Way Desktop window, not a seat or display manager.",
    ),
    (
        "custom",
        "Custom",
        "No arbitrary commands. Review a trusted application profile separately in Cocoa-Way.",
    ),
];

fn plyra_source() -> Value {
    json!({
        "repository": "https://github.com/J-x-Z/plyra-mobile",
        "commit": "ee3f0793618bb48234b0610e864268a8759a1c8d",
        "target": "aarch64-unknown-linux-gnu",
        "entry": "tools/mobile/preview.py",
    })
}

fn capability(desktop: &str, mode: &str) -> &'static str {
    match (desktop, mode) {
        ("headless", _) => "not_applicable",
        ("seamless" | "niri", "window") => "waypipe_profile",
        ("plyra-mobile" | "plyra-desktop", "window" | "preview") => "guest_recipe",
        ("plyra-desktop", "session" | "login") => "upstream_only",
        _ => "not_implemented",
    }
}

pub(crate) fn catalog() -> Value {
    let desktops: Vec<_> = DESKTOPS
        .iter()
        .map(|&(id, name, note)| {
            let modes: Value = MODES
                .into_iter()
                .map(|mode| (mode, json!(capability(id, mode))))
                .collect();
            json!({"id": id, "name": name, "note": note, "modes": modes})
        })
        .collect();
    json!({
        "read_only": true,
        "desktops": desktops,
        "modes": MODES,
        "layouts": LAYOUTS,
        "plyra_source": plyra_source(),
        "scope": "Manual recipes and existing profile types only. No guest inspection, installation, execution or login changes.",
    })
}

pub(crate) fn plan(desktop: &str, mode: &str, layout: &str) -> Result<Value, String> {
    let Some(&(_, name, note)) = DESKTOPS.iter().find(|&&(id, _, _)| id == desktop) else {
        return Err("Unknown desktop. Use an id from the guest desktop catalog.".into());
    };
    if !MODES.contains(&mode) {
        return Err("mode must be window, session, login or preview".into());
    }
    if !LAYOUTS.contains(&layout) {
        return Err("layout must be auto, phone, landscape, tablet or desktop".into());
    }
    let status = capability(desktop, mode);
    let mut result = json!({
        "desktop": desktop, "name": name, "mode": mode, "layout": layout,
        "read_only": true, "status": status, "note": note,
        "preflight": {"checked": false, "requires": []},
        "display": null, "launch": null,
    });
    if matches!(desktop, "plyra-mobile" | "plyra-desktop") {
        result["source"] = plyra_source();
    }
    match status {
        "waypipe_profile" => {
            let nested = desktop == "niri";
            result["preflight"]["requires"] = json!([
                "An existing GUI-ready Linux profile with compatible Waypipe on Linux and macOS; a VM console alone is not connected.",
                if nested {
                    "Niri and a working nested renderer in the guest."
                } else {
                    "An installed native Wayland application using xdg-shell, not a nested compositor."
                },
            ]);
            result["launch"] = json!({
                "kind": "application_profile",
                "profile": if nested { "niri" } else { "single-app" },
                "presentation": if nested { "desktop" } else { "rootless" },
                "example_argv": if nested { ["niri"] } else { ["foot"] },
                "next_step": "Review the profile in Applications. Run Check before Launch. The application controls window size.",
            });
        }
        "guest_recipe" => {
            plyra_window(
                &mut result,
                desktop == "plyra-mobile",
                mode == "preview",
                layout,
            );
        }
        "upstream_only" => {
            result["preflight"]["requires"] = json!([
                "Full ARM64 GNU/Linux (glibc) with a display manager, a regular user on an active DRM/libinput seat and a working guest renderer.",
                "An already provisioned Plyra session, systemd/logind, Python 3, D-Bus, swaylock and swayidle.",
            ]);
            result["upstream_package"] = json!({
                "session_entry": "tools/mobile/desktop-session/plyra-mobile.desktop",
                "build_requires": [
                    "Python 3.11+", "Godot 4.8", "cc", "Make", "pkg-config", "wayland-scanner",
                    "Wayland protocols with FIFO v1", "wlroots 0.20", "Wayland server", "xkbcommon", "libinput", "json-c",
                ],
                "linux_apps_build_requires": ["Cargo", "Wayland", "Pixman", "xkbcommon"],
                "tray_requires": ["Python D-Bus", "PyGObject"],
            });
            result["note"] = json!(if mode == "session" {
                "Upstream --standalone builds a package, not a running session. Its compositor uses a real seat, not Niri or a Waypipe window. Use preview for a canvas in an existing session."
            } else {
                "Upstream supplies plyra-mobile.desktop for the guest display manager. Only select it if already provisioned; Cocoa-Way does not register the entry or change login defaults."
            });
        }
        _ => {}
    }
    Ok(result)
}

fn plyra_window(result: &mut Value, mobile: bool, preview: bool, layout: &str) {
    let preset = match layout {
        "auto" if mobile => "phone",
        "auto" => "desktop",
        other => other,
    };
    // Geometry is independent of the UI profile. preview.py does not accept
    // Godot's window arguments; only the generated launcher forwards them.
    let (width, height, dpi) = match preset {
        "phone" => (432, 900, 320),
        "landscape" => (900, 432, 320),
        "tablet" => (1024, 768, 160),
        "desktop" => (1280, 720, 96),
        _ => unreachable!("validated layout"),
    };
    result["display"] = json!({
        "preset": preset, "width": width, "height": height, "dpi": dpi,
        "size": if preview { "advisory" } else { "window_request" },
        "dpi_advisory": true,
    });
    result["preflight"]["requires"] = json!([
        "A trusted local checkout at the listed commit, in an ARM64 GNU/Linux guest with glibc (not Android/Bionic).",
        "Regular user with an existing Wayland session, XDG_RUNTIME_DIR and a reachable WAYLAND_DISPLAY.",
        "Verify Wayland and Vulkan support in the guest; host Metal does not provide guest Vulkan.",
        "Writable temporary and Godot user data directories. This UI-only recipe omits the terminal, native app bridge and optional extensions.",
    ]);
    result["preflight"]["tools"] = json!({
        "python3": "3.11+",
        "godot": "ARM64 4.8.x via PATH or an absolute GODOT path",
    });
    let (profile, out, launcher) = if mobile {
        ("--handheld", "build/cocoa-way-mobile", "start-mobile")
    } else {
        ("--desktop", "build/cocoa-way-desktop", "start-desktop")
    };
    let mut build = vec![
        "python3",
        "tools/mobile/preview.py",
        profile,
        "--no-terminal",
    ];
    result["launch"] = if preview {
        json!({
            "kind": "temporary_preview", "cwd": "guest_checkout_root", "argv": build,
            "next_step": "Run in the guest desktop. The temporary preview uses its own initial size and may save user preferences.",
        })
    } else {
        result["preflight"]["new_build_directory"] = json!(out);
        build.extend(["--output", out]);
        json!({
            "kind": "saved_preview", "cwd": "guest_checkout_root", "build_argv": build,
            "argv": [format!("./{out}/{launcher}"), "--display-driver", "wayland", "--windowed",
                "--resolution", format!("{width}x{height}")],
            "next_step": "Build once into a new output directory. Only run the launcher after a successful build; keep Godot available.",
        })
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_matches_plans_and_never_offers_a_login_or_seat_command() {
        let catalog = catalog();
        let rows = catalog["desktops"].as_array().unwrap();
        assert_eq!(rows.len(), 8);
        for row in rows {
            let id = row["id"].as_str().unwrap();
            for mode in MODES {
                for layout in LAYOUTS {
                    let p = plan(id, mode, layout).unwrap();
                    assert_eq!(p["status"], row["modes"][mode]);
                    assert_eq!(p["read_only"], true);
                    assert_eq!(p["preflight"]["checked"], false);
                    let has_recipe = matches!(
                        (id, mode),
                        ("seamless" | "niri", "window")
                            | ("plyra-mobile" | "plyra-desktop", "preview" | "window")
                    );
                    assert_eq!(p["launch"].is_object(), has_recipe);
                    if has_recipe {
                        assert!(!p["preflight"]["requires"].as_array().unwrap().is_empty());
                    }
                    assert!(p.to_string().len() < 4096);
                }
            }
        }
        assert_eq!(
            plan("plyra-desktop", "session", "auto").unwrap()["status"],
            "upstream_only"
        );
        assert_eq!(
            plan("plyra-mobile", "session", "auto").unwrap()["status"],
            "not_implemented"
        );
        let login = plan("plyra-desktop", "login", "auto").unwrap();
        assert_eq!(login["status"], "upstream_only");
        assert_eq!(
            login["upstream_package"]["session_entry"],
            "tools/mobile/desktop-session/plyra-mobile.desktop"
        );
    }

    #[test]
    fn profiles_keep_compositors_out_of_rootless_windows() {
        for (id, presentation, app) in [
            ("seamless", "rootless", "foot"),
            ("niri", "desktop", "niri"),
        ] {
            let p = plan(id, "window", "auto").unwrap();
            assert_eq!(p["launch"]["presentation"], presentation);
            assert_eq!(p["launch"]["example_argv"], json!([app]));
        }
    }

    #[test]
    fn only_saved_launchers_receive_window_arguments() {
        for (id, flag, out, exe, size) in [
            (
                "plyra-mobile",
                "--handheld",
                "build/cocoa-way-mobile",
                "start-mobile",
                "432x900",
            ),
            (
                "plyra-desktop",
                "--desktop",
                "build/cocoa-way-desktop",
                "start-desktop",
                "1280x720",
            ),
        ] {
            let preview = plan(id, "preview", "tablet").unwrap();
            assert_eq!(preview["display"]["size"], "advisory");
            assert_eq!(
                preview["launch"]["argv"],
                json!(["python3", "tools/mobile/preview.py", flag, "--no-terminal"])
            );
            let window = plan(id, "window", "auto").unwrap();
            assert_eq!(window["preflight"]["new_build_directory"], out);
            assert_eq!(
                window["launch"]["build_argv"],
                json!([
                    "python3",
                    "tools/mobile/preview.py",
                    flag,
                    "--no-terminal",
                    "--output",
                    out
                ])
            );
            assert_eq!(
                window["launch"]["argv"],
                json!([
                    format!("./{out}/{exe}"),
                    "--display-driver",
                    "wayland",
                    "--windowed",
                    "--resolution",
                    size
                ])
            );
            assert_eq!(window["source"], catalog()["plyra_source"]);
        }
        let landscape = plan("plyra-mobile", "window", "landscape").unwrap();
        assert_eq!(landscape["launch"]["argv"][5], "900x432");
        assert_eq!(landscape["display"]["dpi"], 320);
    }

    #[test]
    fn unknown_inputs_are_rejected_without_reflection() {
        for bad in [
            "",
            "Niri",
            "custom;id",
            "login\n",
            "phone\0",
            "$(id)",
            "../x",
            &"x".repeat(8192),
        ] {
            for result in [
                plan(bad, "window", "auto"),
                plan("custom", bad, "phone"),
                plan("plyra-mobile", "preview", bad),
            ] {
                let error = result.unwrap_err();
                assert!(error.len() < 128);
                assert!(bad.is_empty() || !error.contains(bad));
            }
        }
    }
}
