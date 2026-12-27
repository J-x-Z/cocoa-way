use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var_os("CARGO_FEATURE_PANEL_KEYMAP").is_none()
        || env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux")
    {
        return;
    }

    // Only the opt-in kit needs xkbcli on the build host. Do not inherit
    // per-user XKB search paths or a personal layout into the guest binary.
    let output = Command::new("xkbcli")
        .args(["compile-keymap", "--layout", "us"])
        .env_clear()
        .env("LC_ALL", "C")
        .env("PATH", env::var_os("PATH").unwrap_or_default())
        .output()
        .expect("install xkbcli and xkeyboard-config to build the panel bridge");
    let mut bytes = output.stdout;
    assert!(
        output.status.success()
            && bytes.starts_with(b"xkb_keymap {")
            && bytes.len() < 1 << 20
            && !bytes.contains(&0),
        "could not compile the panel US keymap: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    bytes.push(0);
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("panel-us.xkb"), bytes).unwrap();
}
