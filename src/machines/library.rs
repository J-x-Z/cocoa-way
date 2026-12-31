//! The index contains references, never VM data. Only explicitly selected
//! libraries are used; a missing mount is not an invitation to mkdir -p.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config_file::{self, ConfigLock, invalid};
use crate::container_sessions::ProfileId;

const GIB: u64 = 1 << 30;
pub(crate) const CREATION_MARGIN_GIB: u64 = 1;
const MAX_MACHINES: usize = 128;
const FILES: [&str; 4] = ["machine.json", "MachineID.bin", "EFI.bin", "Disk.raw"];

/// Stored in the machine, never inferred from a filename or silently substituted.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Provider {
    #[default]
    Linux,
    #[serde(rename = "macos")]
    MacOS,
    WindowsHvf,
    WindowsTcg,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Translation {
    #[default]
    Native,
    Rosetta,
}

impl Provider {
    pub fn guest_arch(self, host: &str) -> &str {
        match self {
            Self::Linux => host,
            Self::MacOS | Self::WindowsHvf => "arm64",
            Self::WindowsTcg => "x86_64",
        }
    }

    pub fn windows(self) -> bool {
        matches!(self, Self::WindowsHvf | Self::WindowsTcg)
    }

    pub fn media(self) -> &'static [&'static str] {
        match self {
            Self::Linux => &["iso"],
            Self::MacOS => &["ipsw"],
            Self::WindowsHvf | Self::WindowsTcg => &["iso", "raw"],
        }
    }

    fn accepts(self, path: &Path) -> bool {
        path.extension()
            .is_some_and(|e| self.media().iter().any(|ext| e.eq_ignore_ascii_case(ext)))
    }

    pub fn label(self, translation: Translation) -> &'static str {
        match (self, translation) {
            (Self::Linux, Translation::Native) => "Linux",
            (Self::Linux, Translation::Rosetta) => "Linux + Rosetta",
            (Self::MacOS, _) => "macOS",
            (Self::WindowsHvf, _) => "Windows ARM · QEMU HVF",
            (Self::WindowsTcg, _) => "Windows x64 · QEMU TCG",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Draft {
    pub provider: Provider,
    pub translation: Translation,
    pub offline: bool,
    pub name: String,
    pub cpus: u32,
    pub memory_mib: u64,
    pub disk_gib: u64,
    pub installer: PathBuf,
    pub library: PathBuf,
}

#[derive(Clone, Deserialize, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Spec {
    version: u8,
    // Version 1 bundles made before provider selection were all native Linux.
    #[serde(default)]
    pub provider: Provider,
    #[serde(default)]
    pub translation: Translation,
    pub id: ProfileId,
    pub name: String,
    pub arch: String,
    pub cpus: u32,
    pub memory_mib: u64,
    pub disk_gib: u64,
    pub installer: Option<PathBuf>,
}

pub(crate) fn architecture() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    }
}

impl Spec {
    fn validate(&self) -> io::Result<()> {
        if self.version != 1
            || !self.id.is_saved()
            || !matches!(self.arch.as_str(), "arm64" | "x86_64")
        {
            return Err(invalid(
                "Unsupported virtual machine format or architecture.",
            ));
        }
        if self.name.trim().is_empty()
            || self.name.chars().count() > 60
            || self.name.chars().any(char::is_control)
        {
            return Err(invalid("Choose a name with 1 to 60 characters."));
        }
        if self.cpus == 0 || self.memory_mib < 512 || !(1..=16_384).contains(&self.disk_gib) {
            return Err(invalid(
                "Use at least 1 CPU, 512 MiB of memory and 1 to 16384 GiB of storage.",
            ));
        }
        if self.provider.guest_arch(&self.arch) != self.arch
            || (self.translation == Translation::Rosetta
                && (self.provider != Provider::Linux || self.arch != "arm64"))
        {
            return Err(invalid(
                "Incompatible guest architecture, provider or translation.",
            ));
        }
        if self
            .installer
            .as_deref()
            .is_some_and(|p| !p.is_absolute() || !self.provider.accepts(p))
        {
            return Err(invalid("Choose matching local installation media."));
        }
        Ok(())
    }

