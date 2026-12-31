//! Optional, build-time-only pins for independently built app runtimes.
use std::env;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

fn hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn size(s: &str, max: u64) -> Option<u64> {
    if s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|n| (1..=max).contains(n))
}

// Only validated hex strings and parsed integers reach the generated module.
fn parse(text: &str, family: &str, apis: &[&str]) -> Option<String> {
    let mut lines = text.strip_suffix('\n')?.split('\n');
    let folder = lines.next()?.strip_prefix("CWAPP1 ")?;
    if !hex(folder.strip_prefix(family)?.strip_prefix('-')?, 16) {
        return None;
    }
    let mut pins = String::new();
    for &api in apis {
        let mut fields = lines.next()?.split(' ');
        if fields.next()? != api {
            return None;
        }
        let exe = size(fields.next()?, 512 << 10)?;
        let exe_hash = fields.next()?;
        let manifest = size(fields.next()?, 64 << 10)?;
        let manifest_hash = fields.next()?;
        if !hex(exe_hash, 64) || !hex(manifest_hash, 64) || fields.next().is_some() {
            return None;
        }
        pins.push_str(&format!(
            "FtePin {{ executable: ({exe}, {exe_hash:?}), manifest: ({manifest}, {manifest_hash:?}) }},"
        ));
    }
    lines
        .next()
        .is_none()
        .then(|| format!("Some(({folder:?}, [{pins}]))"))
}

fn binding(key: &str, family: &str, apis: &[&str]) -> String {
    println!("cargo:rerun-if-env-changed={key}");
    let path = match env::var(key) {
        Ok(path) => path,
        Err(env::VarError::NotPresent) => return "None".to_owned(),
        Err(_) => panic!("{key}: expected a UTF-8 path"),
    };
    assert!(
        Path::new(&path).is_absolute()
            && !path.chars().any(char::is_control)
            && path.trim_end() == path,
        "{key}: expected an absolute pinfile path"
    );
    println!("cargo:rerun-if-changed={path}");
    const LIMIT: u64 = 384; // Even two maximal CWAPP1 rows fit.
    let meta = fs::symlink_metadata(&path).unwrap_or_else(|e| panic!("{key}: {e}"));
    assert!(
        meta.is_file() && meta.len() <= LIMIT,
        "{key}: expected a small regular file"
    );
    let mut text = String::new();
    File::open(&path)
        .and_then(|f| f.take(LIMIT + 1).read_to_string(&mut text))
        .unwrap_or_else(|e| panic!("{key}: {e}"));
    assert_eq!(text.len() as u64, meta.len(), "{key}: size changed");
    parse(&text, family, apis).unwrap_or_else(|| panic!("{key}: invalid CWAPP1 {family} pins"))
}

pub fn generate() {
    let session = binding(
        "COCOA_WAY_SESSION_PINFILE",
        "LocalSession",
        &["dx11", "dx12"],
    );
    let wow64 = binding("COCOA_WAY_WOW64_PINFILE", "LocalWow64", &["dx11"]);
    let x86 = binding("COCOA_WAY_X86_PINFILE", "LocalX86", &["dx11"]);
    const CD: &str = "COCOA_WAY_WINDOWS_TOOLS_SHA256";
    println!("cargo:rerun-if-env-changed={CD}");
    let tools = match env::var(CD) {
        Ok(pin) if hex(&pin, 64) => format!("Some({pin:?})"),
        Err(env::VarError::NotPresent) => "None".to_owned(),
        _ => panic!("{CD}: expected a lowercase SHA-256 digest"),
    };
    let out = env::var_os("OUT_DIR").expect("Cargo OUT_DIR");
    fs::write(
        Path::new(&out).join("app_pins.rs"),
        format!(
            "const BUILT_SESSION: Option<(&str, [FtePin; 2])> = {session};\n\
             const BUILT_WOW64: Option<(&str, [FtePin; 1])> = {wow64};\n\
             const BUILT_X86: Option<(&str, [FtePin; 1])> = {x86};\n\
             const WINDOWS_TOOLS: Option<&str> = {tools};\n"
        ),
    )
    .expect("write app runtime bindings");
}
