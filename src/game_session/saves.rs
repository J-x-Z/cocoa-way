//! One private save slot per frozen application. Paths in the exchange are
//! guest-relative records only: the Mac never extracts a guest-supplied name.
use rustix::fs::{self, AtFlags, Mode, OFlags};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::Path;

pub(super) const DEVICE_SIZE: u64 = 8 << 20;
const HEADER: usize = 72;
const MAX_BODY: usize = DEVICE_SIZE as usize - HEADER;
const CURRENT: &str = "current.cws";
const PREVIOUS: &str = "previous.cws";
const FLAGS: OFlags = OFlags::NOFOLLOW
    .union(OFlags::CLOEXEC)
    .union(OFlags::NONBLOCK);
pub(crate) const UNAVAILABLE: &str = "Local saves require a compatible standalone app session runtime. Review the runtime or choose Temporary.";
pub(crate) const UNREADABLE: &str = "Cannot open this app's local saves. Check the library's Local Saves folder and its backup, or choose Temporary.";
pub(crate) const NOT_SAVED: &str =
    "Local save transfer failed. Check Local Saves; the previous data was not discarded.";
pub(crate) const EMPTY: &str =
    "No supported save files were returned. Existing local saves were kept.";

fn check(ok: bool) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

fn private_dir(parent: &File, name: &str) -> io::Result<File> {
    match fs::mkdirat(parent, name, Mode::RWXU) {
        Ok(()) | Err(rustix::io::Errno::EXIST) => {}
        Err(e) => return Err(e.into()),
    }
    let dir = File::from(fs::openat(
        parent,
        name,
        FLAGS | OFlags::DIRECTORY,
        Mode::empty(),
    )?);
    let m = dir.metadata()?;
    check(
        m.uid() == unsafe { libc::geteuid() }
            && m.mode() & 0o7777 == 0o700
            && m.dev() == parent.metadata()?.dev(),
    )?;
    Ok(dir)
}

fn private_file(file: &File) -> io::Result<u64> {
    let m = file.metadata()?;
    check(
        m.is_file()
            && m.nlink() == 1
            && m.mode() & 0o7777 == 0o600
            && m.uid() == unsafe { libc::geteuid() },
    )?;
    Ok(m.len())
}

// All three envelopes: magic, 32-byte binding (slot key or launch nonce),
// LE body length, SHA-256 of the bounded, uncompressed records.
fn header(magic: &[u8; 4], binding: &[u8], body: &[u8]) -> [u8; HEADER] {
    let mut out = [0; HEADER];
    out[..4].copy_from_slice(magic);
    out[4..36].copy_from_slice(binding);
    out[36..40].copy_from_slice(&(body.len() as u32).to_le_bytes());
    out[40..].copy_from_slice(&Sha256::digest(body));
    out
}

fn read_body(file: &File, magic: &[u8; 4], binding: &[u8]) -> io::Result<Vec<u8>> {
    let size = private_file(file)?;
    let mut h = [0; HEADER];
    file.read_exact_at(&mut h, 0)?;
    let len = u32::from_le_bytes(h[36..40].try_into().unwrap()) as usize;
    check(
        len <= MAX_BODY
            && size
                == if magic == b"CWO1" {
                    DEVICE_SIZE
                } else {
                    (HEADER + len) as u64
                },
    )?;
    let mut body = vec![0; len];
    file.read_exact_at(&mut body, HEADER as u64)?;
    check(h == header(magic, binding, &body))?;
    validate(&body)?;
    Ok(body)
}

