use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

// Run 303 verifies the original src/ files at their original paths. Project the
// library into Cargo's private output, never edit those inputs or the binary.
// Once that pin is retired, move current/pointers.rs back into seat/relative.rs.
fn library(src: &Path, out: &Path) -> std::io::Result<()> {
    fs::create_dir_all(out)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let dest = out.join(entry.file_name());
        if path == Path::new("src/bin") {
            continue;
        }
        if entry.file_type()?.is_dir() {
            library(&path, &dest)?;
        } else if path == Path::new("src/lib.rs") {
            let source = fs::read_to_string(path)?;
            let (docs, body) = source
                .split_once("#![forbid(unsafe_code)]")
                .expect("library header");
            let docs = docs
                .lines()
                .map(|line| line.strip_prefix("//!").expect("crate docs"))
                .collect::<Vec<_>>()
                .join("\n");
            fs::write(out.join("crate.md"), docs)?;
            fs::write(dest, body)?;
        } else if path == Path::new("src/seat/relative.rs") {
            let source = fs::read_to_string(path)?;
            let (before, rest) = source
                .split_once("\nimpl Pointers {\n")
                .expect("pointer impl");
            let (old, after) = rest.split_once("\n}\n").expect("end of pointer impl");
            assert!(old.contains("fn motion(") && !after.contains("impl Pointers {"));
            let pointers = include_str!("current/pointers.rs").trim_end();
            fs::write(dest, format!("{before}\n{pointers}\n{after}"))?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            fs::copy(path, dest)?;
        }
    }
    Ok(())
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=current/pointers.rs");
    println!("cargo:rerun-if-changed=current/panel-us.xkb");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let provider = out.join("provider");
    if provider.exists() {
        // A removed module must not survive in an incremental build.
        fs::remove_dir_all(&provider).expect("clear generated provider sources");
    }
    library(Path::new("src"), &provider).expect("assemble Wayland provider");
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
