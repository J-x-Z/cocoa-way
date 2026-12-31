//! Read-only discovery for the app, CLI and MCP. Never walk volumes or search PATH.
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const LIMIT: u64 = 4096;
const BAD: &str = "Invalid app runtime selection. Choose the folder again or reset it.";

pub(crate) fn setting() -> io::Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(".config/cocoa-way/app-library.json"))
        .ok_or_else(|| io::Error::other(BAD))
}

pub(crate) fn read_at(path: &Path) -> io::Result<Option<PathBuf>> {
    let f = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)
    {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        f => f?,
    };
    let m = f.metadata()?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != unsafe { libc::geteuid() }
        || m.mode() & 0o7777 != 0o600
        || m.len() > LIMIT
    {
        return Err(io::Error::other(BAD));
    }
    let mut data = Vec::new();
    f.take(LIMIT + 1).read_to_end(&mut data)?;
    let selection: Option<PathBuf> =
        serde_json::from_slice(&data).map_err(|_| io::Error::other(BAD))?;
    if data.len() as u64 > LIMIT || selection.as_ref().is_some_and(|p| !valid_path(p)) {
        return Err(io::Error::other(BAD));
    }
    Ok(selection)
}

// HOME may point at a disposable settings directory. Resolve the account's
// actual home once, independently of a caller's settings or launch environment.
fn account_home() -> Option<&'static Path> {
    static HOME: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    HOME.get_or_init(|| {
        use std::os::unix::ffi::OsStrExt;
        let mut buf = [0_u8; 16384];
        let mut entry = std::mem::MaybeUninit::<libc::passwd>::uninit();
        let mut found = std::ptr::null_mut();
        // SAFETY: getpwuid_r writes to entry and buf. Copy the path before
        // either goes out of scope; failure disables only the home location.
        unsafe {
            if libc::getpwuid_r(
                libc::geteuid(),
                entry.as_mut_ptr(),
                buf.as_mut_ptr().cast(),
                buf.len(),
                &mut found,
            ) != 0
                || found.is_null()
                || (*found).pw_dir.is_null()
            {
                return None;
            }
            let name = std::ffi::CStr::from_ptr((*found).pw_dir);
            let home = PathBuf::from(std::ffi::OsStr::from_bytes(name.to_bytes()));
            (home.parent() == Some(Path::new("/Users"))).then_some(home)
        }
    })
    .as_deref()
}

pub(crate) fn valid_path(path: &Path) -> bool {
    (path.starts_with("/Volumes")
        || (path.starts_with("/Users")
            && account_home().is_some_and(|home| path.starts_with(home))))
        && path.components().count() > 3
        && path
            .components()
            .all(|c| !matches!(c, std::path::Component::ParentDir))
        && path
            .to_str()
            .is_some_and(|s| !s.contains([':', '\0']) && !s.chars().any(char::is_control))
}

pub(crate) fn checked(path: &Path) -> Option<PathBuf> {
    let m = fs::symlink_metadata(path).ok()?;
    (valid_path(path)
        && m.is_dir()
        && m.uid() == unsafe { libc::geteuid() }
        && m.mode() & 0o7022 == 0
        && fs::canonicalize(path).ok()? == path)
        .then(|| path.to_owned())
}

pub(crate) fn paired_dir() -> Option<&'static str> {
    use super::AppRoute;
    [AppRoute::Session, AppRoute::Wow64, AppRoute::X86]
        .into_iter()
        .any(AppRoute::portable)
        .then_some("Cocoa-Way Runtime")
}

fn sibling(bin: &Path, bound: Option<&str>) -> Option<PathBuf> {
    if bin.file_name()? != "MacOS" {
        return None;
    }
    let contents = bin.parent()?;
    let app = contents.parent()?;
    if contents.file_name()? != "Contents" || app.extension()? != "app" {
        return None;
    }
    let path = app.parent()?.join(bound?);
    valid_path(&path).then_some(path)
}

/// Only an explicitly paired, locally stored preview can suggest this
/// sibling. This is a build identity, not an assertion about file contents.
pub(crate) fn windows_tools() -> Option<(PathBuf, &'static str)> {
    let pin = super::WINDOWS_TOOLS?;
    let exe = std::env::current_exe().ok()?;
    let path = sibling(exe.parent()?, Some("Cocoa-Way Windows ARM64 Tools.iso"))?;
    Some((path, pin))
}

