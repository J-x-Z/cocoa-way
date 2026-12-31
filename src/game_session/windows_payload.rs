//! Owner-selected CWA1 packages and CWA2 read-only data snapshots for Proton.
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::ffi::{CStr, CString, OsStr};
use std::fs::{File, Metadata};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};

#[path = "asset_pick.rs"]
pub(crate) mod assets;
#[path = "windows_payload/catalog.rs"]
mod catalog;
#[path = "windows_payload/graphics.rs"]
mod graphics;
#[path = "windows_payload/project.rs"]
pub(crate) mod project;
#[allow(unused_imports)] // The CLI and panel share the parser, not the UI types.
pub(crate) use graphics::{Graphics, ImportHints, inspect_imports};

const ENTRY: &str = "game.exe";
const MAX_FILES: usize = 2048;
pub(crate) const MAX_DATA_FILES: usize = MAX_FILES - 1;
pub(crate) const MAX_BYTES: u64 = 512 << 20;
const HEADER: u64 = 4 + 4 + 64;
const CHANGED: &str = "A selected game file changed while packaging.";
const BAD_PATH: &str = "Invalid or conflicting Windows asset path.";
const BAD_ASSET: &str = "Select data files only, not executables or runtime overrides.";
const BAD_PE: &str = "Select a local x64 PE32+ Windows application.";
const BAD_SDL: &str = "Select the official x64 SDL2 2.32.10 or SDL3 3.4.22 DLL beside the EXE.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackProgress {
    Copying(u8),
    Verifying(u8),
}

// One meter for the whole pass, not one per file. Both the selected bytes
// and sealed package are bounded by project::TOTAL plus the small manifest.
fn progress(total: u64, report: impl Fn(u8)) -> impl FnMut(usize) {
    debug_assert_ne!(total, 0);
    let mut bytes = 0;
    let mut step = 0;
    report(0);
    move |n| {
        bytes += n as u64;
        let next = (bytes * 20 / total) as u8;
        if next > step {
            step = next;
            report(step * 5);
        }
    }
}

#[derive(serde::Deserialize)]
struct SdlPin<'a> {
    bytes: u64,
    sha256: &'a str,
}

// A whole relative name, not a basename. Folder walks still use valid_path.
fn sdl_pin(name: &str) -> Option<&'static SdlPin<'static>> {
    static SDL: std::sync::LazyLock<std::collections::BTreeMap<&str, SdlPin<'static>>> =
        std::sync::LazyLock::new(|| {
            serde_json::from_str(include_str!("../../native/guest/proton/sdl_pins.json"))
                .expect("bundled SDL inventory")
        });
    SDL.iter()
        .find(|(file, _)| name.eq_ignore_ascii_case(file))
        .map(|(_, pin)| pin)
}

#[allow(dead_code)] // Used by the panel after an individual file or directory pick.
pub(crate) fn allowed_asset_mode(name: &Path, mode: u32) -> bool {
    mode & 0o111 == 0 || name.to_str().and_then(sdl_pin).is_some()
}

pub(crate) struct Package {
    pub(crate) input: File,
    pub(crate) sha256: String,
    pub(crate) bytes: u64,
    pub(super) save_key: Option<[u8; 32]>,
    mapped: Vec<File>,
}

fn require(ok: bool, message: &'static str) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other(message))
    }
}

fn safe_component(part: &str) -> bool {
    if !(1..=96).contains(&part.len())
        || !part.as_bytes()[0].is_ascii_alphanumeric() && !part.starts_with('_')
        || part.ends_with([' ', '.'])
        || !part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_. ()+-".contains(&b))
    {
        return false;
    }
    let lower = part.to_ascii_lowercase();
    let stem = lower.split('.').next().unwrap().trim_end();
    !matches!(stem, "con" | "prn" | "aux" | "nul")
        && !matches!(
            stem.as_bytes(),
            [b'c', b'o', b'm', b'0'..=b'9'] | [b'l', b'p', b't', b'0'..=b'9']
        )
        && !lower.contains(".dll.")
        && !lower.contains(".exe.")
}

fn valid_part(part: &str) -> bool {
    safe_component(part) && data_name(&part.to_ascii_lowercase())
}

fn data_name(name: &str) -> bool {
    !matches!(
        name,
        "proton"
            | "wine"
            | "wine64"
            | "wineserver"
            | "dxvk.conf"
            | "vkd3d.conf"
            | "game.exe.config"
            | "game.exe.manifest"
    ) && !name.contains(".so.")
        && !matches!(
            name.rsplit_once('.').map(|(_, ext)| ext),
            Some(
                "exe"
                    | "com"
                    | "bat"
                    | "cmd"
                    | "drv"
                    | "sys"
                    | "py"
                    | "pyd"
                    | "pyc"
                    | "so"
                    | "dylib"
                    | "ocx"
                    | "cpl"
                    | "scr"
                    | "pif"
                    | "msi"
                    | "msix"
                    | "dll"
                    | "asi"
                    | "msp"
                    | "ps1"
                    | "vbs"
                    | "vbe"
                    | "wsf"
                    | "wsh"
                    | "js"
                    | "jse"
                    | "hta"
                    | "lnk"
                    | "sh"
                    | "bash"
                    | "zsh"
                    | "jar"
            )
        )
}

fn valid_path(name: &str) -> bool {
    (1..=180).contains(&name.len())
        && name.split('/').count() <= 12
        && name.split('/').all(valid_part)
}

fn arguments(argv: &[String]) -> io::Result<()> {
    require(
        argv.len() <= 64
            && argv.iter().all(|a| {
                (1..=512).contains(&a.len()) && a.bytes().all(|b| (32..=126).contains(&b))
            })
            && argv.iter().map(|a| a.len() + 1).sum::<usize>() <= 8192,
        "Invalid Windows application arguments.",
    )
}

