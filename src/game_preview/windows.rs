//! Optional Windows preview in a prepared local developer checkout.
//! Never run a helper, enumerate disks or import a guest during discovery.
use super::{
    Digest, MetadataExt, OpenOptions, OpenOptionsExt, Path, PathBuf, Read, Sha256, fs, pinned,
};

pub(crate) const PYTHON: &str = "/opt/homebrew/bin/python3";
const INDEX: &str = "147598c99d5d7685e820e53c49c1d25bb356aaa7e668f2e58e9b7d6dc0881029";

const KIT: &[(&str, u64, &str)] = &[
    (
        "launch.py",
        8816,
        "6047ef4724a75e46406c87d51acd3ee06ef7854d507fac906aa12d1fa5fd0c4a",
    ),
    (
        "base.py",
        11236,
        "0d2f5b4d263b651134498a6d3333db82cf1b42f9c1234de092ebdac938473e0b",
    ),
    (
        "bundle.py",
        5505,
        "3a7d3556da600e224b8465b85213f20e5fbabe409c9c7a405ada0dbf7350772e",
    ),
    (
        "frozen.py",
        6118,
        "c1c86a8312a7bf8e8775827314a1272a19a6ab7df0b54fb693381af257e4511e",
    ),
    (
        "control.py",
        6235,
        "097d1ad0fc00f9479ddde10a542c689209822ab0272c41f66a6128c13939bbe1",
    ),
    (
        "lease.py",
        6353,
        "1653ba541e29e309bf50fe504839bb11d5065db8a15a0395338ee4aacb955352",
    ),
];

pub(crate) fn dir_ok(path: &Path, mode: Option<u32>) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| {
        m.is_dir()
            && m.uid() == unsafe { libc::geteuid() }
            && m.mode() & 0o7022 == 0
            && mode.is_none_or(|want| m.mode() & 0o777 == want)
    })
}

fn manifest(path: &Path) -> Option<String> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let m = file.metadata().ok()?;
    if !m.is_file()
        || m.mode() & 0o7777 != 0o400
        || m.nlink() != 1
        || m.uid() != unsafe { libc::geteuid() }
        || m.len() > 65536
    {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(65537).read_to_end(&mut bytes).ok()?;
    let info: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    (bytes.len() as u64 == m.len()
        && info["schema"] == "cw.v7.kit.base.1"
        && info["bundle"] == INDEX
        && (59..=999999).contains(&info["origin"]["run"].as_u64()?))
    .then(|| format!("{:x}", Sha256::digest(bytes)))
}

pub(crate) fn entry() -> Option<(PathBuf, String)> {
    if !cfg!(all(
        debug_assertions,
        target_arch = "aarch64",
        target_os = "macos"
    )) {
        return None;
    }
    locate(&std::env::current_exe().ok()?)
}

pub(crate) const SCANOUT_SHA: &str =
    "3599f7624f024f76fe422ce8aee5b46c207662703438a85278b0dd557cd462a2";
const DIRECT: &[(&str, u64, &str, bool)] = &[
    (
        "r9desk/target/window-v2/launch.py",
        10035,
        SCANOUT_SHA,
        false,
    ),
    (
        "r9console/next/target/kit-f4edd163632ddf54/WindowsConsole",
        417616,
        "e05547431c7eec5d7d67a74a8849936964211b279977c74e2baf28ea678c120e",
        true,
    ),
    (
        "r9console/next/target/kit-f4edd163632ddf54/offline.json",
        9516,
        "f4edd163632ddf54c3d0bdc560aa0c3ee665a3598889909a6a0d3edb9b0fe47c",
        false,
    ),
    (
        "r9input/target/hvf-wlb710b1/helper.json",
        10356,
        "e6197645b3df65b049ec49e68ab3fdc6126b6204ca71cbd5e47220b14778be2a",
        false,
    ),
];