    pub(super) fn check_host(&self, limits: &super::worker::Limits) -> io::Result<()> {
        self.validate()?;
        if !limits.supports(self.provider, self.translation) {
            return Err(invalid(
                "The requested virtual machine backend is unavailable. Check the host capabilities.",
            ));
        }
        if self.provider != Provider::WindowsTcg && self.arch != limits.arch {
            return Err(invalid("The guest architecture does not match this Mac."));
        }
        if !(limits.min_cpus..=limits.max_cpus).contains(&self.cpus)
            || !(limits.min_memory_mib..=limits.max_memory_mib).contains(&self.memory_mib)
        {
            return Err(invalid(format!(
                "CPU: {}-{}; RAM: {}-{} MiB.",
                limits.min_cpus, limits.max_cpus, limits.min_memory_mib, limits.max_memory_mib
            )));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    pub spec: Spec,
    pub bundle: PathBuf,
    seal: String,
    // Host preference, not a change to the registered image or machine.json.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub offline: bool,
    // Authority to edit or trash is local to this catalog and not portable.
    owned_inodes: Option<[u64; 2]>,
    // Only present between the two catalog writes of an explicit resource edit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending_resources: Option<Resources>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Resources {
    pub cpus: u32,
    pub memory_mib: u64,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Library {
    pub folder: Option<PathBuf>,
    pub entries: Vec<Entry>,
}

fn regular(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(invalid("Expected a regular file."));
    }
    Ok(file)
}

fn new_file(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)
}

fn installer(path: &Path, provider: Provider) -> io::Result<()> {
    use std::os::unix::fs::FileExt;
    if !provider.accepts(path) {
        return Err(invalid("Choose matching local installation media."));
    }
    let file = regular(path).map_err(|e| invalid(format!("{}: {e}", path.display())))?;
    if file.metadata()?.nlink() != 1 {
        return Err(invalid(
            "Installation media must be a regular file without links.",
        ));
    }
    let size = file.metadata()?.len();
    if provider == Provider::MacOS {
        // Only the native helper can check the IPSW's actual hardware requirements.
        let mut magic = [0; 4];
        if size >= 65536 && file.read_exact_at(&mut magic, 0).is_ok() && magic == *b"PK\x03\x04" {
            return Ok(());
        }
        return Err(invalid("Select a valid macOS restore image (.ipsw)."));
    }
    if size < 64 * 1024 || size % 512 != 0 {
        return Err(invalid("The installer is incomplete or not a disk image."));
    }
    if provider.windows()
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("raw"))
    {
        // Only a single bootable, sector-aligned FAT32 setup partition.
        // The helper additionally walks EFI/BOOT and checks the PE machine.
        let mut mbr = [0; 512];
        file.read_exact_at(&mut mbr, 0)?;
        let start = u32::from_le_bytes(mbr[454..458].try_into().unwrap());
        let count = u32::from_le_bytes(mbr[458..462].try_into().unwrap());
        if !(256 << 20..=32 * GIB).contains(&size)
            || mbr[510..] != [0x55, 0xaa]
            || mbr[446] != 0x80
            || mbr[450] != 0x0c
            || mbr[462..510] != [0; 48]
            || start != 2048
            || u64::from(start) + u64::from(count) != size / 512
        {
            return Err(invalid(
                "Choose a Windows setup disk with one bootable MBR FAT32 partition.",
            ));
        }
        return Ok(());
    }
    let mut magic = [0u8; 5];
    for block in 16..=20 {
        file.read_exact_at(&mut magic, block * 2048 + 1)?;
        if matches!(&magic, b"CD001" | b"BEA01") {
            return Ok(());
        }
    }
    Err(invalid("The installer is incomplete or not a disk image."))
}