fn check_tree(files: &BTreeSet<&str>, cwd: &str) -> io::Result<()> {
    let mut dirs = BTreeSet::new();
    for name in files {
        for (i, _) in name.match_indices('/') {
            dirs.insert(&name[..i]);
            require(dirs.len() <= MAX_FILES, BAD_PATH)?;
        }
    }
    require(cwd == "." || dirs.contains(cwd), BAD_PATH)?;
    let mut folded = BTreeSet::new();
    for name in files.iter().chain(&dirs) {
        require(folded.insert(name.to_ascii_lowercase()), BAD_PATH)?;
    }
    Ok(())
}

fn inventory<'a>(assets: &'a [PathBuf], argv: &[String]) -> io::Result<BTreeSet<&'a str>> {
    selected_files(assets, argv, true)
}

fn selected_files<'a>(
    assets: &'a [PathBuf],
    argv: &[String],
    allow_sdl: bool,
) -> io::Result<BTreeSet<&'a str>> {
    arguments(argv)?;
    require(
        assets.len() < MAX_FILES,
        "Too many Windows application files.",
    )?;
    let mut files = BTreeSet::from([ENTRY]);
    for asset in assets {
        // Validate the raw spelling before Path components can normalize it.
        let name = asset.to_str().ok_or_else(|| io::Error::other(BAD_PATH))?;
        require(
            (valid_path(name) || (allow_sdl && sdl_pin(name).is_some())) && files.insert(name),
            BAD_PATH,
        )?;
    }
    check_tree(&files, ".")?;
    Ok(files)
}

fn open_at(dir: &File, name: &CStr, flags: libc::c_int) -> io::Result<File> {
    // All lookups are single components relative to an already-open directory.
    let flags = flags | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NOCTTY | libc::O_NONBLOCK;
    let fd = unsafe { libc::openat(dir.as_raw_fd(), name.as_ptr(), flags, 0o400 as libc::c_int) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: openat returned a new descriptor, owned only by this File.
    Ok(unsafe { File::from_raw_fd(fd) })
}

fn directory(base: &File, path: &Path) -> io::Result<File> {
    let mut dir = base.try_clone()?;
    for part in path.components() {
        let name = CString::new(part.as_os_str().as_bytes())?;
        dir = open_at(&dir, &name, libc::O_RDONLY | libc::O_DIRECTORY)?;
    }
    Ok(dir)
}

fn local(file: &File) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        let mut fs = std::mem::MaybeUninit::<libc::statfs>::uninit();
        // SAFETY: fstatfs initializes fs on success.
        if unsafe { libc::fstatfs(file.as_raw_fd(), fs.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        require(
            unsafe { fs.assume_init() }.f_flags & libc::MNT_LOCAL as u32 != 0,
            "Select files on a local volume.",
        )?;
    }
    Ok(())
}

fn stat_at(dir: &File, name: &CStr) -> io::Result<libc::stat> {
    let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: fstatat initializes stat on success and never follows the leaf.
    let result = unsafe {
        libc::fstatat(
            dir.as_raw_fd(),
            name.as_ptr(),
            stat.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { stat.assume_init() })
}

fn same_id(meta: &Metadata, named: &libc::stat) -> bool {
    meta.dev() as libc::dev_t == named.st_dev && meta.ino() == named.st_ino as u64
}

fn unchanged(a: &Metadata, b: &Metadata) -> bool {
    a.dev() == b.dev()
        && a.ino() == b.ino()
        && a.len() == b.len()
        && a.mode() == b.mode()
        && a.nlink() == b.nlink()
        && a.mtime() == b.mtime()
        && a.mtime_nsec() == b.mtime_nsec()
        && a.ctime() == b.ctime()
        && a.ctime_nsec() == b.ctime_nsec()
}

enum Layout<'a> {
    X64 { leaf: &'a OsStr, dx12: bool },
    X86 { leaf: &'a OsStr },
    Catalog(&'a catalog::Book),
}

impl Layout<'_> {
    fn x86(&self) -> bool {
        matches!(self, Self::X86 { .. } | Self::Catalog(_))
    }

    fn entry(&self) -> &str {
        match self {
            Self::X64 { .. } | Self::X86 { .. } => ENTRY,
            Self::Catalog(book) => &book.entry,
        }
    }

    fn pin(&self, name: &str) -> io::Result<Option<(u64, &str)>> {
        Ok(match self {
            Self::X64 { .. } => sdl_pin(name).map(|pin| (pin.bytes, pin.sha256)),
            Self::X86 { .. } => None,
            Self::Catalog(book) => {
                let pin = book
                    .files
                    .get(name)
                    .ok_or_else(|| io::Error::other(BAD_PATH))?;
                Some((pin.bytes, pin.sha256.as_str()))
            }
        })
    }

    fn binary(&self, name: &str) -> bool {
        match self {
            Self::X64 { .. } => name == ENTRY || sdl_pin(name).is_some(),
            Self::X86 { .. } => name == ENTRY,
            Self::Catalog(_) => catalog::binary(name),
        }
    }
}

fn source(root: &File, layout: &Layout<'_>, name: &str) -> io::Result<(File, Metadata)> {
    let path = match layout {
        Layout::X64 { leaf, .. } | Layout::X86 { leaf } if name == ENTRY => Path::new(leaf),
        _ => Path::new(name),
    };
    open_source(root, path, layout.binary(name))
}

fn open_source(root: &File, path: &Path, binary: bool) -> io::Result<(File, Metadata)> {
    let dir = directory(root, path.parent().unwrap())?;
    let leaf = CString::new(path.file_name().unwrap().as_bytes())?;
    let before = stat_at(&dir, &leaf)?;
    require(
        before.st_mode & libc::S_IFMT == libc::S_IFREG && before.st_nlink == 1,
        "Select regular files without links.",
    )?;
    let file = open_at(&dir, &leaf, libc::O_RDONLY)?;
    let meta = file.metadata()?;
    require(
        meta.is_file() && meta.nlink() == 1 && same_id(&meta, &before),
        CHANGED,
    )?;
    local(&file)?;
    require(meta.mode() & 0o111 == 0 || binary, BAD_ASSET)?;
    Ok((file, meta))
}

struct PeHeader {
    x86: bool,
    optional_offset: u64,
    optional_bytes: u64,
    sections: u64,
}

fn directory_offset(x86: bool) -> usize {
    if x86 { 96 } else { 112 }
}

fn check_pe(file: &File, base: u64, size: u64, expected_x86: Option<bool>) -> io::Result<PeHeader> {
    let error = if expected_x86 == Some(true) {
        "Expected an i386 PE32 application."
    } else {
        BAD_PE
    };
    require(size >= 256, error)?;
    let mut dos = [0; 64];
    file.read_exact_at(&mut dos, base)?;
    let offset = u32::from_le_bytes(dos[60..].try_into().unwrap()) as u64;
    require(
        &dos[..2] == b"MZ" && (64..=1 << 20).contains(&offset) && offset + 94 <= size,
        error,
    )?;
    let mut pe = [0; 94];
    file.read_exact_at(&mut pe, base + offset)?;
    let word = |i: usize| u16::from_le_bytes([pe[i], pe[i + 1]]);
    let sections = word(6) as u64;
    let optional = word(20) as u64;
    let x86 = match (word(4), word(24)) {
        (0x014c, 0x10b) => true,
        (0x8664, 0x20b) => false,
        _ => return Err(io::Error::other(error)),
    };
    require(
        &pe[..4] == b"PE\0\0"
            && expected_x86.is_none_or(|expected| expected == x86)
            && (1..=96).contains(&sections)
            && optional >= directory_offset(x86) as u64
            && offset + 24 + optional + sections * 40 <= size
            && word(22) & 0x3002 == 2 // Executable, neither DLL nor system image.
            && matches!(word(92), 2 | 3),
        error,
    )?;
    Ok(PeHeader {
        x86,
        optional_offset: base + offset + 24,
        optional_bytes: optional,
        sections,
    })
}

fn executable(bytes: &[u8]) -> bool {
    bytes.starts_with(b"MZ")
        || bytes.starts_with(b"#!")
        || bytes.starts_with(b"\x7fELF")
        || matches!(
            bytes
                .get(..4)
                .map(|b| u32::from_be_bytes(b.try_into().unwrap())),
            Some(0xfeedface | 0xfeedfacf | 0xcefaedfe | 0xcffaedfe | 0xcafebabe | 0xcafebabf)
        )
}

// Cover only the gap between O_EXCL and unlink. Keep both descriptors open
// so cleanup can recheck the exact directory entry, including on early error.
struct PendingName<'a> {
    dir: &'a File,
    name: &'a CStr,
    writer: &'a File,
    linked: bool,
}

impl PendingName<'_> {
    fn unlink(&mut self, meta: &Metadata) -> io::Result<()> {
        let named = stat_at(self.dir, self.name)?;
        require(
            meta.is_file()
                && meta.nlink() == 1
                && meta.len() == 0
                && meta.uid() == unsafe { libc::geteuid() }
                && same_id(meta, &named)
                && named.st_nlink == 1
                && named.st_size == 0,
            CHANGED,
        )?;
        // SAFETY: name is the single component used for this exclusive create.
        if unsafe { libc::unlinkat(self.dir.as_raw_fd(), self.name.as_ptr(), 0) } != 0 {
            return Err(io::Error::last_os_error());
        }
        self.linked = false;
        Ok(())
    }
}

impl Drop for PendingName<'_> {
    fn drop(&mut self) {
        if self.linked
            && let Ok(meta) = self.writer.metadata()
        {
            let _ = self.unlink(&meta);
        }
    }
}

