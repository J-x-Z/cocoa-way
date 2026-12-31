//! Resolve only explicitly selected data subtrees. A directory is never mounted
//! or revisited as a directory by the packer: it receives a frozen file list.
use super::*;
use std::collections::BTreeMap;

const EMPTY: &str = "Choose a data subfolder with at least one visible file.";
const LIMIT: &str = "The selected Windows data folders contain too many entries.";

// Only the approval dialog consumes this detail. Keep it out of io::Error,
// Debug, and the regular select() result used by the CLI.
#[allow(dead_code)] // The CLI does not inspect the labels.
pub(crate) enum Issue {
    Empty,
    Limit,
    Name(String),
    Blocked(String),
    Conflict,
    Changed,
    Access,
}

impl Issue {
    fn label(path: &Path) -> String {
        if !path
            .components()
            .all(|p| matches!(p, std::path::Component::Normal(_)))
        {
            return "…".into();
        }
        let mut text = String::new();
        for &byte in path.as_os_str().as_bytes() {
            let escaped = std::ascii::escape_default(byte);
            if text.len() + escaped.len() > 120 {
                text.push('…');
                break;
            }
            text.extend(escaped.map(char::from));
        }
        text
    }

    pub(crate) fn blocked(path: &Path) -> Self {
        Self::Blocked(Self::label(path))
    }
}

#[allow(dead_code)] // The CLI takes only source, AppKit takes only issue.
pub(crate) struct Rejected {
    source: io::Error,
    pub(crate) issue: Issue,
}

impl From<io::Error> for Rejected {
    fn from(source: io::Error) -> Self {
        let issue = match source.to_string().as_str() {
            EMPTY => Issue::Empty,
            LIMIT => Issue::Limit,
            CHANGED => Issue::Changed,
            _ => Issue::Access,
        };
        Self { source, issue }
    }
}

fn name_issue(path: &Path) -> Issue {
    let blocked = path.to_str().is_some_and(|s| {
        s.split('/')
            .any(|part| !data_name(&part.to_ascii_lowercase()))
    });
    if blocked {
        Issue::blocked(path)
    } else {
        Issue::Name(Issue::label(path))
    }
}

fn check_name(path: &Path) -> Result<(), Rejected> {
    require(path.to_str().is_some_and(valid_path), BAD_PATH).map_err(|source| Rejected {
        source,
        issue: name_issue(path),
    })
}

fn check_inventory(files: &[PathBuf]) -> Result<(), Rejected> {
    inventory(files, &[]).map(|_| ()).map_err(|source| {
        // Diagnose only a failed inventory. Never enumerate a folder again.
        let issue = files
            .iter()
            .find(|p| {
                !p.to_str()
                    .is_some_and(|s| valid_path(s) || sdl_pin(s).is_some())
            })
            .map_or(Issue::Conflict, |path| name_issue(path));
        Rejected { source, issue }
    })
}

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
    fn visit(
        &mut self,
        dir: &File,
        path: &Path,
        active: &impl Fn() -> bool,
    ) -> Result<(), Rejected> {
        let start = dir.metadata()?;
        require(start.dev() == self.device, BAD_PATH)?;
        for entry in rustix::fs::Dir::read_from(dir).map_err(io::Error::from)? {
            if !active() {
                return Err(io::Error::from(io::ErrorKind::Interrupted).into());
            }
            let entry = entry.map_err(io::Error::from)?;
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
            check_name(&child)?;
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
                _ => {
                    return Err(Rejected {
                        source: io::Error::other(BAD_ASSET),
                        issue: Issue::blocked(&child),
                    });
                }
            }
        }
        require(unchanged(&start, &dir.metadata()?), CHANGED).map_err(Into::into)
    }
}

#[allow(dead_code)] // CLI compatibility entry point.
pub(crate) fn select(
    exe: &Path,
    files: Vec<PathBuf>,
    subdirs: &[PathBuf],
    cap: usize,
    active: impl Fn() -> bool,
) -> io::Result<Selection> {
    select_checked(exe, files, subdirs, cap, active).map_err(|e| e.source)
}

pub(crate) fn select_checked(
    exe: &Path,
    files: Vec<PathBuf>,
    subdirs: &[PathBuf],
    cap: usize,
    active: impl Fn() -> bool,
) -> Result<Selection, Rejected> {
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
        check_inventory(&selection.files)?;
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
        check_name(path)?;
        let dir = directory(&root, path)?;
        let before = walk.selection.files.len();
        walk.visit(&dir, path, &active)?;
        require(before != walk.selection.files.len(), EMPTY)?;
    }
    // Check collisions across explicit files, subtrees and directory prefixes.
    check_inventory(&walk.selection.files)?;
    walk.selection.files.sort_unstable();
    Ok(walk.selection)
}

#[cfg(test)]
mod review_tests {
    use super::*;

    #[test]
    fn asset_review_detail_is_bounded_and_not_in_public_errors() {
        let files = vec![PathBuf::from("data/bad\n\"\\\u{202e}.dll")];
        let exe = Path::new("demo.exe");
        let detail = select_checked(exe, files.clone(), &[], 1, || true)
            .err()
            .unwrap();
        let Issue::Blocked(label) = detail.issue else {
            panic!("expected blocked item")
        };
        assert!(label.starts_with("data/bad\\n\\\"\\\\"));
        assert!(label.is_ascii() && !label.chars().any(char::is_control));
        assert_eq!(Issue::label(Path::new("../private")), "…");
        assert_eq!(Issue::label(Path::new("/private")), "…");
        assert!(Issue::label(Path::new(&"\n".repeat(200))).chars().count() <= 121);
        let public = select(exe, files, &[], 1, || true).err().unwrap();
        assert_eq!(public.to_string(), BAD_PATH);
        assert!(!format!("{public:?}").contains("data/"));
    }

    #[test]
    fn asset_review_distinguishes_conflicts_from_limits() {
        let reject = |cap| {
            let files = vec!["maps/map.dat".into(), "Maps/MAP.dat".into()];
            select_checked(Path::new("demo.exe"), files, &[], cap, || true)
                .err()
                .unwrap()
                .issue
        };
        assert!(matches!(reject(1), Issue::Limit));
        assert!(matches!(reject(2), Issue::Conflict));
    }
}