/// The console and helper identify the direct kit independently of the Q2 preview.
/// Disk, VM, and worker checks are deferred to the explicitly launched supervisor.
pub(crate) fn scanout() -> Option<PathBuf> {
    if !cfg!(all(
        debug_assertions,
        target_arch = "aarch64",
        target_os = "macos"
    )) {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let root = transport(&exe)?;
    let folder = root.join(DIRECT[0].0).parent()?.to_owned();
    if !dir_ok(&root, None)
        || !dir_ok(&folder, None)
        || folder.join("__pycache__").try_exists().ok()?
        || fs::metadata(&folder).ok()?.dev() == fs::metadata("/").ok()?.dev()
        || !Path::new(PYTHON).is_file()
    {
        return None;
    }
    for &(leaf, size, hash, executable) in DIRECT {
        let path = root.join(leaf);
        if fs::canonicalize(&path).ok()? != path || !pinned(&path, size, hash, executable) {
            return None;
        }
    }
    Some(root.join(DIRECT[0].0))
}

// The entry and private binding are pinned independently. The same pins
// are checked on discovery and after confirmation; never fall back to V7.
const READY_LAUNCH: (u64, &str) = (
    5369,
    "85042a464e5d1ba4892d9862ebef68480a05175a4b8fe853bf2a1de37b3503cb",
);
pub(crate) const READY_BINDING: &str =
    "811bf611b8507456c694f2273f1527b558f0dadbed51ea2ac661929d792547b1";

pub(crate) fn ready() -> Option<PathBuf> {
    if !cfg!(all(
        debug_assertions,
        target_arch = "aarch64",
        target_os = "macos"
    )) {
        return None;
    }
    let folder = transport(&std::env::current_exe().ok()?)?.join("v11c-window");
    if fs::metadata(&folder).ok()?.dev() == fs::metadata("/").ok()?.dev()
        || !Path::new(PYTHON).is_file()
    {
        return None;
    }
    ready_at(&folder, READY_LAUNCH, READY_BINDING)
}

fn ready_at(folder: &Path, launch: (u64, &str), binding: &str) -> Option<PathBuf> {
    let target = folder.join("target");
    let entry = folder.join("launch.py");
    let manifest = target.join("binding.json");
    if fs::canonicalize(folder).ok()? != folder
        || !dir_ok(folder, Some(0o700))
        || !dir_ok(&target, Some(0o700))
        || folder.join("__pycache__").try_exists().ok()?
        || !pinned(&entry, launch.0, launch.1, false)
    {
        return None;
    }
    let m = fs::symlink_metadata(&manifest).ok()?;
    (m.mode() & 0o7777 == 0o400
        && (1..=65536).contains(&m.len())
        && pinned(&manifest, m.len(), binding, false))
    .then_some(entry)
}

fn transport(exe: &Path) -> Option<PathBuf> {
    let bin = exe.parent()?;
    let target = bin.parent()?;
    if bin.file_name()? != "debug" || target.file_name()? != "target" {
        return None;
    }
    Some(
        target
            .parent()?
            .join("experiments/windows-graphics/vgpu-core/win-transport"),
    )
}

fn locate(exe: &Path) -> Option<(PathBuf, String)> {
    let root = transport(exe)?.join("v7");
    let kit = root.join("kit");
    let out = kit.join("target");
    let base = out.join("base");
    if !dir_ok(&root, None)
        || fs::canonicalize(&kit).ok()? != kit
        || !dir_ok(&kit, None)
        || !dir_ok(&out, Some(0o700))
        || !dir_ok(&base, Some(0o500))
        || !dir_ok(&out.join("runs"), Some(0o700))
        || !dir_ok(&base.join("tpm"), Some(0o500))
        || fs::metadata(&base).ok()?.dev() == fs::metadata("/").ok()?.dev()
        || kit.join("__pycache__").try_exists().ok()?
        || !Path::new(PYTHON).is_file()
        || !KIT
            .iter()
            .all(|&(name, size, sha)| pinned(&kit.join(name), size, sha, false))
    {
        return None;
    }
    // Check presence only. The owner locks and authenticates its private
    // base, frozen toolchain, game media and renderer again before cloning.
    for name in [
        "system.raw",
        "code.fd",
        "vars.fd",
        ".lock",
        "tpm/tpm2-00.permall",
    ] {
        let m = fs::symlink_metadata(base.join(name)).ok()?;
        if !m.is_file()
            || m.mode() & 0o7777 != 0o400
            || m.nlink() != 1
            || m.uid() != unsafe { libc::geteuid() }
            || (name != ".lock" && m.len() == 0)
        {
            return None;
        }
    }
    Some((kit.join("launch.py"), manifest(&out.join("base.json"))?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn no_search_in_a_packaged_or_incomplete_install() {
        let tmp = tempfile::tempdir().unwrap();
        for exe in [
            "MacOS/cocoa-way",
            "target/debug/cocoa-way",
            "target/release/cocoa-wayctl",
        ] {
            assert!(locate(&tmp.path().join(exe)).is_none());
        }
    }

    #[test]
    fn prewarm_discovery_needs_both_pins_and_never_falls_back() {
        let tmp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        let target = root.join("target");
        fs::create_dir(&target).unwrap();
        for folder in [&root, &target] {
            fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let entry = root.join("launch.py");
        let binding = target.join("binding.json");
        let pin = format!("{:x}", Sha256::digest(b"pass"));
        let data = format!("{:x}", Sha256::digest(b"fixture"));
        let check = || ready_at(&root, (4, &pin), &data);
        fs::write(&entry, b"pass").unwrap();
        assert!(check().is_none());
        fs::write(&binding, b"fixture").unwrap();
        fs::set_permissions(&binding, fs::Permissions::from_mode(0o400)).unwrap();
        assert_eq!(check(), Some(entry.clone()));
        assert!(ready_at(&root, (4, &data), &data).is_none());
        assert!(ready_at(&root, (4, &pin), &pin).is_none());
        fs::set_permissions(&binding, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(check().is_none());
        fs::set_permissions(&binding, fs::Permissions::from_mode(0o400)).unwrap();
        fs::create_dir(root.join("__pycache__")).unwrap();
        assert!(check().is_none());
    }

    #[test]
    fn binding_is_local_read_only_and_not_a_link() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("base.json");
        let bytes = serde_json::to_vec(&serde_json::json!({
            "schema":"cw.v7.kit.base.1","bundle":INDEX,"origin":{"run":60}
        }))
        .unwrap();
        fs::write(&path, &bytes).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(manifest(&path).is_none());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
        assert_eq!(
            manifest(&path),
            Some(format!("{:x}", Sha256::digest(bytes)))
        );
        let other = tmp.path().join("other");
        symlink(&path, &other).unwrap();
        assert!(manifest(&other).is_none());
        fs::hard_link(&path, tmp.path().join("hard")).unwrap();
        assert!(manifest(&path).is_none());
    }
}
