//! Local owner operations. No writes or launches are linked into MCP.
use super::{PreviewLease, local_app};
use crate::{config_file, game_preview};
use game_preview::library;
use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const INVALID: &str = "Choose a compatible Cocoa-Way app runtime folder on local APFS storage.";
const OFFLINE: &str = "The selected app runtime is offline or invalid. Reconnect it, select another folder or reset it.";

pub(crate) fn select(folder: Option<&Path>) -> io::Result<()> {
    let path = library::setting()?;
    let _guard = config_file::ConfigLock::acquire(&path)?;
    let selected = if let Some(folder) = folder {
        let root = std::path::absolute(folder)?;
        let root = library::checked(&root)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, INVALID))?;
        let _idle = PreviewLease::acquire(&root)?;
        local_app::storage(&root, 0)?;
        if !library::Entries::scan(Some(&root)).any() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, INVALID));
        }
        Some(root)
    } else {
        None
    };
    save(&path, selected.as_deref())
}

fn save(path: &Path, selected: Option<&Path>) -> io::Result<()> {
    let original = config_file::read(path)?;
    if original.is_some() {
        let m = fs::symlink_metadata(path)?;
        if !m.is_file()
            || m.nlink() != 1
            || m.uid() != unsafe { libc::geteuid() }
            || m.mode() & 0o7777 != 0o600
        {
            return Err(io::Error::other("Unsafe app runtime settings file."));
        }
    } else if selected.is_none() {
        return Ok(());
    }
    let encoded = serde_json::to_string(&selected).map_err(|_| io::Error::other(INVALID))?;
    if encoded.len() > 4096 {
        return Err(io::Error::other(INVALID));
    }
    config_file::atomic_write(path, original.as_deref(), &encoded)
}

// The installation and the runtime can reside on different volumes. Keep
// the original root for receipt verification even if the on-disk preference changes.
pub(super) struct Lease {
    pub(super) root: LeasedRoot,
    _settings: config_file::ConfigLock,
    _runtime: Option<PreviewLease>,
}

// A pending export is owned by the same library lease as its receipt.
// Dropping the session without validating the receipt never publishes it.
pub(super) struct LeasedRoot {
    pub(super) path: PathBuf,
    pub(super) saves: Option<local_app::saves::Transfer>,
}

impl Lease {
    pub(super) fn acquire(bin: &Path) -> io::Result<Self> {
        let _settings = config_file::ConfigLock::acquire(&library::setting()?)?;
        let root = library::selection()
            .root
            .ok_or_else(|| io::Error::other(OFFLINE))?;
        let _runtime = (root != bin)
            .then(|| PreviewLease::acquire(&root))
            .transpose()?;
        Ok(Self {
            root: LeasedRoot {
                path: root,
                saves: None,
            },
            _settings,
            _runtime,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_are_atomic_and_reset_does_not_touch_the_library() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("app-library.json");
        save(&config, None).unwrap();
        assert!(!config.exists());
        let root = Path::new("/Volumes/Example/Games library");
        save(&config, Some(root)).unwrap();
        assert_eq!(library::read_at(&config).unwrap().as_deref(), Some(root));
        save(&config, None).unwrap();
        assert_eq!(library::read_at(&config).unwrap(), None);
        fs::hard_link(&config, dir.path().join("other")).unwrap();
        assert!(save(&config, Some(root)).is_err());
        assert_eq!(fs::read_to_string(&config).unwrap(), "null");
    }
}