pub(super) fn check_space(available: Option<u64>, required: u64) -> io::Result<()> {
    let available = available.ok_or_else(|| invalid("Cannot check free space on this volume."))?;
    if available < required.saturating_add(CREATION_MARGIN_GIB * GIB) {
        return Err(invalid(
            "Insufficient space. Leave at least 1 GiB free beyond the requested disk size.",
        ));
    }
    Ok(())
}

fn existing_folder(path: &Path) -> io::Result<PathBuf> {
    if !path.is_absolute() || !path.is_dir() {
        return Err(invalid(
            "Reconnect the volume or choose an existing folder.",
        ));
    }
    fs::canonicalize(path)
}

pub(super) struct Inspection {
    pub allocated: u64,
    pub owned: bool,
    pub busy: bool,
    pub can_install: bool,
}

// A concurrent fork can retain a descriptor until exec. Release both
// advisory locks at scope exit rather than waiting for the last close.
struct CheckLock(File);

impl CheckLock {
    fn acquire(file: File) -> io::Result<Self> {
        file.try_lock()
            .map_err(|_| invalid("The virtual machine is already in use."))?;
        Ok(Self(file))
    }
}

impl Drop for CheckLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

#[test]
fn completed_check_releases_an_inherited_descriptor() {
    let dir = tempfile::tempdir().unwrap();
    let original = File::open(dir.path()).unwrap();
    let _inherited = original.try_clone().unwrap();
    let check = CheckLock::acquire(original).unwrap();
    assert!(CheckLock::acquire(File::open(dir.path()).unwrap()).is_err());
    drop(check);
    CheckLock::acquire(File::open(dir.path()).unwrap()).unwrap();
}

impl Entry {
    fn read(bundle: &Path, own: bool) -> io::Result<(Self, u64)> {
        let folder = existing_folder(bundle)?;
        if folder != bundle {
            return Err(invalid("Locate the original machine folder, not a link."));
        }
        let json = config_file::read(&folder.join(FILES[0]))?
            .ok_or_else(|| invalid("Select a Cocoa-Way machine folder containing machine.json."))?;
        let spec: Spec = serde_json::from_str(&json).map_err(invalid)?;
        spec.validate()?;
        let mut identity = Vec::new();
        let machine_id = regular(&folder.join(FILES[1]))?;
        if machine_id.metadata()?.nlink() != 1
            || regular(&folder.join(FILES[0]))?.metadata()?.nlink() != 1
        {
            return Err(invalid("Machine files must not be linked."));
        }
        let (id_limit, firmware_limit) = if spec.provider == Provider::MacOS {
            (65536, 512 * 1024 * 1024)
        } else {
            (4096, 64 * 1024 * 1024)
        };
        machine_id
            .take(id_limit as u64 + 1)
            .read_to_end(&mut identity)?;
        let efi = regular(&folder.join(FILES[2]))?.metadata()?;
        let disk = regular(&folder.join(FILES[3]))?.metadata()?;
        if !(1..=id_limit).contains(&identity.len())
            || !(512..=firmware_limit).contains(&efi.len())
            || disk.len() != spec.disk_gib * GIB
            || disk.nlink() != 1
            || efi.nlink() != 1
        {
            return Err(invalid(
                "The virtual disk, EFI store or machine identifier is invalid.",
            ));
        }
        let seal = format!("{:x}", Sha256::digest(&identity));
        let owned_inodes = if own {
            Some([folder.metadata()?.ino(), disk.ino()])
        } else {
            None
        };
        Ok((
            Self {
                spec,
                bundle: folder,
                seal,
                offline: false,
                owned_inodes,
                pending_resources: None,
            },
            disk.blocks().saturating_mul(512),
        ))
    }

