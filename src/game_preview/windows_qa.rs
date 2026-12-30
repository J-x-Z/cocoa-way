//! Passive CLI/MCP discovery only. GUI builds do not inspect the optional TTY tool.
use crate::game_preview::{
    pinned,
    windows::{dir_ok, entry},
};
use std::fs;
use std::path::{Path, PathBuf};

const PILOT: &[(&str, u64, &str)] = &[
    (
        "pilot.py",
        6415,
        "dee0406706816218378dd91785b79155d47052bc886d45231245a815d14c33bc",
    ),
    (
        "frame.py",
        3860,
        "42f1420d35b7766ad591dfa967aa584c0b480c776e2c6ddf426dce5a985bea15",
    ),
    (
        "owner.py",
        5119,
        "072029c01db69a51ebb08c51881e3814db1bdbf32cb0faf13b2842362a99348c",
    ),
];

pub(crate) fn pilot_path(launcher: &Path) -> Option<PathBuf> {
    let dir = launcher.parent()?.parent()?.join("pilot");
    if !dir_ok(&dir, None)
        || !dir_ok(&dir.join("target"), Some(0o700))
        || fs::canonicalize(&dir).ok()? != dir
        || dir.join("__pycache__").try_exists().ok()?
        || !PILOT
            .iter()
            .all(|&(name, size, sha)| pinned(&dir.join(name), size, sha, false))
    {
        return None;
    }
    Some(dir.join("pilot.py"))
}

#[derive(Clone, Copy, Default)]
pub(crate) struct WindowsKits {
    pub window: bool,
    pub ready_window: bool,
    pub owner_qa: bool,
    pub direct: bool,
}

impl WindowsKits {
    pub fn available() -> Self {
        let classic = entry();
        Self {
            window: classic.is_some(),
            ready_window: crate::game_preview::windows::ready().is_some(),
            owner_qa: classic.is_some_and(|(path, _)| pilot_path(&path).is_some()),
            direct: crate::game_preview::windows::scanout().is_some(),
        }
    }
}