fn resolve(selection: Option<PathBuf>, bin: &Path, bound: Option<&str>) -> Option<PathBuf> {
    if let Some(folder) = selection {
        return checked(&folder);
    }
    // Only builds with a paired manifest inspect this one adjacent location.
    // A detached or replaced selection must never activate a different kit.
    if let Some(folder) = sibling(bin, bound) {
        match fs::symlink_metadata(&folder) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(_) => return None,
            Ok(_) => return checked(&folder),
        }
    }
    Some(bin.to_owned())
}

pub(crate) struct Selection {
    pub root: Option<PathBuf>,
    pub selected: bool,
}

// Older portable kits have the same manifest schema but no save device.
// This is a preflight only: the guest must also return a fresh, valid export.
#[allow(dead_code)] // MCP uses only the read-only Entries scan, never this launch recheck.
pub(crate) fn local_saves_available(root: &Path, dx12: bool, x86: bool) -> bool {
    use super::AppRoute;
    let route = if x86 {
        AppRoute::X86
    } else {
        AppRoute::Session
    };
    route.portable()
        && route
            .checked_runner(root, dx12)
            .is_some_and(|(runner, manifest)| supports_saves(&runner, &manifest))
}

fn supports_saves(runner: &Path, manifest: &[u8]) -> bool {
    // checked_runner has already verified the pinned manifest, controller,
    // file modes and ownership. Leave full file digests to the launch lease.
    let Some(ready) = runner.parent().and_then(Path::parent) else {
        return false;
    };
    let Some(generation) = ready.parent().and_then(Path::parent) else {
        return false;
    };
    let Ok(doc) = serde_json::from_slice::<serde_json::Value>(manifest) else {
        return false;
    };
    if doc["id"] != "local-app"
        || doc["variant"] != "LocalSession-v1"
        || doc["profile"] != "interactive"
        || !doc["catalog"].is_null()
        || doc["save_exchange"] != "CWI1/CWO1"
    {
        return false;
    }
    [
        ("runtime/g2-host", generation.join("assets/runtime/g2-host")),
        (
            "runtime/guest-inputs/Ready/payload.py",
            ready.join("addons/payload.py"),
        ),
        (
            "runtime/guest-inputs/Ready/umu.sh",
            ready.join("addons/umu.sh"),
        ),
    ]
    .into_iter()
    .all(|(key, path)| {
        let entry = &doc["entries"][key];
        entry["sha256"].as_str().is_some_and(|s| s.len() == 64)
            && fs::symlink_metadata(path)
                .is_ok_and(|m| m.is_file() && m.len() != 0 && entry["bytes"] == m.len())
    })
}