    fn lock(&self) -> io::Result<[CheckLock; 2]> {
        let directory = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&self.bundle)?;
        let directory = CheckLock::acquire(directory)?;
        let identity = CheckLock::acquire(regular(&self.bundle.join(FILES[1]))?)?;
        Ok([directory, identity])
    }

    pub(super) fn storage_binding(&self) -> io::Result<String> {
        let actual = [
            self.bundle.metadata()?.ino(),
            regular(&self.bundle.join(FILES[3]))?.metadata()?.ino(),
        ];
        if self.owned_inodes.is_some_and(|expected| expected != actual) {
            return Err(invalid("Virtual machine files changed during setup."));
        }
        Ok(format!("{}:{}", actual[0], actual[1]))
    }

    fn verify(&self) -> io::Result<(u64, bool)> {
        let (fresh, bytes) = Self::read(&self.bundle, true)?;
        if self.pending_resources.is_some()
            || self.spec != fresh.spec
            || self.seal != fresh.seal
            || (self.owned_inodes.is_some() && self.owned_inodes != fresh.owned_inodes)
        {
            return Err(invalid(
                "Machine identity or configuration changed. Locate the original machine.",
            ));
        }
        Ok((bytes, self.owned_inodes == fresh.owned_inodes))
    }

    pub(super) fn editable_resources(&self) -> bool {
        // Restore-image-specific macOS minimums are not part of the host probe.
        self.owned_inodes.is_some()
            && self.pending_resources.is_none()
            && self.spec.provider != Provider::MacOS
    }

    fn with_resources(&self, resources: Resources) -> io::Result<Self> {
        if !self.editable_resources() {
            return Err(invalid("The machine state changed. Reload and try again."));
        }
        let mut next = self.clone();
        next.spec.cpus = resources.cpus;
        next.spec.memory_mib = resources.memory_mib;
        next.spec.validate()?;
        Ok(next)
    }

    // A crash can leave the intent in the index. Resolve only an exact, owned
    // before/after image; never write to the bundle on load or guess if missing.
    fn resolve_resources(&mut self) -> io::Result<()> {
        if let Some(resources) = self.pending_resources.take() {
            let next = self.with_resources(resources)?;
            if next.verify().is_ok() {
                *self = next;
            } else if self.verify().is_err() {
                self.pending_resources = Some(resources);
            }
        }
        Ok(())
    }

    pub(super) fn inspect(&self) -> io::Result<Inspection> {
        let (allocated, owned) = self.verify()?;
        Ok(Inspection {
            allocated,
            owned,
            busy: self.lock().is_err(),
            can_install: self.spec.installer.as_deref().is_some_and(|p| p.is_file()),
        })
    }

    pub(super) fn check_boot(&self, with_installer: bool) -> io::Result<()> {
        let _lease = self.lock()?;
        self.verify()?;
        if with_installer {
            installer(
                self.spec
                    .installer
                    .as_deref()
                    .ok_or_else(|| invalid("Choose matching local installation media."))?,
                self.spec.provider,
            )?;
        }
        check_space(
            crate::diagnostics::filesystem_available_bytes(&self.bundle),
            0,
        )
    }

    pub(super) fn trash(
        &self,
        move_to_trash: impl FnOnce(&Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let _lease = self.lock()?;
        if !self.verify()?.1 {
            return Err(invalid(
                "Only an original machine created here can be moved to the Trash.",
            ));
        }
        for child in fs::read_dir(&self.bundle)? {
            let child = child?;
            if !child.file_type()?.is_file()
                || child.metadata()?.nlink() != 1
                || !FILES
                    .iter()
                    .copied()
                    .chain([".DS_Store"])
                    .any(|s| child.file_name() == s)
            {
                return Err(invalid(
                    "This machine contains other files. Remove it from the list instead.",
                ));
            }
        }
        move_to_trash(&self.bundle)
    }
}

