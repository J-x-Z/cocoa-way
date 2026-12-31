//! Optional renderer hint from the selected EXE, never a launch decision.
//! Inspect direct and delay-load imports, not strings in the executable or
//! other files beside it. Libraries selected at runtime need manual review.
use super::{PeHeader, check_pe};
use std::{fs::File, io, os::unix::fs::FileExt};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Graphics {
    Dx11,
    Dx12,
    Both,
    #[default]
    Unknown,
}

// Positive hints only. An unsupported import table yields no partial matches.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct ImportHints {
    pub graphics: Graphics,
    pub sdl2: bool,
    pub sdl3: bool,
    pub dcomp: bool,
}

pub(crate) fn inspect_imports(file: &File) -> io::Result<ImportHints> {
    let size = file.metadata()?.len();
    let header = check_pe(true, file, 0, size)?;
    // An unsupported directory layout should not exclude a valid application.
    Ok(imports(file, header, size).unwrap_or_default())
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

// Only fixed-size PE32+ entries. At most 96 sections and 128 descriptors
// per directory; count and raw offsets in the file never size allocations.
fn imports(file: &File, header: PeHeader, size: u64) -> Option<ImportHints> {
    let mut optional = [0u8; 224];
    let n = header.optional_bytes.min(optional.len() as u64) as usize;
    file.read_exact_at(&mut optional[..n], header.optional_offset)
        .ok()?;
    let directories = word(&optional, 108) as usize;
    if directories > (header.optional_bytes as usize - 112) / 8 {
        return None;
    }
    let mut table = [0u8; 40 * 96];
    let sections = &mut table[..40 * header.sections as usize];
    let start = header.optional_offset + header.optional_bytes;
    file.read_exact_at(sections, start).ok()?;

    // Map only file-backed bytes in exactly one section. No header RVAs,
    // overlapping mappings, virtual zero fill or reads across a raw boundary.
    let locate = |rva: u32, len: usize| {
        let mut found = None;
        for section in sections.chunks_exact(40) {
            let Some(delta) = rva.checked_sub(word(section, 12)) else {
                continue;
            };
            let stored = word(section, 16);
            let span = word(section, 8);
            if delta >= stored || (span != 0 && delta >= span) {
                continue;
            }
            let end = delta.checked_add(len as u32)?;
            let raw = u64::from(word(section, 20));
            if found.is_some()
                || end > stored
                || (span != 0 && end > span)
                || raw < start + sections.len() as u64
                || raw + u64::from(end) > size
            {
                return None;
            }
            found = Some(raw + u64::from(delta));
        }
        found
    };
    let (mut dx11, mut dx12) = (false, false);
    let mut hints = ImportHints::default();
    for (index, stride, name) in [(1, 20, 12), (13, 32, 4)] {
        if index >= directories {
            continue;
        }
        let rva = word(&optional, 112 + 8 * index);
        let bytes = word(&optional, 116 + 8 * index) as usize;
        if rva == 0 && bytes == 0 {
            continue;
        }
        // Size may include import strings and thunk data. Only the leading
        // descriptor list through its null terminator is interesting.
        let mut done = false;
        let mut item = [0u8; 32];
        for i in 0..(bytes / stride).min(128) {
            let row = &mut item[..stride];
            let address = rva.checked_add((i * stride) as u32)?;
            file.read_exact_at(row, locate(address, stride)?).ok()?;
            if row.iter().all(|&b| b == 0) {
                done = true;
                break;
            }
            if index == 13 && word(row, 0) != 1 {
                return None; // Only RVA-based delay imports.
            }
            let mut dll = [0; 10];
            let rva = word(row, name);
            if let Some(offset) = locate(rva, dll.len()) {
                file.read_exact_at(&mut dll, offset).ok()?;
            } else {
                // A complete SDL name can end exactly at the section boundary.
                file.read_exact_at(&mut dll[..9], locate(rva, 9)?).ok()?;
                if dll[8] != 0 {
                    return None;
                }
            }
            dx11 |= dll.eq_ignore_ascii_case(b"d3d11.dll\0");
            dx12 |= dll.eq_ignore_ascii_case(b"d3d12.dll\0");
            hints.dcomp |= dll.eq_ignore_ascii_case(b"dcomp.dll\0");
            hints.sdl2 |= dll[..9].eq_ignore_ascii_case(b"sdl2.dll\0");
            hints.sdl3 |= dll[..9].eq_ignore_ascii_case(b"sdl3.dll\0");
        }
        if !done {
            return None;
        }
    }
    hints.graphics = match (dx11, dx12) {
        (true, false) => Graphics::Dx11,
        (false, true) => Graphics::Dx12,
        (true, true) => Graphics::Both,
        (false, false) => Graphics::Unknown,
    };
    Some(hints)
}

#[cfg(test)]
#[test]
fn import_hints_require_exact_names_and_complete_direct_and_delay_tables() {
    let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
    std::fs::create_dir_all(&scratch).unwrap();
    let file = tempfile::tempfile_in(scratch).unwrap();
    let read = |data: &[u8]| {
        file.write_all_at(data, 0).unwrap();
        let header = PeHeader { optional_offset: 0, optional_bytes: 224, sections: 1 };
        imports(&file, header, data.len() as u64)
    };
    // One section at file offset 512, RVA 0x1000. Two entries plus a
    // terminator per table. SDL3 ends exactly at the section boundary.
    let mut data = [0u8; 1024];
    for (at, value) in [
        (108, 14u32), (120, 0x1000), (124, 60), (216, 0x1040), (220, 96),
        (232, 512), (236, 0x1000), (240, 512), (244, 512),
        (512 + 12, 0x1100), (512 + 32, 0x1120),
        (576, 1), (580, 0x1140), (608, 1), (612, 0x11f7),
    ] {
        data[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    data[768..778].copy_from_slice(b"D3D12.dll\0");
    data[800..810].copy_from_slice(b"SDL2.dllx\0");
    data[832..842].copy_from_slice(b"DCOMP.DLL\0");
    data[1015..].copy_from_slice(b"sdl3.DLL\0");
    let hints = ImportHints { graphics: Graphics::Dx12, sdl2: false, sdl3: true, dcomp: true };
    assert_eq!(read(&data), Some(hints));
    data[808] = 0;
    assert_eq!(read(&data), Some(ImportHints { sdl2: true, ..hints }));
    data[1023] = b'x';
    assert_eq!(read(&data), None);
    data[1023] = 0;
    data[220] = 64;
    assert_eq!(read(&data), None);
}