/// Read once for each discovery pass. A lost or malformed selection cannot
/// silently activate the adjacent kit; launch still resolves under its lock.
pub(crate) fn selection() -> Selection {
    let Ok(choice) = setting().and_then(|path| read_at(&path)) else {
        return Selection {
            root: None,
            selected: true,
        };
    };
    let selected = choice.is_some();
    let root = std::env::current_exe()
        .ok()
        .and_then(|exe| resolve(choice, exe.parent()?, paired_dir()));
    Selection { root, selected }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Entries {
    /// DX11, DX12 in that order for both x64 routes.
    pub preview: [bool; 2],
    pub session: [bool; 2],
    /// Standalone x64 DX11, x64 DX12, x86 DX11. Not a saved preference.
    pub save_slots: [bool; 3],
    pub dx12_opaque_root: bool,
    pub x86: bool,
    pub heaven: bool,
}

// Only the portable DX12 session passes its already-pinned manifest here.
// The controller still verifies the complete payload under its launch lease.
fn supports_opaque_root(runner: &Path, manifest: &[u8]) -> bool {
    let Ok(doc) = serde_json::from_slice::<serde_json::Value>(manifest) else {
        return false;
    };
    let Some(ready) = runner.parent().and_then(Path::parent) else {
        return false;
    };
    doc["id"] == "local-app"
        && doc["variant"] == "LocalSession-v1"
        && doc["profile"] == "interactive"
        && doc["arch"] == "windows-x86_64"
        && doc["api"] == "dx12"
        && doc["dxvk"] == "v2.6-cwcomp1"
        && ["dxgi64.dll", "dcomp.dll"].into_iter().all(|name| {
            let key = format!("runtime/guest-inputs/Ready/{name}");
            doc["addons"][&key] == name
                && super::addon_size(&ready.join("addons").join(name))
                    .is_some_and(|size| doc["entries"][&key]["bytes"] == size)
        })
}

impl Entries {
    pub fn scan(root: Option<&Path>) -> Self {
        use super::AppRoute;
        let Some(root) = root else {
            return Self::default();
        };
        let dx11 = AppRoute::Session.checked_runner(root, false);
        let dx12 = AppRoute::Session.checked_runner(root, true);
        let x86 = AppRoute::X86.checked_runner(root, false);
        let save_slots = [
            (AppRoute::Session, &dx11),
            (AppRoute::Session, &dx12),
            (AppRoute::X86, &x86),
        ]
        .map(|(route, checked)| {
            route.portable()
                && checked
                    .as_ref()
                    .is_some_and(|(runner, manifest)| supports_saves(runner, manifest))
        });
        Self {
            preview: [false, true].map(|api| AppRoute::Preview.runner(root, api).is_some()),
            session: [dx11.is_some(), dx12.is_some()],
            save_slots,
            dx12_opaque_root: AppRoute::Session.portable()
                && dx12.is_some_and(|(runner, manifest)| supports_opaque_root(&runner, &manifest)),
            x86: x86.is_some(),
            heaven: AppRoute::Wow64.runner(root, false).is_some(),
        }
    }

    pub fn any(self) -> bool {
        self.heaven || self.x86 || self.preview.contains(&true) || self.session.contains(&true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn local_save_capability_requires_paired_guest_and_host() {
        use sha2::{Digest, Sha256};
        use std::io::Write;
        let dir =
            tempfile::tempdir_in(Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp")).unwrap();
        let ready = dir.path().join("dx11/FTEReady");
        let runner = ready.join("kit/cw-fte");
        let host = dir.path().join("assets/runtime/g2-host");
        let fixture = |path: &Path, bytes: &[u8], mode| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(mode)
                .open(path)
                .unwrap();
            file.write_all(bytes).unwrap();
            serde_json::json!({"bytes":bytes.len(), "sha256":format!("{:x}", Sha256::digest(bytes))})
        };
        let mut doc = serde_json::json!({
            "id":"local-app", "variant":"LocalSession-v1", "profile":"interactive",
            "entries":{
                "runtime/guest-inputs/Ready/payload.py": fixture(&ready.join("addons/payload.py"), b"CWI1", 0o400),
                "runtime/guest-inputs/Ready/umu.sh": fixture(&ready.join("addons/umu.sh"), b"cw.saves=v1", 0o400),
                "runtime/g2-host": fixture(&host, b"old", 0o500)
            }
        });
        let supported =
            |doc: &serde_json::Value| supports_saves(&runner, &serde_json::to_vec(doc).unwrap());
        assert!(!supported(&doc));
        doc["save_exchange"] = "CWI1/CWO1".into();
        fs::remove_file(&host).unwrap();
        assert!(!supported(&doc));
        doc["entries"]["runtime/g2-host"] = fixture(&host, b"--local-saves-v1", 0o500);
        assert!(supported(&doc));
        doc["entries"]["runtime/g2-host"]["bytes"] = 4.into();
        assert!(!supported(&doc));
        doc["entries"]["runtime/g2-host"]["bytes"] = 16.into();
        assert!(supported(&doc));
        doc["catalog"] = "heaven-4.0".into();
        assert!(!supported(&doc));
        doc["catalog"] = serde_json::Value::Null;
        doc["entries"]["runtime/guest-inputs/Ready/umu.sh"]["sha256"] = "bad".into();
        assert!(!supported(&doc));
        assert_eq!(Entries::scan(None).save_slots, [false; 3]);
    }

    #[test]
    fn dx12_opaque_root_requires_the_session_marker_and_both_addons() {
        use serde_json::json;
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
        fs::create_dir_all(&scratch).unwrap();
        let dir = tempfile::tempdir_in(scratch).unwrap();
        let runner = dir.path().join("kit/cw-fte");
        let addons = dir.path().join("addons");
        fs::create_dir(&addons).unwrap();
        let mut doc = json!({
            "id":"local-app", "variant":"LocalSession-v1", "profile":"interactive",
            "arch":"windows-x86_64", "api":"dx12", "dxvk":"v2.6-cwcomp1",
            "entries":{}, "addons":{}
        });
        for name in ["dxgi64.dll", "dcomp.dll"] {
            let key = format!("runtime/guest-inputs/Ready/{name}");
            doc["addons"][&key] = json!(name);
            doc["entries"][&key] = json!({"bytes":1});
            let file = addons.join(name);
            fs::write(&file, b"x").unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o400)).unwrap();
        }
        let supports =
            |doc: &serde_json::Value| supports_opaque_root(&runner, doc.to_string().as_bytes());
        assert!(supports(&doc));
        for (key, value) in [
            ("dxvk", "2.6.0"),
            ("dxvk", "v2.6-cwcomp2"),
            ("api", "dx11"),
            ("profile", "preview"),
            ("arch", "windows-x86"),
        ] {
            let mut other = doc.clone();
            other[key] = json!(value);
            assert!(!supports(&other));
        }
        assert!(!supports_opaque_root(&runner, b"{"));
        fs::remove_file(addons.join("dcomp.dll")).unwrap();
        assert!(!supports(&doc));
        symlink("dxgi64.dll", addons.join("dcomp.dll")).unwrap();
        assert!(!supports(&doc));
    }

    #[test]
    fn default_preview_only_checks_one_bound_local_sibling() {
        let name = Some("Cocoa-Way Runtime");
        let bin = Path::new("/Volumes/A/Preview/Cocoa-Way.app/Contents/MacOS");
        assert_eq!(
            sibling(bin, name).as_deref(),
            Some(Path::new("/Volumes/A/Preview/Cocoa-Way Runtime"))
        );
        assert!(sibling(bin, None).is_none());
        if let Some(home) = account_home() {
            let install = home.join("Applications/Cocoa-Way 3.0 Developer Preview");
            let local = install.join("Cocoa-Way.app/Contents/MacOS");
            assert_eq!(
                sibling(&local, name),
                Some(install.join("Cocoa-Way Runtime"))
            );
            assert!(!valid_path(&home.join("../Shared/Cocoa-Way Runtime")));
            assert!(!valid_path(
                &home.with_extension("other").join("Preview/Runtime")
            ));
        }
        assert!(!valid_path(Path::new("/Users/Shared/Preview/Runtime")));
        assert!(
            sibling(
                Path::new("/Applications/Cocoa-Way.app/Contents/MacOS"),
                name
            )
            .is_none()
        );
        assert!(sibling(Path::new("/Volumes/A/Preview/bin"), name).is_none());
        assert!(sibling(Path::new("/Volumes/A/Preview/foo/Contents/MacOS"), name).is_none());
        assert_eq!(resolve(None, bin, None).as_deref(), Some(bin));
        assert!(resolve(Some(PathBuf::from("/missing")), bin, name).is_none());
    }

    #[test]
    fn missing_is_default_but_invalid_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("selection");
        assert_eq!(read_at(&p).unwrap(), None);
        fs::write(&p, b"null").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(read_at(&p).unwrap(), None);
        for value in [
            "",
            "{}",
            "\"../kit\"",
            "\"/Volumes/drive/../kit\"",
            "\"/usr/bin\"",
        ] {
            fs::write(&p, value).unwrap();
            assert!(read_at(&p).is_err());
        }
        let root = Path::new("/Volumes/External volume/Kit");
        fs::write(&p, serde_json::to_vec(root).unwrap()).unwrap();
        assert_eq!(read_at(&p).unwrap().as_deref(), Some(root));
        let alias = dir.path().join("alias");
        symlink(&p, &alias).unwrap();
        assert!(read_at(&alias).is_err());
        fs::set_permissions(&p, fs::Permissions::from_mode(0o666)).unwrap();
        assert!(read_at(&p).is_err());
        fs::set_permissions(&p, fs::Permissions::from_mode(0o600)).unwrap();
        fs::write(&p, " ".repeat(LIMIT as usize) + "null").unwrap();
        assert!(read_at(&p).is_err());
    }
}