impl Library {
    fn decode(text: Option<&str>) -> io::Result<Self> {
        let Some(text) = text else {
            return Ok(Self::default());
        };
        let mut shelf: Self = serde_json::from_str(text).map_err(invalid)?;
        if shelf.entries.len() > MAX_MACHINES
            || shelf.folder.as_deref().is_some_and(|p| !p.is_absolute())
        {
            return Err(invalid("Invalid virtual machine index."));
        }
        for (i, e) in shelf.entries.iter().enumerate() {
            e.spec.validate()?;
            if !e.bundle.is_absolute()
                || (e.offline && e.spec.provider != Provider::Linux)
                || e.seal.len() != 64
                || shelf.entries[..i]
                    .iter()
                    .any(|r| r.spec.id == e.spec.id || r.bundle == e.bundle || r.seal == e.seal)
            {
                return Err(invalid(
                    "Invalid or duplicate virtual machine registration.",
                ));
            }
        }
        for entry in &mut shelf.entries {
            entry.resolve_resources()?;
        }
        Ok(shelf)
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        Self::decode(config_file::read(path)?.as_deref())
    }

    pub fn edit<T>(path: &Path, action: impl FnOnce(&mut Self) -> io::Result<T>) -> io::Result<T> {
        let _lock = ConfigLock::acquire(path)?;
        let old = config_file::read(path)?;
        let mut shelf = Self::decode(old.as_deref())?;
        let result = action(&mut shelf)?;
        let json = serde_json::to_string_pretty(&shelf).map_err(invalid)?;
        config_file::atomic_write(path, old.as_deref(), &json)?;
        Ok(result)
    }

    fn position(&self, expected: &Entry) -> io::Result<usize> {
        self.entries
            .iter()
            .position(|e| e == expected)
            .ok_or_else(|| invalid("The machine list has changed. Reload and try again."))
    }

    pub fn current(&self, expected: &Entry) -> io::Result<&Entry> {
        self.position(expected).map(|i| &self.entries[i])
    }

    pub fn set_offline(&mut self, expected: &Entry, offline: bool) -> io::Result<()> {
        let i = self.position(expected)?;
        if expected.spec.provider != Provider::Linux {
            return Err(invalid("Only Linux machines support this network setting."));
        }
        let _lease = expected.lock()?;
        expected.verify()?;
        self.entries[i].offline = offline;
        Ok(())
    }

    pub(super) fn set_resources(
        path: &Path,
        expected: &Entry,
        resources: Resources,
        limits: &super::worker::Limits,
    ) -> io::Result<()> {
        let _lock = ConfigLock::acquire(path)?;
        let original = config_file::read(path)?
            .ok_or_else(|| invalid("The machine list has changed. Reload and try again."))?;
        let mut shelf = Self::decode(Some(&original))?;
        let i = shelf.position(expected)?;
        let next = expected.with_resources(resources)?;
        next.spec.check_host(limits)?;
        if next.offline && !limits.linux_offline {
            return Err(invalid("This VM helper does not support offline Linux."));
        }
        let _lease = expected.lock()?;
        let machine = expected.bundle.join(FILES[0]);
        let before = config_file::read(&machine)?
            .ok_or_else(|| invalid("The machine state changed. Reload and try again."))?;
        if !expected.verify()?.1
            || serde_json::from_str::<Spec>(&before).map_err(invalid)? != expected.spec
        {
            return Err(invalid("The machine state changed. Reload and try again."));
        }
        if next == *expected {
            return Ok(());
        }

        // Preserve omitted fields in older v1 bundles.
        let mut document: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(&before).map_err(invalid)?;
        document.insert("cpus".into(), resources.cpus.into());
        document.insert("memory_mib".into(), resources.memory_mib.into());
        let after = serde_json::to_string_pretty(&document).map_err(invalid)?;
        // Both native backends bound their metadata read to 64 KiB.
        if after.len() > 64 * 1024 {
            return Err(invalid("Invalid virtual machine configuration."));
        }

        // The catalog and bundle may be on different volumes. Durably record
        // the approved pair first; the machine.json rename is the commit point.
        shelf.entries[i].pending_resources = Some(resources);
        let intent = serde_json::to_string_pretty(&shelf).map_err(invalid)?;
        shelf.entries[i] = next;
        let committed = serde_json::to_string_pretty(&shelf).map_err(invalid)?;
        config_file::atomic_write(path, Some(&original), &intent)?;
        if let Err(error) = config_file::atomic_write(&machine, Some(&before), &after) {
            // A directory sync can fail *after* rename. Only undo the intent
            // if the old machine is still there, otherwise keep it recoverable.
            if expected.verify().is_ok() {
                let _ = config_file::atomic_write(path, Some(&intent), &original);
            }
            return Err(error);
        }
        config_file::atomic_write(path, Some(&intent), &committed)
    }

