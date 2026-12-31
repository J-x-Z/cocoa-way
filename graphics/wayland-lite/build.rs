use std::{env, fs, path::PathBuf, process::Command};

fn build_coverage(out: &std::path::Path) {
    println!("cargo:rustc-check-cfg=cfg(cw_layer_aether)");
    println!("cargo:rerun-if-env-changed=COCOA_WAY_AETHC_CORE");
    let Some(cc) = env::var_os("COCOA_WAY_AETHC_CORE").map(PathBuf::from) else {
        return;
    };
    if env::var_os("CARGO_FEATURE_LAYER_LEASE").is_none()
        || env::var("TARGET").as_deref() != Ok("aarch64-unknown-linux-musl")
    {
        return;
    }
    // A pure integer guest object. Never link the host SDK into the Linux bridge.
    let src = "../../native/graphics/core/opaque.aeth";
    let llvm = cc
        .parent()
        .expect("absolute Aether compiler")
        .join("llvm/bin");
    let ar = llvm.join("llvm-ar");
    for p in [cc.as_path(), ar.as_path(), std::path::Path::new(src)] {
        println!("cargo:rerun-if-changed={}", p.display());
    }
    let obj = out.join("coverage.o");
    assert!(
        Command::new(&cc)
            .args([
                "--target",
                "aarch64-unknown-linux-gnu",
                "--backend",
                "llvm",
                "--emit-obj",
                "-O3",
                src,
                "-o"
            ])
            .arg(&obj)
            .env(
                "PATH",
                env::join_paths([
                    llvm.as_path(),
                    std::path::Path::new("/usr/bin"),
                    std::path::Path::new("/bin")
                ])
                .unwrap()
            )
            .status()
            .unwrap()
            .success(),
        "failed to compile the guest coverage reduction"
    );
    assert!(
        Command::new(ar)
            .arg("rcs")
            .arg(out.join("libcoverage.a"))
            .arg(obj)
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=coverage");
    println!("cargo:rustc-cfg=cw_layer_aether");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=current/panel-us.xkb");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    build_coverage(&out);
    if env::var_os("CARGO_FEATURE_PANEL_KEYMAP").is_none()
        || env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux")
    {
        return;
    }

    println!("cargo:rerun-if-env-changed=PATH");
    for layout in ["us", "gb", "de", "fr"] {
        let mut bytes = match compile_keymap(layout) {
            Some(bytes) => bytes,
            // Snapshot of the same isolated xkbcli compile-keymap --layout us.
            None if layout == "us" => fs::read("current/panel-us.xkb").expect("bundled US map"),
            None => {
                println!("cargo:warning=panel keyboard layout {layout} unavailable");
                Vec::new()
            }
        };
        if !bytes.is_empty() {
            bytes.push(0);
        }
        // Replace stale optional maps even if xkbcli or its data disappeared.
        fs::write(out.join(format!("panel-{layout}.xkb")), bytes).unwrap();
    }
}

fn compile_keymap(layout: &str) -> Option<Vec<u8>> {
    // Do not inherit per-user XKB search paths or a personal layout.
    let output = Command::new("xkbcli")
        .args(["compile-keymap", "--layout", layout])
        .env_clear()
        .env("LC_ALL", "C")
        .env("PATH", env::var_os("PATH").unwrap_or_default())
        .output()
        .ok()?;
    let bytes = output.stdout;
    let text = std::str::from_utf8(&bytes).ok()?;
    if !output.status.success()
        || !text.starts_with("xkb_keymap {")
        || !text.trim_end().ends_with("};")
        || bytes.len() >= 1 << 20
        || bytes.contains(&0)
    {
        return None;
    }
    // The panel viewer reports both Alt keys as Mod1. Only offer profiles
    // matching the bridge's fixed LevelThree -> Mod5 translation.
    if layout != "us" {
        let right = text.split_once("key <RALT>")?.1.split_once("};")?.0;
        let mod5 = text.split_once("modifier_map Mod5")?.1.split_once("};")?.0;
        if !text.contains(&format!("xkb_symbols \"pc_{layout}"))
            || !right.contains("ISO_Level3_Shift")
            || !(mod5.contains("<LVL3>") || mod5.contains("<RALT>"))
        {
            return None;
        }
    }
    Some(bytes)
}
