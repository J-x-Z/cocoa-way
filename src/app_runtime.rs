//! Bounded local file inspection. This module is linked only into cocoa-wayctl.

use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde_json::{Value, json};

#[cfg(test)]
#[path = "app_runtime/tests.rs"]
mod tests;

#[cfg(test)]
use crate::runtime_guide::{ARCHES, FORMATS, catalog};
use crate::runtime_guide::{HEADER_LIMIT, plan};

const INVALID_FILE: &str = "Expected a readable regular file without symbolic links.";

pub(crate) fn regular_file(path: &Path) -> Result<File, &'static str> {
    let raw = path.as_os_str().as_encoded_bytes();
    if raw.is_empty() || raw.len() > 4096 || raw.starts_with(b"//") {
        return Err(INVALID_FILE);
    }
    // Check parents first: lstat on the final component alone follows parent
    // links. Reject non-regular files before opening (in particular FIFOs).
    let mut prefix = PathBuf::new();
    let mut parts = path.components().peekable();
    while let Some(part) = parts.next() {
        if matches!(part, Component::ParentDir) {
            return Err(INVALID_FILE);
        }
        #[cfg(windows)]
        if let Component::Prefix(p) = part {
            if !matches!(p.kind(), std::path::Prefix::Disk(_)) {
                return Err(INVALID_FILE);
            }
        }
        prefix.push(part);
        if !matches!(part, Component::Normal(_)) {
            continue;
        }
        let before = fs::symlink_metadata(&prefix).map_err(|_| INVALID_FILE)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if before.file_attributes() & 0x400 != 0 {
                return Err(INVALID_FILE); // FILE_ATTRIBUTE_REPARSE_POINT
            }
        }
        if parts.peek().is_some() {
            if !before.is_dir() {
                return Err(INVALID_FILE);
            }
            continue;
        }
        if !before.is_file() {
            return Err(INVALID_FILE);
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            // Darwin O_NOFOLLOW_ANY | O_NOCTTY | O_NONBLOCK.
            options.custom_flags(0x2000_0000 | 0x2_0000 | 4);
        }
        #[cfg(all(
            target_os = "linux",
            any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64")
        ))]
        {
            use std::os::unix::fs::OpenOptionsExt;
            // Linux O_NOFOLLOW | O_NOCTTY | O_NONBLOCK.
            let nofollow = if cfg!(target_arch = "aarch64") {
                1 << 15
            } else {
                1 << 17
            };
            options.custom_flags(nofollow | 0o400 | 0o4000);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
        }
        let file = options.open(path).map_err(|_| INVALID_FILE)?;
        let after = file.metadata().map_err(|_| INVALID_FILE)?;
        if !after.is_file() {
            return Err(INVALID_FILE);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if (before.dev(), before.ino()) != (after.dev(), after.ino()) {
                return Err(INVALID_FILE);
            }
        }
        return Ok(file);
    }
    Err(INVALID_FILE)
}

/// Local CLI only. Even failures deliberately omit filenames, OS error text,
/// file contents, user-supplied identifiers and launch strings.
pub fn directx(path: &Path) -> Result<Value, String> {
    let file = regular_file(path)?;
    let imports = crate::game_session::windows_payload::inspect_imports(&file)
        .map_err(|_| "Expected a readable standalone Windows x64 or x86 executable.")?;
    Ok(json!({
        "format":"pe", "arch":if imports.x86 { "x86" } else { "x86_64" }, "directx_imports":imports.graphics,
        "import_hints":{"dcomp":imports.dcomp, "sdl2":imports.sdl2, "sdl3":imports.sdl3},
        "scope":"direct_and_delay_imports", "compatibility_verified":false,
        "executed":false
    }))
}

pub fn inspect(path: &Path) -> Result<Value, String> {
    let file = regular_file(path)?;
    let mut header = Vec::new();
    file.take(HEADER_LIMIT as u64)
        .read_to_end(&mut header)
        .map_err(|_| "Cannot read application header.")?;
    let (format, arch, evidence) = detect(&header).unwrap_or(("unknown", "unknown", "none"));
    let mut result = plan(format, arch)?;
    result["evidence"] = json!(evidence);
    Ok(result)
}