    pub fn remove(&mut self, expected: &Entry) -> io::Result<Entry> {
        let i = self.position(expected)?;
        Ok(self.entries.remove(i))
    }

    fn insert(&mut self, entry: Entry) -> io::Result<()> {
        if self.entries.len() >= MAX_MACHINES {
            return Err(invalid("The machine list is full."));
        }
        if self
            .entries
            .iter()
            .any(|e| e.spec.id == entry.spec.id || e.seal == entry.seal || e.bundle == entry.bundle)
        {
            return Err(invalid("This virtual machine is already registered."));
        }
        if self
            .entries
            .iter()
            .any(|e| e.spec.name.to_lowercase() == entry.spec.name.to_lowercase())
        {
            return Err(invalid("A machine with this name is already registered."));
        }
        self.entries.push(entry);
        Ok(())
    }

    pub fn register(&mut self, path: &Path, previous: Option<&Entry>) -> io::Result<()> {
        let (mut found, _) = Entry::read(path, false)?;
        let _lease = found.lock()?;
        if let Some(old) = previous {
            if old.pending_resources.is_some() || old.seal != found.seal || old.spec != found.spec {
                return Err(invalid("This is not the original virtual machine."));
            }
            if old.bundle != found.bundle && old.bundle.try_exists()? && old.verify().is_ok() {
                return Err(invalid(
                    "The original machine is still in its registered location.",
                ));
            }
            if let Some([directory, disk]) = old.owned_inodes {
                if found.bundle.metadata()?.ino() == directory
                    && found.bundle.join("Disk.raw").metadata()?.ino() == disk
                {
                    found.owned_inodes = old.owned_inodes;
                }
            }
            found.offline = old.offline;
            self.remove(old)?;
        }
        self.insert(found)
    }
}

// Only roll back our own newly-created, private folder, never recurse into
// other files or guess a recovery location on an unavailable volume.
struct Pending {
    path: PathBuf,
    directory: File,
    created: [Option<u64>; 4],
    saved: bool,
}
impl Pending {
    fn create(&mut self, index: usize) -> io::Result<File> {
        let file = new_file(&self.path.join(FILES[index]))?;
        self.created[index] = Some(file.metadata()?.ino());
        Ok(file)
    }

    fn matches(&self, index: usize, device: u64) -> bool {
        fs::symlink_metadata(self.path.join(FILES[index])).is_ok_and(|m| {
            m.is_file()
                && m.nlink() == 1
                && m.dev() == device
                && Some(m.ino()) == self.created[index]
        })
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if self.saved || self.directory.try_lock().is_err() {
            return;
        }
        let Ok(dir) = self.directory.metadata() else {
            return;
        };
        if fs::symlink_metadata(&self.path)
            .is_ok_and(|m| m.is_dir() && m.ino() == dir.ino() && m.dev() == dir.dev())
        {
            for (i, name) in FILES.iter().enumerate() {
                if self.matches(i, dir.dev()) {
                    let _ = fs::remove_file(self.path.join(name));
                }
            }
            let _ = fs::remove_dir(&self.path);
        }
    }
}

