//! Optional renderer hint from the selected EXE, never a launch decision.
//! Inspect direct and delay-load imports, not strings in the executable or
//! other files beside it. Libraries selected at runtime need manual review.
use super::{PeHeader, check_pe};
use std::{fs::File, io, os::unix::fs::FileExt};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Graphics {
    Dx11,
    Dx12,
    Both,
    Unknown,
}

pub(crate) fn inspect_graphics(file: &File) -> io::Result<Graphics> {
    let size = file.metadata()?.len();
    let header = check_pe(true, file, 0, size)?;
    // An unsupported directory layout should not exclude a valid application.
    Ok(imports(file, header, size).unwrap_or(Graphics::Unknown))
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

// Only fixed-size PE32+ entries. At most 96 sections and 128 descriptors
// per directory; count and raw offsets in the file never size allocations.
fn imports(file: &File, header: PeHeader, size: u64) -> Option<Graphics> {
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
            let offset = locate(word(row, name), dll.len())?;
            file.read_exact_at(&mut dll, offset).ok()?;
            dx11 |= dll.eq_ignore_ascii_case(b"d3d11.dll\0");
            dx12 |= dll.eq_ignore_ascii_case(b"d3d12.dll\0");
        }
        if !done {
            return None;
        }
    }
    Some(match (dx11, dx12) {
        (true, false) => Graphics::Dx11,
        (false, true) => Graphics::Dx12,
        (true, true) => Graphics::Both,
        (false, false) => Graphics::Unknown,
    })
}