// Acquire the read handle before unlinking; no application bytes are ever
// written to a named file, even if the owner is interrupted mid-copy.
fn anonymous_package(dir: File) -> io::Result<(File, File)> {
    let key = RandomState::new().hash_one(());
    let name = CString::new(format!(".cwa1-{key:016x}"))?;
    let writer = open_at(&dir, &name, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL)?;
    let input = {
        let mut pending = PendingName {
            dir: &dir,
            name: &name,
            writer: &writer,
            linked: true,
        };
        let meta = writer.metadata()?;
        let input = open_at(&dir, &name, libc::O_RDONLY);
        pending.unlink(&meta)?;
        input?
    };
    let anon = writer.metadata()?;
    require(
        anon.nlink() == 0
            && anon.is_file()
            && anon.uid() == unsafe { libc::geteuid() }
            && anon.mode() & 0o7777 == 0o400
            && anon.len() == 0
            && unchanged(&anon, &input.metadata()?),
        "A private read-only package file is required.",
    )?;
    Ok((input, writer))
}

struct Item<'a> {
    name: &'a str,
    meta: Metadata,
    sha256: String,
}

// The wire digest includes argv and the graphics backend. Neither should
// select a new save slot. Bind all frozen files, including projected assets,
// so that different games using the same launcher cannot share a profile.
fn save_key(parent: &Path, layout: &Layout<'_>, items: &[Item<'_>]) -> Option<[u8; 32]> {
    let leaf = match layout {
        Layout::X64 { leaf, .. } | Layout::X86 { leaf } => leaf,
        Layout::Catalog(_) => return None,
    };
    let mut hash = Sha256::new();
    hash.update(b"Cocoa-Way local saves v1\0");
    hash.update(
        std::path::absolute(parent.join(leaf))
            .ok()?
            .as_os_str()
            .as_bytes(),
    );
    for item in items {
        hash.update([0]);
        hash.update(item.name.as_bytes());
        hash.update([0]);
        hash.update(item.sha256.as_bytes());
    }
    Some(hash.finalize().into())
}