type Detection = (&'static str, &'static str, &'static str);

fn detect(bytes: &[u8]) -> Option<Detection> {
    if bytes.starts_with(b"MZ") {
        pe(bytes)
    } else if bytes.starts_with(b"\x7fELF") {
        elf(bytes)
    } else if bytes.starts_with(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1") {
        msi(bytes)
    } else if bytes.len() < HEADER_LIMIT && !bytes.contains(&0) {
        // Never classify an incomplete key file by a potentially cut-off value.
        key_file(std::str::from_utf8(bytes).ok()?)
    } else {
        None
    }
}

fn word(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn dword(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn pe(bytes: &[u8]) -> Option<Detection> {
    let offset = dword(bytes, 0x3c)? as usize;
    let image = bytes.get(offset..)?;
    let sections = usize::from(word(image, 6)?);
    if offset < 64 || !image.starts_with(b"PE\0\0") || !(1..=96).contains(&sections) {
        return None;
    }
    // IMAGE_FILE_EXECUTABLE_IMAGE, excluding DLLs and system images.
    if word(image, 22)? & 0x3002 != 0x0002 {
        return None;
    }
    let table = 24 + usize::from(word(image, 20)?);
    if table + sections * 40 > image.len() {
        return None;
    }
    let optional = image.get(24..table)?;
    let magic = word(optional, 0)?;
    if !matches!((magic, optional.len()), (0x10b, 96..) | (0x20b, 112..))
        || !matches!(word(optional, 68)?, 2 | 3)
    {
        return None;
    }
    let arch = match (word(image, 4)?, magic) {
        (0xaa64, 0x20b) => "arm64",
        (0x8664, 0x20b) => "x86_64",
        (0x014c, 0x10b) => "x86",
        (0xaa64 | 0x8664 | 0x014c, _) => return None,
        _ => "unknown",
    };
    Some(("pe", arch, "pe_executable"))
}

fn elf(bytes: &[u8]) -> Option<Detection> {
    // Little-endian ELF, System V or Linux ABI. ET_DYN includes shared
    // libraries; require an entry point before treating it as a PIE candidate.
    let class = *bytes.get(4)?;
    let size = match class {
        1 => 52,
        2 => 64,
        _ => return None,
    };
    if bytes.len() < size
        || bytes[5..7] != [1, 1]
        || !matches!(bytes[7], 0 | 3)
        || dword(bytes, 20)? != 1
        || usize::from(word(bytes, size - 12)?) != size
    {
        return None;
    }
    match word(bytes, 16)? {
        2 => {}
        3 if bytes[24..if class == 1 { 28 } else { 32 }]
            .iter()
            .any(|&b| b != 0) => {}
        _ => return None,
    }
    let arch = match (word(bytes, 18)?, class) {
        (183, 2) => "arm64",
        (62, 2) => "x86_64",
        (3, 1) => "x86",
        (183 | 62 | 3, _) => return None,
        _ => "unknown",
    };
    Some(match &bytes[8..11] {
        b"AI\x01" => ("appimage", arch, "appimage_type_1"),
        b"AI\x02" => ("appimage", arch, "appimage_type_2"),
        _ => ("elf", arch, "elf_executable"),
    })
}

fn msi(bytes: &[u8]) -> Option<Detection> {
    // Many unrelated files use Compound File Binary. Only accept the MSI
    // database CLSID on the root storage, never a signature found by scanning.
    const DATABASE: &[u8] = b"\x84\x10\x0c\x00\x00\x00\x00\x00\xc0\x00\x00\x00\x00\x00\x00\x46";
    let sector_size: usize = match (word(bytes, 26)?, word(bytes, 30)?) {
        (3, 9) => 512,
        (4, 12) => 4096,
        _ => return None,
    };
    if word(bytes, 28)? != 0xfffe || word(bytes, 32)? != 6 || dword(bytes, 44)? == 0 {
        return None;
    }
    let sector = usize::try_from(dword(bytes, 48)?).ok()?;
    let start = sector.checked_add(1)?.checked_mul(sector_size)?;
    let root = bytes.get(start..)?.get(..sector_size)?;
    if root[66] != 5
        || word(root, 64)? != 22
        || !root.starts_with(b"R\0o\0o\0t\0 \0E\0n\0t\0r\0y\0\0\0")
        || &root[80..96] != DATABASE
    {
        return None;
    }
    Some(("msi", "unknown", "msi_database_clsid"))
}

fn flatpak_id(name: &str) -> bool {
    if name.len() > 255 || name.matches('.').count() < 2 {
        return false;
    }
    name.rsplit('.').enumerate().all(|(i, part)| {
        !part.is_empty()
            && !part.as_bytes()[0].is_ascii_digit()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || (i == 0 && b == b'-'))
    })
}

// Recognize a conservative subset of repository locations, never resolve them.
fn repository_marker(value: &str) -> bool {
    if value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    match value.split_once("://") {
        Some(("https" | "http", rest)) => !rest.is_empty() && !rest.starts_with(['/', '?', '#']),
        Some(("file", rest)) => rest.starts_with('/') && rest.len() > 1,
        _ => false,
    }
}

fn key_file(text: &str) -> Option<Detection> {
    let mut lines = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'));
    let group = lines.next()?;
    if !matches!(group, "[Desktop Entry]" | "[Flatpak Ref]") {
        return None;
    }
    let mut keys = std::collections::BTreeMap::new();
    for line in lines {
        if line.starts_with('[') {
            break;
        }
        let (key, value) = line.split_once('=')?;
        let key = key.trim();
        if matches!(
            key,
            "Type" | "Name" | "Exec" | "DBusActivatable" | "X-Flatpak" | "Url" | "IsRuntime"
        ) && keys.insert(key, value.trim()).is_some()
        {
            return None;
        }
    }
    let name = *keys.get("Name")?;
    if group == "[Flatpak Ref]" {
        if !flatpak_id(name)
            || !repository_marker(keys.get("Url")?)
            || !matches!(keys.get("IsRuntime").copied(), None | Some("false"))
        {
            return None;
        }
        return Some(("flatpak", "unknown", "flatpak_ref"));
    }
    if name.is_empty()
        || *keys.get("Type")? != "Application"
        || (keys.get("Exec").is_none_or(|s| s.is_empty())
            && keys.get("DBusActivatable").copied() != Some("true"))
    {
        return None;
    }
    if keys.get("X-Flatpak").is_some_and(|id| flatpak_id(id)) {
        Some(("flatpak", "unknown", "flatpak_desktop"))
    } else {
        Some(("desktop", "unknown", "desktop_application"))
    }
}
