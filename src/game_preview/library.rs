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

pub(crate) fn valid_path(path: &Path) -> bool {
    path.starts_with("/Volumes")
        && path.components().count() > 3
        && path
            .components()
            .all(|c| !matches!(c, std::path::Component::ParentDir))
        && path
            .to_str()
            .is_some_and(|s| !s.contains([':', '\0']) && !s.chars().any(char::is_control))
}

pub(crate) fn selected() -> bool {
    !matches!(setting().and_then(|p| read_at(&p)), Ok(None))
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

pub(crate) fn root() -> Option<PathBuf> {
    // An unavailable user selection must not silently launch a different kit.
    match read_at(&setting().ok()?).ok()? {
        Some(folder) => checked(&folder),
        None => Some(std::env::current_exe().ok()?.parent()?.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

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
