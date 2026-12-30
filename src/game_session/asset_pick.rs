//! Resolve only explicitly selected data subtrees. A directory is never mounted
//! or revisited as a directory by the packer: it receives a frozen file list.
use super::*;
use std::collections::BTreeMap;

const EMPTY: &str = "Choose a data subfolder with at least one visible file.";
const LIMIT: &str = "The selected Windows data folders contain too many entries.";

pub(crate) struct Selection {
    pub(crate) files: Vec<PathBuf>,
    stamps: BTreeMap<PathBuf, Metadata>,
}

impl Selection {
    pub(crate) fn matches(&self, path: &Path, current: &Metadata) -> bool {
        // Explicit single files are already checked by the picker and packer.
        self.stamps
            .get(path)
            .is_none_or(|old| unchanged(old, current))
    }
}

struct Walk {
    selection: Selection,
    device: u64,
    max: usize,
    remaining: usize,
}

impl Walk {
    fn visit(&mut self, dir: &File, path: &Path, active: &impl Fn() -> bool) -> io::Result<()> {
        let start = dir.metadata()?;
        require(start.dev() == self.device, BAD_PATH)?;
        for entry in rustix::fs::Dir::read_from(dir)? {
            if !active() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let entry = entry?;
            let name = entry.file_name();
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            self.remaining = self
                .remaining
                .checked_sub(1)
                .ok_or_else(|| io::Error::other(LIMIT))?;
            if name.to_bytes().starts_with(b".") {
                continue;
            }
            let child = path.join(OsStr::from_bytes(name.to_bytes()));
            require(child.to_str().is_some_and(valid_path), BAD_PATH)?;
            let stat = stat_at(dir, name)?;
            #[cfg(target_os = "macos")]
            if stat.st_flags & libc::UF_HIDDEN != 0 {
                continue;
            }
            match stat.st_mode & libc::S_IFMT {
                libc::S_IFDIR => {
                    let sub = open_at(dir, name, libc::O_RDONLY | libc::O_DIRECTORY)?;
                    require(same_id(&sub.metadata()?, &stat), CHANGED)?;
                    self.visit(&sub, &child, active)?;
                }
                libc::S_IFREG if stat.st_nlink == 1 && stat.st_mode & 0o111 == 0 => {
                    require(self.selection.files.len() < self.max, LIMIT)?;
                    let file = open_at(dir, name, libc::O_RDONLY)?;
                    let meta = file.metadata()?;
                    require(
                        same_id(&meta, &stat)
                            && meta.dev() == self.device
                            && meta.is_file()
                            && meta.nlink() == 1
                            && meta.mode() & 0o111 == 0,
                        CHANGED,
                    )?;
                    self.selection.stamps.insert(child.clone(), meta);
                    self.selection.files.push(child);
                }
                _ => return Err(io::Error::other(BAD_ASSET)),
            }
        }
        require(unchanged(&start, &dir.metadata()?), CHANGED)
    }
}

pub(crate) fn select(
    exe: &Path,
    files: Vec<PathBuf>,
    subdirs: &[PathBuf],
    cap: usize,
    active: impl Fn() -> bool,
) -> io::Result<Selection> {
    let max = cap.min(MAX_DATA_FILES);
    require(
        files.len() <= max && subdirs.len() <= max - files.len(),
        LIMIT,
    )?;
    let selection = Selection {
        files,
        stamps: BTreeMap::new(),
    };
    if subdirs.is_empty() {
        inventory(&selection.files, &[])?;
        return Ok(selection);
    }
    let root = directory(
        &File::open(".")?,
        exe.parent().ok_or_else(|| io::Error::other(BAD_PE))?,
    )?;
    local(&root)?;
    let mut walk = Walk {
        selection,
        device: root.metadata()?.dev(),
        max,
        // Bound even trees consisting entirely of empty or hidden names.
        remaining: (max + 1) * 4,
    };
    for path in subdirs {
        require(path.to_str().is_some_and(valid_path), BAD_PATH)?;
        let dir = directory(&root, path)?;
        let before = walk.selection.files.len();
        walk.visit(&dir, path, &active)?;
        require(before != walk.selection.files.len(), EMPTY)?;
    }
    // Check collisions across explicit files, subtrees and directory prefixes.
    inventory(&walk.selection.files, &[])?;
    walk.selection.files.sort_unstable();
    Ok(walk.selection)
}