fn allowed(path: &str) -> bool {
    let parts: Vec<_> = path.split('/').collect();
    if parts.len() > 12
        || parts.iter().any(|p| {
            p.is_empty()
                || p.len() > 128
                || p.starts_with('.')
                || p.ends_with(['.', ' '])
                || p.contains(['\\', ':', '<', '>', '"', '|', '?', '*'])
                || p.chars().any(char::is_control)
                || matches!(
                    p.to_ascii_lowercase().as_str(),
                    "steam" | "valve" | "steamapps" | "userdata" | "temp" | "cache" | "logs"
                )
        })
    {
        return false;
    }
    let in_scope = matches!(
        parts.as_slice(),
        ["Saved Games", _, ..]
            | ["Documents", "My Games", _, ..]
            | ["AppData", "LocalLow", _, ..]
            | ["AppData", "Roaming", "Godot", "app_userdata", _, ..]
            | [
                "AppData",
                "Local",
                _,
                "Saved",
                "SaveGames" | "Config",
                _,
                ..
            ]
    );
    in_scope
        && path.rsplit_once('.').is_some_and(|(_, ext)| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "sav"
                    | "save"
                    | "dat"
                    | "json"
                    | "ini"
                    | "cfg"
                    | "bin"
                    | "xml"
                    | "res"
                    | "tres"
                    | "rpgsave"
                    | "rmmzsave"
                    | "bak"
                    | "slot"
                    | "profile"
                    | "settings"
                    | "prefs"
                    | "config"
            )
        })
}

fn validate(mut data: &[u8]) -> io::Result<()> {
    let mut names = BTreeSet::new();
    while !data.is_empty() {
        check(data.len() >= 6 && names.len() < 512)?;
        let n = u16::from_le_bytes(data[..2].try_into().unwrap()) as usize;
        let size = u32::from_le_bytes(data[2..6].try_into().unwrap()) as usize;
        data = &data[6..];
        check(n <= 512 && n <= data.len() && size <= data.len() - n)?;
        let name = std::str::from_utf8(&data[..n]).map_err(|_| io::ErrorKind::InvalidData)?;
        check(allowed(name) && names.insert(name.to_lowercase()))?;
        let bytes = &data[n..n + size];
        check(
            !bytes.starts_with(b"MZ")
                && !bytes.starts_with(b"\x7fELF")
                && !bytes.starts_with(b"#!"),
        )?;
        data = &data[n + size..];
    }
    for name in &names {
        check(
            name.match_indices('/')
                .all(|(i, _)| !names.contains(&name[..i])),
        )?;
    }
    Ok(())
}

fn snapshot(dir: &File, name: &str, key: &[u8]) -> io::Result<Option<Vec<u8>>> {
    let fd = match fs::openat(dir, name, FLAGS | OFlags::RDONLY, Mode::empty()) {
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        result => result?,
    };
    let body = read_body(&File::from(fd), b"CWS1", key)?;
    check(!body.is_empty())?;
    Ok(Some(body))
}

struct Pending {
    dir: File,
    name: String,
    file: File,
}

impl Pending {
    fn new(dir: File, name: String) -> io::Result<Self> {
        let file = File::from(fs::openat(
            &dir,
            name.as_str(),
            FLAGS | OFlags::CREATE | OFlags::EXCL | OFlags::RDWR,
            Mode::RUSR | Mode::WUSR,
        )?);
        let pending = Self { dir, name, file };
        check(private_file(&pending.file)? == 0)?;
        Ok(pending)
    }

    fn still_owned(&self) -> bool {
        let Ok(m) = self.file.metadata() else {
            return false;
        };
        fs::statat(&self.dir, self.name.as_str(), AtFlags::SYMLINK_NOFOLLOW)
            .is_ok_and(|s| s.st_dev as u64 == m.dev() && s.st_ino as u64 == m.ino())
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if self.still_owned() {
            let _ = fs::unlinkat(&self.dir, self.name.as_str(), AtFlags::empty());
        }
    }
}

pub(in crate::game_session) struct Transfer {
    slot: File,
    key: [u8; 32],
    nonce: String,
    exchange: Pending,
    original: Option<Vec<u8>>,
    revoked: bool,
}