pub(super) fn create(
    index: &Path,
    draft: Draft,
    limits: &super::worker::Limits,
    prepare: impl FnOnce(&Path, ProfileId) -> io::Result<[u64; 2]>,
) -> io::Result<Entry> {
    let folder = existing_folder(&draft.library)?;
    Library::load(index)?;
    let spec = Spec {
        version: 1,
        provider: draft.provider,
        translation: draft.translation,
        id: ProfileId::new()?,
        name: draft.name.trim().to_owned(),
        arch: draft.provider.guest_arch(&limits.arch).to_owned(),
        cpus: draft.cpus,
        memory_mib: draft.memory_mib,
        disk_gib: draft.disk_gib,
        installer: Some(draft.installer.clone()),
    };
    spec.check_host(limits)?;
    if draft.offline && (spec.provider != Provider::Linux || !limits.linux_offline) {
        return Err(invalid("This VM helper does not support offline Linux."));
    }
    installer(&draft.installer, spec.provider)?;
    check_space(
        crate::diagnostics::filesystem_available_bytes(&folder),
        spec.disk_gib * GIB,
    )?;
    let bundle = folder.join(format!("{}.cwvm", spec.id));
    fs::DirBuilder::new().mode(0o700).create(&bundle)?;
    let mut pending = Pending {
        directory: File::open(&bundle)?,
        path: bundle.clone(),
        created: [None; 4],
        saved: false,
    };
    let mut json = pending.create(0)?;
    json.write_all(&serde_json::to_vec_pretty(&spec).map_err(invalid)?)?;
    json.sync_all()?;
    let disk = pending.create(3)?;
    disk.set_len(spec.disk_gib * GIB)?;
    disk.sync_all()?;
    let [identity, efi] = prepare(&bundle, spec.id)?;
    pending.created[1] = Some(identity);
    pending.created[2] = Some(efi);
    let dir = pending.directory.metadata()?;
    let (mut entry, _) = Entry::read(&bundle, true)?;
    entry.offline = draft.offline;
    if entry.spec != spec
        || entry.owned_inodes != Some([dir.ino(), disk.metadata()?.ino()])
        || !(0..FILES.len()).all(|i| pending.matches(i, dir.dev()))
    {
        return Err(invalid("Virtual machine files changed during setup."));
    }
    pending.directory.sync_all()?;
    let result = Library::edit(index, |catalog| {
        catalog.folder = Some(folder);
        catalog.insert(entry.clone())
    });
    // A parent-directory sync error can occur after the rename committed.
    // Never delete a registered machine, even on an ambiguous I/O failure.
    pending.saved =
        result.is_ok() || !Library::load(index).is_ok_and(|s| !s.entries.contains(&entry));
    result?;
    Ok(entry)
}

// FVPROV1 28743 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiMzhmMjFkOTA5ZGIyMTJkZDJiOTNlM2I4NDE0YjFhNDYzZDZmZGZkMDQzNGUzNjA0NDNhMDNmOGZkMmMyYTdkMSIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2Uvc3JjL21hY2hpbmVzL2xpYnJhcnkucnMifSwic2lnbmF0dXJlcyI6W3sia2V5X2lkIjoiOTllYTYzZWZjY2ZkMGZkYmQ2OGUxNmVkOGYwM2QzMzdmMTVlYzJlNGE2YTNkNjRlMTFkNzE0ZWExZTU0MjUzMyIsInB1YmxpY19rZXlfaGV4IjoiYWRiM2UxN2NkMTJmOTU2ZDAwNzBlMTY2M2Y1MzE1MzdmY2VkZjczMDhkMDE2NThmZWE0NTZmZWVhOGY3ZmJjNSIsInNpZ25hdHVyZV9oZXgiOiI5MGI4ZWVkZTk3ZDc2MmIxOWY3MjFhY2JjYmRhNmFhMjJkMWFmYzcxMGI1YmJmNWYwMzY3M2Q1MTAxMDZlZTkxYWE4Zjg3NDdlMzY3ZGVjZGVjNmI2ZGZhMGU5NTUwNmM5ODFkZGE3MTI4YjI2MDI1NjU0NWE4YmNjNjQ0ZjIwNiJ9XX1d FVPROV1-END