// FVPROV1 17526 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiNWFiNGMxZmE5MzlhZjcxZWJhMjUzZDNiNTZhNDg4YzIyOTZlYzVlYzdmNjI0MzFmOGU1NDE3ZjFmNTY3ZWUwMSIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2Uvc3JjL2dhbWVfcHJldmlldy9saWJyYXJ5LnJzIn0sInNpZ25hdHVyZXMiOlt7ImtleV9pZCI6Ijk5ZWE2M2VmY2NmZDBmZGJkNjhlMTZlZDhmMDNkMzM3ZjE1ZWMyZTRhNmEzZDY0ZTExZDcxNGVhMWU1NDI1MzMiLCJwdWJsaWNfa2V5X2hleCI6ImFkYjNlMTdjZDEyZjk1NmQwMDcwZTE2NjNmNTMxNTM3ZmNlZGY3MzA4ZDAxNjU4ZmVhNDU2ZmVlYThmN2ZiYzUiLCJzaWduYXR1cmVfaGV4IjoiMDEzMDVjMmIwZWQwODBjNzEyMDFiZmFlYWU5NWVlNTlmMTlhMDEwMjE1YWY0MDQxZjc3OTUzNWQ3NjU4OWIxYTIzMWZjNjcwMGY5MTIzYWRmNzRiNWE3ZDNhOTkzMGE5ZmQzZWM5MmNiMzNiZWJiZDA4MTZmZGE4NWQzNmJlMGYifV19XQ== FVPROV1-END