fn manifest(
    layout: &Layout<'_>,
    argv: &[String],
    items: &[Item<'_>],
    mapped: &BTreeSet<&Path>,
) -> io::Result<Vec<u8>> {
    let (backend, cwd) = match layout {
        Layout::X64 { dx12: true, .. } => ("d3d12-vkd3d32-venus", "."),
        Layout::X64 { dx12: false, .. } => ("d3d11-dxvk26", "."),
        Layout::X86 { .. } => ("d3d11-wow64-dxvk26", "."),
        Layout::Catalog(book) => ("d3d11-wow64-dxvk26", book.cwd.as_str()),
    };
    // Insert in ASCII order too, in case serde_json is built with preserve_order.
    let mut files = serde_json::Map::new();
    for item in items {
        files.insert(
            item.name.to_owned(),
            json!({"bytes":item.meta.len(),"sha256":item.sha256}),
        );
    }
    let mut raw = if mapped.is_empty() {
        serde_json::to_vec(&json!({
            "argv":argv, "backend":backend, "cwd":cwd, "entry":layout.entry(), "files":files, "version":1
        }))?
    } else {
        let data: Vec<_> = items
            .iter()
            .map(|i| i.name)
            .filter(|name| mapped.contains(Path::new(name)))
            .collect();
        serde_json::to_vec(&json!({
            "argv":argv, "backend":backend, "cwd":cwd, "entry":layout.entry(),
            "files":files, "mapped":data, "version":2
        }))?
    };
    raw.push(b'\n');
    require(
        raw.len() <= 1 << 20,
        "Windows application manifest is too large.",
    )?;
    Ok(raw)
}

fn checkpoint(active: &impl Fn() -> bool) -> io::Result<()> {
    if active() {
        Ok(())
    } else {
        Err(io::ErrorKind::Interrupted.into())
    }
}

// Append only to a fresh private file, or verify in place with no output.
// Never consume more than the declared bytes, even if the source grows.
fn transfer(
    src: &mut File,
    mut dst: Option<&mut File>,
    mut left: u64,
    buffer: &mut [u8],
    asset: bool,
    active: &impl Fn() -> bool,
    advance: &mut impl FnMut(usize),
) -> io::Result<String> {
    // Allocation is only a hint. Read and hash every byte, including holes.
    let sparse = asset
        && dst.is_some()
        && left >= (1 << 20)
        && src.metadata()?.blocks().saturating_mul(512) < left;
    let mut zeros = 0_i64;
    let mut hash = Sha256::new();
    let mut first = true;
    while left != 0 {
        checkpoint(active)?;
        let n = left.min(buffer.len() as u64) as usize;
        let chunk = &mut buffer[..n];
        src.read_exact(chunk)?;
        if asset && first {
            require(!executable(chunk), BAD_ASSET)?;
        }
        first = false;
        hash.update(&*chunk);
        if let Some(out) = dst.as_deref_mut() {
            if sparse && chunk.iter().all(|&b| b == 0) {
                zeros += n as i64;
            } else {
                if zeros != 0 {
                    out.seek(SeekFrom::Current(zeros))?;
                    zeros = 0;
                }
                out.write_all(chunk)?;
            }
        }
        left -= n as u64;
        advance(n);
    }
    require(src.read(&mut [0])? == 0, CHANGED)?;
    if let Some(out) = dst
        && zeros != 0
    {
        // A seek past EOF alone would drop the final hole. Keep the cursor
        // after it, since the next inline resource shares this descriptor.
        let end = out.seek(SeekFrom::Current(zeros))?;
        out.set_len(end)?;
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn seal(
    input: &File,
    writer: File,
    bytes: u64,
    active: &impl Fn() -> bool,
) -> io::Result<Metadata> {
    checkpoint(&active)?;
    writer.sync_all()?;
    checkpoint(&active)?;
    let sealed = writer.metadata()?;
    drop(writer);
    require(
        sealed.nlink() == 0
            && sealed.mode() & 0o7777 == 0o400
            && sealed.len() == bytes
            && unchanged(&sealed, &input.metadata()?),
        CHANGED,
    )?;
    Ok(sealed)
}

fn exe_parts(exe: &Path) -> io::Result<(&Path, &OsStr)> {
    let leaf = exe.file_name().ok_or_else(|| io::Error::other(BAD_PE))?;
    require(
        exe.as_os_str().as_bytes().ends_with(leaf.as_bytes()),
        BAD_PE,
    )?;
    let parent = exe.parent().ok_or_else(|| io::Error::other(BAD_PE))?;
    Ok((parent, leaf))
}

/// Route selection only. Packaging checks the source and sealed image again.
pub(crate) fn is_x86_exe(exe: &Path) -> io::Result<bool> {
    let (parent, leaf) = exe_parts(exe)?;
    let root = directory(&File::open(".")?, parent)?;
    local(&root)?;
    let (file, meta) = open_source(&root, Path::new(leaf), true)?;
    let header = check_pe(&file, 0, meta.len(), None)?;
    require(unchanged(&meta, &file.metadata()?), CHANGED)?;
    Ok(header.x86)
}

/// Only x64 selections can use CWA2. Generic i386 is DX11, CWA1 and data only.
pub(crate) fn pack(
    scratch: &Path,
    dx12: bool,
    x86: bool,
    exe: &Path,
    assets: &[PathBuf],
    argv: &[String],
    selected: impl Fn(&Path, &Metadata) -> bool,
    active: impl Fn() -> bool,
    report: impl Fn(PackProgress),
) -> Result<Package, String> {
    assemble(
        scratch, dx12, x86, exe, assets, argv, selected, active, report,
    )
    .map_err(|error| format!("Cannot prepare the Windows application: {error}"))
}

/// Only pass a reviewed include_str! catalog, never text from the selected
/// installation. The caller owns root selection and the scratch reservation.
pub(crate) fn pack_catalog(
    scratch: &Path,
    root: &Path,
    book: &str,
    argv: &[String],
    active: impl Fn() -> bool,
    report: impl Fn(PackProgress),
) -> Result<Package, String> {
    catalog::assemble(scratch, root, book, argv, active, report)
        .map_err(|error| format!("Cannot prepare the Windows application: {error}"))
}

fn assemble(
    scratch: &Path,
    dx12: bool,
    x86: bool,
    exe: &Path,
    assets: &[PathBuf],
    argv: &[String],
    selected: impl Fn(&Path, &Metadata) -> bool,
    active: impl Fn() -> bool,
    report: impl Fn(PackProgress),
) -> io::Result<Package> {
    checkpoint(&active)?;
    require(!(x86 && dx12), "i386 applications require Direct3D 11.")?;
    let names = selected_files(assets, argv, !x86)?;
    let (parent, leaf) = exe_parts(exe)?;
    let layout = if x86 {
        Layout::X86 { leaf }
    } else {
        Layout::X64 { leaf, dx12 }
    };
    pack_files(
        scratch, parent, layout, names, argv, selected, active, report,
    )
}

fn pack_files(
    scratch: &Path,
    parent: &Path,
    layout: Layout<'_>,
    names: BTreeSet<&str>,
    argv: &[String],
    selected: impl Fn(&Path, &Metadata) -> bool,
    active: impl Fn() -> bool,
    report: impl Fn(PackProgress),
) -> io::Result<Package> {
    require(
        !scratch.as_os_str().is_empty(),
        "A private staging directory is required.",
    )?;
    let cwd = File::open(".")?;
    let dir = directory(&cwd, scratch)?;
    local(&dir)?;
    let private = dir.metadata()?;
    require(
        private.is_dir()
            && private.uid() == unsafe { libc::geteuid() }
            && private.mode() & 0o7777 == 0o700,
        "A private staging directory is required.",
    )?;

    let root = directory(&cwd, parent)?;
    local(&root)?;
    let bad_pin = match &layout {
        Layout::X64 { .. } => BAD_SDL,
        Layout::X86 { .. } => BAD_ASSET,
        Layout::Catalog(_) => "The installation does not match the bundled catalog.",
    };
    let mut items = Vec::with_capacity(names.len());
    let mut total = 0;
    let mut entry = None;
    for name in names {
        checkpoint(&active)?;
        let (file, meta) = source(&root, &layout, name)?;
        // Check the descriptor we opened, not just the path inspected in the picker.
        require(selected(Path::new(name), &meta), CHANGED)?;
        require(meta.len() <= project::TOTAL - total, project::TOO_LARGE)?;
        if let Some((size, _)) = layout.pin(name)? {
            require(meta.len() == size, bad_pin)?;
        }
        if name == layout.entry() {
            check_pe(&file, 0, meta.len(), Some(layout.x86()))?;
            entry = Some((items.len(), meta.len()));
        }
        total += meta.len();
        items.push(Item {
            name,
            meta,
            sha256: "0".repeat(64),
        });
    }

    // The approved executable and libraries must always fit in the guest.
    // Only ordinary data from a generic x64 selection can leave the inline body.
    let mapped = match layout {
        Layout::X64 { .. } if total > MAX_BYTES => {
            project::plan(items.iter().map(|i| (Path::new(i.name), i.meta.len())))?
        }
        _ => {
            require(total <= MAX_BYTES, project::TOO_MANY)?;
            BTreeSet::new()
        }
    };
    let inline = |slice: &[Item<'_>]| -> u64 {
        slice
            .iter()
            .filter(|i| !mapped.contains(Path::new(i.name)))
            .map(|i| i.meta.len())
            .sum()
    };
    let (entry_index, entry_len) = entry.ok_or_else(|| io::Error::other(BAD_PE))?;
    let entry_start = inline(&items[..entry_index]);
    let n = manifest(&layout, argv, &items, &mapped)?.len();
    let body = HEADER + n as u64;
    let bytes = body + inline(&items);
    if !mapped.is_empty() {
        super::local_app::storage(scratch, body + total)?;
    }
    checkpoint(&active)?;
    let (mut input, mut writer) = anonymous_package(dir.try_clone()?)?;
    writer.seek(SeekFrom::Start(body))?;
    let mut snapshots = Vec::with_capacity(mapped.len());
    let mut buffer = vec![0; 128 << 10];
    let mut copied = progress(total, |p| report(PackProgress::Copying(p)));
    for item in &mut items {
        checkpoint(&active)?;
        let (mut file, meta) = source(&root, &layout, item.name)?;
        require(unchanged(&item.meta, &meta), CHANGED)?;
        if mapped.contains(Path::new(item.name)) {
            let (read, mut write) = anonymous_package(dir.try_clone()?)?;
            item.sha256 = transfer(
                &mut file,
                Some(&mut write),
                meta.len(),
                &mut buffer,
                true,
                &active,
                &mut copied,
            )?;
            seal(&read, write, meta.len(), &active)?;
            snapshots.push(read);
        } else {
            item.sha256 = transfer(
                &mut file,
                Some(&mut writer),
                meta.len(),
                &mut buffer,
                !layout.binary(item.name),
                &active,
                &mut copied,
            )?;
        }
        if let Some((_, expected)) = layout.pin(item.name)? {
            require(item.sha256 == expected, bad_pin)?;
        }
        require(unchanged(&meta, &file.metadata()?), CHANGED)?;
    }
    checkpoint(&active)?;
    let raw = manifest(&layout, argv, &items, &mapped)?;
    require(raw.len() == n, CHANGED)?;
    writer.rewind()?;
    writer.write_all(if snapshots.is_empty() {
        b"CWA1"
    } else {
        b"CWA2"
    })?;
    writer.write_all(&(n as u32).to_le_bytes())?;
    writer.write_all(format!("{:x}", Sha256::digest(&raw)).as_bytes())?;
    writer.write_all(&raw)?;

    let sealed = seal(&input, writer, bytes, &active)?;
    // Check the actual image too, independent of source timestamp granularity.
    check_pe(&input, body + entry_start, entry_len, Some(layout.x86()))?;
    let mut verified = progress(bytes, |p| report(PackProgress::Verifying(p)));
    let sha256 = transfer(
        &mut input,
        None,
        bytes,
        &mut buffer,
        false,
        &active,
        &mut verified,
    )?;
    input.rewind()?;

    // Include files copied early in the batch and detect replacement of their root.
    let current = directory(&cwd, parent)?;
    let old = root.metadata()?;
    let now = current.metadata()?;
    require(old.dev() == now.dev() && old.ino() == now.ino(), CHANGED)?;
    for item in &items {
        checkpoint(&active)?;
        let (_, meta) = source(&current, &layout, item.name)?;
        require(unchanged(&item.meta, &meta), CHANGED)?;
    }
    require(unchanged(&sealed, &input.metadata()?), CHANGED)?;
    Ok(Package {
        input,
        sha256,
        bytes,
        save_key: save_key(parent, &layout, &items),
        mapped: snapshots,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{DirBuilderExt, symlink};

    #[test]
    fn windows_payload_subfolders_are_bounded_frozen_and_explicit() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let tmp = tempfile::tempdir_in(scratch).unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let exe = root.join("demo.exe");
        let choose = |dir: &str, cap| assets::select(&exe, vec![], &[dir.into()], cap, || true);
        fs::create_dir_all(root.join("assets/maps")).unwrap();
        fs::create_dir_all(root.join("assets/.backup")).unwrap();
        for path in [
            "note.txt",
            "assets/.DS_Store",
            "assets/.backup/tool.exe",
            "assets/maps/a.pak",
            "assets/z.dat",
        ] {
            fs::write(root.join(path), b"one").unwrap();
        }
        for bad in [
            "",
            ".",
            "..",
            "/assets",
            "assets/.",
            "assets/../assets",
            "assets/.backup",
            "assets//maps",
            "note.txt",
        ] {
            assert!(choose(bad, 8).is_err(), "{bad}");
        }
        assert!(choose("assets", 1).is_err());
        for name in ["assets/z.dat", "Assets/another.dat", "ASSETS/MAPS"] {
            assert!(
                assets::select(&exe, vec![name.into()], &["assets".into()], 8, || true).is_err()
            );
        }
        let selected = choose("assets", 2).unwrap();
        assert_eq!(
            selected.files,
            [
                PathBuf::from("assets/maps/a.pak"),
                PathBuf::from("assets/z.dat")
            ]
        );
        let name = &selected.files[0];
        fs::write(root.join("assets/maps/extra.pak"), b"two").unwrap();
        assert_eq!(selected.files.len(), 2);
        assert!(selected.matches(name, &fs::metadata(root.join(name)).unwrap()));
        fs::rename(root.join("assets/maps/extra.pak"), root.join(name)).unwrap();
        assert!(!selected.matches(name, &fs::metadata(root.join(name)).unwrap()));
        symlink(&root, root.join("assets/maps/loop")).unwrap();
        assert!(choose("assets", 8).is_err());
        assert!(choose("assets/maps/loop", 8).is_err());
        fs::remove_file(root.join("assets/maps/loop")).unwrap();
        fs::write(root.join("assets/SDL2.dll"), b"bad").unwrap();
        assert!(choose("assets", 8).is_err());
        fs::remove_file(root.join("assets/SDL2.dll")).unwrap();
        fs::write(root.join("assets/dxgi.dll"), b"bad").unwrap();
        assert!(choose("assets", 8).is_err());
    }

    #[test]
    fn windows_names_and_literal_arguments() {
        let names = |paths: &[&str]| {
            inventory(&paths.iter().map(PathBuf::from).collect::<Vec<_>>(), &[]).is_ok()
        };
        assert!(names(&["Data/one (2)+.pak", "Data/other", "_a/b"]));
        for bad in [
            "",
            "/x",
            "a\\b",
            "a//b",
            "a/./b",
            "../data",
            "a/",
            "x./a",
            "NUL.txt",
            "COM0 .data",
            "Game.exe",
            "game.exe/a",
            "DxGi.dll/a",
            "a.dll.data",
            "dir.bat/a",
            "a.exe.b/asset",
            "bad.MSIX",
            "bin/SDL2.DLL",
            "x.cmd",
            "y.exe",
            "x.sys",
            "x.so.1",
            "wine",
            "bin/DXVK.CONF",
            "GAME.EXE.Local/other",
        ] {
            assert!(!names(&[bad]), "{bad}");
        }
        for bad in [["A", "A"], ["A", "a"], ["D", "D/a"], ["D/a", "d/b"]] {
            assert!(!names(&bad));
        }
        assert!(inventory(&[], &vec!["x".repeat(511); 16]).is_ok());
        assert!(inventory(&[], &vec!["x".repeat(512); 16]).is_err());
        for bad in ["", "\n", "a\0b", "\x7f"] {
            assert!(inventory(&[], &[bad.to_owned()]).is_err());
        }
    }

    struct Fixture(PathBuf);

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn cwa1_early_cleanup_only_unlinks_the_original_empty_file() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let tmp = tempfile::tempdir_in(scratch).unwrap();
        let dir = File::open(tmp.path()).unwrap();
        let name = c".cwa1-test";
        let path = tmp.path().join(OsStr::from_bytes(name.to_bytes()));
        for replace in [false, true] {
            let writer =
                open_at(&dir, name, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL).unwrap();
            let pending = PendingName {
                dir: &dir,
                name,
                writer: &writer,
                linked: true,
            };
            if replace {
                fs::rename(&path, tmp.path().join("moved")).unwrap();
                File::create_new(&path).unwrap();
            }
            drop(pending);
            assert_eq!(path.try_exists().unwrap(), replace);
            assert_eq!(writer.metadata().unwrap().nlink(), u64::from(replace));
        }
    }

    #[test]
    fn sparse_assets_retain_holes_bytes_digest_and_next_offset() {
        use std::cell::RefCell;

        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let dir = tempfile::tempdir_in(scratch).unwrap();
        let package = || anonymous_package(File::open(dir.path()).unwrap()).unwrap();
        let (mut source, writer) = package();
        let size = (3 << 20) + 37;
        writer.set_len(size).unwrap();
        writer.write_all_at(b"middle", 1 << 20).unwrap();
        drop(writer);
        let (mut input, mut output) = package();
        output.write_all(b"head").unwrap();
        let seen = RefCell::new(Vec::new());
        let hash = transfer(
            &mut source,
            Some(&mut output),
            size,
            &mut vec![0; 128 << 10],
            true,
            &|| true,
            &mut progress(size, |p| seen.borrow_mut().push(p)),
        )
        .unwrap();
        assert_eq!(output.metadata().unwrap().len(), size + 4);
        assert_eq!(output.stream_position().unwrap(), size + 4);
        output.write_all(b"next").unwrap();
        let mut bytes = Vec::new();
        input.read_to_end(&mut bytes).unwrap();
        assert_eq!(&bytes[..4], b"head");
        assert_eq!(&bytes[4 + size as usize..], b"next");
        let mut original = Vec::new();
        source.rewind().unwrap();
        source.read_to_end(&mut original).unwrap();
        assert_eq!(&bytes[4..4 + size as usize], original.as_slice());
        assert_eq!(hash, format!("{:x}", Sha256::digest(&original)));
        assert_eq!(seen.into_inner(), (0..=100).step_by(5).collect::<Vec<u8>>());
    }

    #[test]
    fn cwa1_cancel_stops_copy_and_rehash_at_chunk_boundaries() {
        use std::cell::Cell;

        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let dir = tempfile::tempdir_in(scratch).unwrap();
        let package = || anonymous_package(File::open(dir.path()).unwrap()).unwrap();
        let (mut source, writer) = package();
        writer.set_len(512 << 10).unwrap();
        drop(writer);
        let (mut input, mut output) = package();
        let mut buffer = vec![0; 128 << 10];
        let seen = Cell::new(false);
        let first_only = || !seen.replace(true);
        let copy = transfer(
            &mut source,
            Some(&mut output),
            512 << 10,
            &mut buffer,
            true,
            &first_only,
            &mut |_| {},
        );
        assert_eq!(copy.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert_eq!(output.metadata().unwrap().len(), 128 << 10);
        output.set_len(512 << 10).unwrap();
        drop(output);
        seen.set(false);
        let hash = transfer(
            &mut input,
            None,
            512 << 10,
            &mut buffer,
            false,
            &first_only,
            &mut |_| {},
        );
        assert_eq!(hash.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert_eq!(input.stream_position().unwrap(), 128 << 10);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    pub(super) fn pe_image(x86: bool) -> [u8; 512] {
        let mut pe = [0u8; 512];
        pe[..2].copy_from_slice(b"MZ");
        pe[60] = 64;
        if x86 {
            pe[64..71].copy_from_slice(b"PE\0\0L\x01\x01");
            pe[84..90].copy_from_slice(b"\xe0\0\x02\x01\x0b\x01");
        } else {
            pe[64..71].copy_from_slice(b"PE\0\0d\x86\x01");
            pe[84..90].copy_from_slice(b"\xf0\0\x02\0\x0b\x02");
        }
        pe[156] = 2;
        pe
    }

    #[test]
    fn local_save_key_binds_frozen_inputs_not_arguments_or_backend() {
        let dir =
            tempfile::tempdir_in(Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp")).unwrap();
        let root = dir.path();
        let scratch = root.join("scratch");
        fs::DirBuilder::new().mode(0o700).create(&scratch).unwrap();
        let a = root.join("App.exe");
        let b = root.join("Other.exe");
        fs::write(&a, pe_image(false)).unwrap();
        fs::write(&b, pe_image(false)).unwrap();
        fs::write(root.join("data.bin"), b"one").unwrap();
        let key = |exe: &Path, dx12, args: &[String]| {
            pack(
                &scratch,
                dx12,
                false,
                exe,
                &["data.bin".into()],
                args,
                |_, _| true,
                || true,
                |_| {},
            )
            .unwrap()
            .save_key
            .unwrap()
        };
        let k = key(&a, false, &[]);
        assert_eq!(k, key(&a, true, &["--windowed".into()]));
        assert_ne!(k, key(&b, false, &[]));
        fs::write(root.join("data.bin"), b"two").unwrap();
        assert_ne!(k, key(&a, false, &[]));
        fs::write(root.join("data.bin"), b"one").unwrap();
        let mut updated = pe_image(false);
        updated[511] ^= 1;
        fs::write(&a, updated).unwrap();
        assert_ne!(k, key(&a, false, &[]));
    }

    #[test]
    fn cwa1_wire_read_only_and_cleanup() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/tmp")
            .join(format!(
                "cwa1-test-{:016x}",
                RandomState::new().hash_one(())
            ));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let fixture = Fixture(root);
        let dir = &fixture.0;
        let scratch = dir.join("scratch");
        fs::DirBuilder::new().mode(0o700).create(&scratch).unwrap();
        let exe = dir.join("Selected.exe");
        fs::write(&exe, pe_image(false)).unwrap();
        fs::write(dir.join("A.dat"), b"abc").unwrap();
        fs::write(dir.join("z.dat"), b"end").unwrap();
        let assets = [PathBuf::from("z.dat"), PathBuf::from("A.dat")];
        let args = ["two words".into(), r"a\b".into(), "\"$;".into()];

        for rejected in [ENTRY, "z.dat"] {
            let result = pack(
                &scratch,
                false,
                false,
                &exe,
                &assets,
                &args,
                |name, _| name != Path::new(rejected),
                || true,
                |_| {},
            );
            assert!(result.err().unwrap().contains(CHANGED));
            assert_eq!(fs::read_dir(&scratch).unwrap().count(), 0);
        }
        let prepare = |dx12, x86, files: &[PathBuf]| {
            pack(
                &scratch,
                dx12,
                x86,
                &exe,
                files,
                &args,
                |_, _| true,
                || true,
                |_| {},
            )
        };
        // Independent CWA1 hashes for each architecture and backend.
        for (dx12, x86, n, hash) in [
            (
                false,
                true,
                412,
                "ed6b0ea6b2e4f46737e454758cd203f92d51f6da4ce4e5b5f7ec797e1b7430d0",
            ),
            (
                false,
                false,
                406,
                "f3e29d4d6a7f33a45273d71d5f7239a382542c9df7fbacd0b2832d8ee0c1e4c8",
            ),
            (
                true,
                false,
                413,
                "d7b586ae455a5c05845c5eca2dde40d8363cc40c56b00596b5f799ac8f78f8f6",
            ),
        ] {
            let pe = pe_image(x86);
            fs::write(&exe, pe).unwrap();
            assert_eq!(is_x86_exe(&exe).unwrap(), x86);
            assert!(prepare(false, !x86, &assets).is_err());
            if x86 {
                assert!(prepare(true, true, &assets).is_err());
                for dll in ["SDL2.dll", "sdl3.DLL", "d3d11.dll"] {
                    assert!(
                        prepare(false, true, &[dll.into()])
                            .err()
                            .unwrap()
                            .contains(BAD_PATH)
                    );
                }
            }
            let mut package = prepare(dx12, x86, &assets).unwrap();
            let meta = package.input.metadata().unwrap();
            assert_eq!((meta.mode() & 0o7777, meta.nlink()), (0o400, 0));
            assert_eq!(fs::read_dir(&scratch).unwrap().count(), 0);
            let flags = unsafe { libc::fcntl(package.input.as_raw_fd(), libc::F_GETFL) };
            assert_eq!(flags & libc::O_ACCMODE, libc::O_RDONLY);
            assert_eq!(package.input.stream_position().unwrap(), 0);
            let mut wire = Vec::new();
            package.input.read_to_end(&mut wire).unwrap();
            assert_eq!(package.sha256, hash);
            assert_eq!(package.bytes, wire.len() as u64);
            assert_eq!(format!("{:x}", Sha256::digest(&wire)), hash);
            assert_eq!(&wire[..4], b"CWA1");
            assert_eq!(u32::from_le_bytes(wire[4..8].try_into().unwrap()), n);
            let body = HEADER as usize + n as usize;
            assert_eq!(&wire[body..body + 3], b"abc");
            assert_eq!(&wire[body + 3..body + 515], &pe);
            assert_eq!(&wire[body + 515..], b"end");
        }
        assert!(inventory(&["data/SDL3.dll".into()], &[]).is_err());
        assert!(inventory(&["sdl2.DLL".into(), "SDL2.dll".into()], &[]).is_err());
        for name in ["sdl2.DLL", "SDL3.dll"] {
            let pin = sdl_pin(name).unwrap();
            assert_eq!(pin.sha256.len(), 64);
            let path = dir.join(name);
            let file = File::create(path).unwrap();
            for len in [0, pin.bytes] {
                file.set_len(len).unwrap();
                let wrong = prepare(false, false, &[name.into()]);
                assert!(wrong.err().unwrap().contains(BAD_SDL));
                assert_eq!(fs::read_dir(&scratch).unwrap().count(), 0);
            }
        }
        let mut pe = pe_image(false);
        fs::write(dir.join("z.dat"), pe).unwrap();
        assert!(prepare(false, false, &assets).is_err());
        symlink(dir, dir.join("alias")).unwrap();
        assert!(is_x86_exe(&dir.join("alias/Selected.exe")).is_err());
        assert!(prepare(false, false, &["alias/A.dat".into()]).is_err());
        pe[69] = 0xaa;
        fs::write(&exe, pe).unwrap();
        assert!(prepare(false, false, &[]).is_err());
        fs::remove_dir(scratch).unwrap(); // empty after both success and partial-write failure
    }
}

// FVPROV1 45050 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiMDZhYTFjZDhlODc3ZjlhZDMwYmE2NjQwMDc1NzAwZTJjMjU1Yjg0MGM0YTlhZWM5ZGExMTQ5NzI2YmYwMWEzZiIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2Uvc3JjL2dhbWVfc2Vzc2lvbi93aW5kb3dzX3BheWxvYWQucnMifSwic2lnbmF0dXJlcyI6W3sia2V5X2lkIjoiOTllYTYzZWZjY2ZkMGZkYmQ2OGUxNmVkOGYwM2QzMzdmMTVlYzJlNGE2YTNkNjRlMTFkNzE0ZWExZTU0MjUzMyIsInB1YmxpY19rZXlfaGV4IjoiYWRiM2UxN2NkMTJmOTU2ZDAwNzBlMTY2M2Y1MzE1MzdmY2VkZjczMDhkMDE2NThmZWE0NTZmZWVhOGY3ZmJjNSIsInNpZ25hdHVyZV9oZXgiOiI3MmU0N2YxYTY3NzAzMzhjNTEwYmNkMzUzMDI3OTdkNzlhNmJlZWMxN2E3ZjUxY2VkMGUyNThjYjAyZTU5Y2MzZTNmY2NmYWY5ZWY1N2U0ZTQ3ODM5MTMzZGI4MjhhMDE4M2I0ZmZhYjJiOTZmYTY2NzhkNmUwYThkMDI4OWYwYyJ9XX1d FVPROV1-END
