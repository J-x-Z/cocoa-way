//! One guest-selected list for one panel connection. The control lane can
//! select a position, never provide a program, arguments or an environment.
use super::{Layout, Options, invalid, panel_options, panel_program};
use std::{
    ffi::OsString,
    fs::{File, Metadata},
    io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
};

const PREFIX: &[u8; 11] = b"CWT1_APPS1\n";
const LIMIT: usize = 8;

fn basename(path: &Path) -> io::Result<&[u8]> {
    let bytes = path.as_os_str().as_bytes();
    let name = bytes.rsplit(|&b| b == b'/').next().unwrap_or_default();
    if !path.is_absolute()
        || bytes.contains(&0)
        || !(1..=48).contains(&name.len())
        || !name[0].is_ascii_alphanumeric()
        || !name
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(b))
    {
        return Err(invalid("invalid panel application path or basename"));
    }
    Ok(name)
}

struct Candidate {
    path: PathBuf,
    file: File,
    original: Metadata,
}

impl Candidate {
    fn open(path: PathBuf) -> io::Result<Self> {
        panel_program(&path)?;
        #[cfg(target_os = "linux")]
        let file = {
            use rustix::fs::{Mode, OFlags, open};
            File::from(open(&path, OFlags::PATH | OFlags::CLOEXEC, Mode::empty())?)
        };
        // Only used by Unix socket fixtures outside Linux.
        #[cfg(not(target_os = "linux"))]
        let file = File::open(&path)?;
        let original = file.metadata()?;
        if !original.is_file() {
            return Err(invalid("invalid panel executable"));
        }
        Ok(Self {
            path,
            file,
            original,
        })
    }

    fn check(&self) -> io::Result<()> {
        panel_program(&self.path)?;
        let stamp = |m: &Metadata| {
            (
                m.dev(),
                m.ino(),
                m.len(),
                m.mode(),
                m.ctime(),
                m.ctime_nsec(),
                m.mtime(),
                m.mtime_nsec(),
            )
        };
        let original = stamp(&self.original);
        if stamp(&self.path.metadata()?) != original || stamp(&self.file.metadata()?) != original {
            return Err(invalid("panel application changed during approval"));
        }
        Ok(())
    }
}

pub(super) struct Offer {
    pending: Vec<Candidate>,
    selected: Option<Candidate>,
    frame: Vec<u8>,
}

pub(super) fn parse(args: impl Iterator<Item = OsString>) -> io::Result<Options> {
    let mut args = args.peekable();
    let layout = if args.next_if(|arg| arg == "--layout").is_some() {
        Layout::parse(&args.next().ok_or_else(|| invalid("missing panel layout"))?)?
    } else {
        Layout::Us
    };
    let paths: Vec<_> = args.take(LIMIT + 1).map(PathBuf::from).collect();
    if !(1..=LIMIT).contains(&paths.len()) {
        return Err(invalid("expected 1 to 8 panel applications"));
    }
    let mut frame = PREFIX.to_vec();
    frame.push(paths.len() as u8);
    let mut names: Vec<&[u8]> = Vec::with_capacity(paths.len());
    for path in &paths {
        let name = basename(path)?;
        if names.iter().any(|other| other.eq_ignore_ascii_case(name)) {
            return Err(invalid("duplicate panel application basename"));
        }
        names.push(name);
        frame.push(name.len() as u8);
        frame.extend_from_slice(name);
    }
    // An empty path cannot start a fallback if no selection has been made.
    let mut options = panel_options(PathBuf::new(), layout);
    let pending = paths
        .into_iter()
        .map(Candidate::open)
        .collect::<io::Result<_>>()?;
    options.offer = Some(Offer {
        pending,
        selected: None,
        frame,
    });
    Ok(options)
}

impl Offer {
    pub(super) fn frame(&self) -> io::Result<&[u8]> {
        if self.pending.is_empty() {
            return Err(invalid("panel selection already used"));
        }
        for candidate in &self.pending {
            candidate.check()?;
        }
        Ok(&self.frame)
    }

    pub(super) fn select(&mut self, byte: u8) -> io::Result<PathBuf> {
        let index = usize::from(byte.wrapping_sub(b'A'));
        if index >= self.pending.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid panel selection",
            ));
        }
        let selected = self.pending.swap_remove(index);
        self.pending.clear();
        selected.check()?;
        let path = selected.path.clone();
        self.selected = Some(selected);
        Ok(path)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn bind(&self, command: &mut std::process::Command) -> io::Result<()> {
        use std::{
            collections::BTreeMap,
            ffi::CString,
            os::{fd::AsRawFd, unix::process::CommandExt},
            process::Stdio,
        };
        let selected = self
            .selected
            .as_ref()
            .ok_or_else(|| invalid("no panel selection"))?;
        if command.get_program() != selected.path.as_os_str() || command.get_args().next().is_some()
        {
            return Err(invalid("unexpected panel command"));
        }
        selected.check()?;
        let file = selected.file.try_clone()?;
        let arg0 = CString::new(selected.path.as_os_str().as_bytes())?;
        // The bridge has already set the endpoint and removed inherited display
        // variables. Materialize that same environment before fork, not inside it.
        let mut vars: BTreeMap<_, _> = std::env::vars_os().collect();
        for (key, value) in command.get_envs() {
            if let Some(value) = value {
                vars.insert(key.to_owned(), value.to_owned());
            } else {
                vars.remove(key);
            }
        }
        let env: Vec<CString> = vars
            .into_iter()
            .map(|(mut key, value)| {
                key.push("=");
                key.push(value);
                CString::new(key.as_bytes())
            })
            .collect::<Result<_, _>>()?;
        let mut envp = vec![0usize; env.len() + 1];
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // SAFETY: after the socket's pre_exec hook, only fill preallocated
        // storage and enter execveat. The child owns the strings until exec.
        // Never re-resolve the approved path or use execvp's shell fallback.
        // CLOEXEC intentionally fails closed for scripts requiring an inherited fd.
        unsafe {
            command.pre_exec(move || {
                let argv = [arg0.as_ptr(), std::ptr::null()];
                for (pointer, entry) in envp.iter_mut().zip(&env) {
                    *pointer = entry.as_ptr() as usize;
                }
                libc::syscall(
                    libc::SYS_execveat,
                    file.as_raw_fd(),
                    c"".as_ptr(),
                    argv.as_ptr(),
                    envp.as_ptr(),
                    libc::AT_EMPTY_PATH,
                );
                Err(io::Error::last_os_error())
            });
        }
        Ok(())
    }
}