impl Transfer {
    pub(super) fn prepare(root: &Path, ready: &Path, key: [u8; 32]) -> io::Result<Self> {
        let directory = |p: &Path| -> io::Result<File> {
            check(std::fs::canonicalize(p)? == p)?;
            let dir = File::from(fs::open(p, FLAGS | OFlags::DIRECTORY, Mode::empty())?);
            let m = dir.metadata()?;
            check(m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o7022 == 0)?;
            Ok(dir)
        };
        let root = directory(root)?;
        let ready = directory(ready)?;
        check(root.metadata()?.dev() == ready.metadata()?.dev())?;
        let saves = private_dir(&root, "Local Saves")?;
        let slot = private_dir(&saves, &key.map(|b| format!("{b:02x}")).concat())?;
        slot.try_lock().map_err(io::Error::from)?;
        let original = snapshot(&slot, CURRENT, &key)?;
        // Missing current plus an existing backup is not a new install.
        let has_backup = snapshot(&slot, PREVIOUS, &key)?.is_some();
        check(original.is_some() || !has_backup)?;
        let mut random = [0; 16];
        File::open("/dev/urandom")?.read_exact(&mut random)?;
        let nonce = format!("{:032x}", u128::from_be_bytes(random));
        let mut exchange =
            Pending::new(private_dir(&ready, "state")?, format!(".save-{nonce}.raw"))?;
        let body = original.as_deref().unwrap_or_default();
        exchange.file.set_len(DEVICE_SIZE)?;
        exchange
            .file
            .write_all(&header(b"CWI1", nonce.as_bytes(), body))?;
        exchange.file.write_all(body)?;
        exchange.file.sync_all()?;
        Ok(Self {
            slot,
            key,
            nonce,
            exchange,
            original,
            revoked: false,
        })
    }

    pub(super) fn nonce(&self) -> &str {
        &self.nonce
    }

    pub(super) fn revoke(&mut self) {
        self.revoked = true;
    }

    fn publish(&self, name: &str, data: &[u8]) -> io::Result<()> {
        let mut new = Pending::new(self.slot.try_clone()?, format!(".{}.tmp", self.nonce))?;
        new.file.write_all(&header(b"CWS1", &self.key, data))?;
        new.file.write_all(data)?;
        new.file.sync_all()?;
        check(new.still_owned())?;
        fs::renameat(&self.slot, new.name.as_str(), &self.slot, name)?;
        self.slot.sync_all()
    }

    pub(super) fn commit(&self) -> io::Result<()> {
        if self.revoked {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let body = read_body(&self.exchange.file, b"CWO1", self.nonce.as_bytes())
            .map_err(|_| io::Error::other(NOT_SAVED))?;
        if body.is_empty() {
            return Err(io::Error::other(EMPTY));
        }
        self.replace(&body).map_err(|_| io::Error::other(NOT_SAVED))
    }

    fn replace(&self, body: &[u8]) -> io::Result<()> {
        check(
            self.exchange.still_owned()
                && snapshot(&self.slot, CURRENT, &self.key)? == self.original,
        )?;
        if let Some(old) = &self.original {
            if old == body {
                return Ok(());
            }
            // Never move the only good copy out of the way. Both renames
            // replace complete files; a crash between them keeps current.
            snapshot(&self.slot, PREVIOUS, &self.key)?;
            self.publish(PREVIOUS, old)?;
        }
        self.publish(CURRENT, body)
    }
}

#[cfg(test)]
#[path = "saves_tests.rs"]
mod tests;

// FVPROV1 11010 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiMjQ5ZDgxYzc1NTNiNTZhZDdhOTM3YjQzODczMjk2ZDQ5ZTJiYjI1MTJkOTQ1YmI5Zjc4ZjJiODdlN2FlZWIxNSIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2Uvc3JjL2dhbWVfc2Vzc2lvbi9zYXZlcy5ycyJ9LCJzaWduYXR1cmVzIjpbeyJrZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwicHVibGljX2tleV9oZXgiOiJhZGIzZTE3Y2QxMmY5NTZkMDA3MGUxNjYzZjUzMTUzN2ZjZWRmNzMwOGQwMTY1OGZlYTQ1NmZlZWE4ZjdmYmM1Iiwic2lnbmF0dXJlX2hleCI6ImY2YmIyOGUwMmQ3MzEzNjIwOGJhMmIyMDMwMzdkMjhjODYxMjBkNGFiMmYwMGVlMjExYTc1NGI2NTU0ZmRlMmU2MjRmN2NiZWJhYzc0ZGZiMTEzNTUyYmRhNDk4YWRhZmViYzFkYzU2NDA3ODMzNWYyZGIzM2M0Y2Y3ZjBkOTA0In1dfV0= FVPROV1-END
