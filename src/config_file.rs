//! Bounded reads and locked, atomic replacement for local configuration.
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(crate) const MAX_CONFIG_BYTES: usize = 1024 * 1024;
pub(crate) const LOCK_WAIT: Duration = Duration::from_millis(100);

pub(crate) fn invalid(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

pub(crate) struct ConfigLock(File);

impl ConfigLock {
    pub(crate) fn acquire(path: &Path) -> io::Result<Self> {
        let parent = path
            .parent()
            .ok_or_else(|| invalid("configuration has no parent directory"))?;
        std::fs::create_dir_all(parent)?;
        let mut name = path
            .file_name()
            .ok_or_else(|| invalid("configuration has no filename"))?
            .to_os_string();
        name.push(".lock");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
            .open(parent.join(name))?;
        if !file.metadata()?.is_file() {
            return Err(invalid("configuration lock is not a regular file"));
        }
        let deadline = Instant::now() + LOCK_WAIT;
        loop {
            if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
                return Ok(Self(file));
            }
            let error = io::Error::last_os_error();
            if !matches!(
                error.kind(),
                io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
            ) {
                return Err(error);
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "configuration is being edited by another process; retry after it finishes",
                ));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Drop for ConfigLock {
    fn drop(&mut self) {
        unsafe {
            libc::flock(self.0.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

pub(crate) fn read(path: &Path) -> io::Result<Option<String>> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(invalid("configuration must be a regular file"));
    }
    if metadata.len() > MAX_CONFIG_BYTES as u64 {
        return Err(invalid("configuration exceeds the 1 MiB size limit"));
    }
    let mut content = String::new();
    file.take(MAX_CONFIG_BYTES as u64 + 1)
        .read_to_string(&mut content)?;
    if content.len() > MAX_CONFIG_BYTES {
        return Err(invalid("configuration exceeds the 1 MiB size limit"));
    }
    Ok(Some(content))
}

struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub(crate) fn atomic_write(path: &Path, original: Option<&str>, updated: &str) -> io::Result<()> {
    if updated.len() > MAX_CONFIG_BYTES {
        return Err(invalid("configuration exceeds the 1 MiB size limit"));
    }
    let parent = path
        .parent()
        .ok_or_else(|| invalid("configuration has no parent directory"))?;
    let mut nonce = [0; 16];
    File::open("/dev/urandom")?.read_exact(&mut nonce)?;
    let temporary =
        Temporary(parent.join(format!(".profiles-{:032x}.tmp", u128::from_be_bytes(nonce))));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&temporary.0)?;
    if original.is_some() {
        file.set_permissions(std::fs::metadata(path)?.permissions())?;
    }
    file.write_all(updated.as_bytes())?;
    file.sync_all()?;
    // Cooperating writers hold the sidecar flock. Detect non-cooperating edits as well.
    if read(path)?.as_deref() != original {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "configuration changed during transaction; retry without overwriting the newer file",
        ));
    }
    std::fs::rename(&temporary.0, path)?;
    File::open(parent)?.sync_all()?;
    Ok(())
}
