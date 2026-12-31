//! CWA2 projects only selected data. The private guest keeps the executable,
//! approved DLLs and smaller files in the same bounded scratch space as CWA1.
use super::{BAD_PATH, ENTRY, MAX_BYTES, Package, require, sdl_pin};
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use std::collections::BTreeSet;
use std::io::{self, IoSlice};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixDatagram;
use std::path::Path;

pub(crate) const TOTAL: u64 = 8 << 30;
pub(crate) const SLOTS: usize = 64;
pub(crate) const TOO_LARGE: &str = "Windows application exceeds 8 GiB.";
pub(crate) const TOO_MANY: &str =
    "The EXE, SDL and data outside the largest 64 assets must fit in 512 MiB.";

// The chooser and the packer run the same plan, each on its own checked
// metadata. Wire order always follows the original ASCII-sorted inventory.
pub(crate) fn plan<'a>(
    files: impl IntoIterator<Item = (&'a Path, u64)>,
) -> io::Result<BTreeSet<&'a Path>> {
    let mut candidates = Vec::new();
    let mut remaining = 0;
    for (path, len) in files {
        require(len <= TOTAL - remaining, TOO_LARGE)?;
        remaining += len;
        let name = path.to_str().ok_or_else(|| io::Error::other(BAD_PATH))?;
        if len > 0 && name != ENTRY && sdl_pin(name).is_none() {
            candidates.push((std::cmp::Reverse(len), path));
        }
    }
    let mut selected = BTreeSet::new();
    if remaining > MAX_BYTES {
        candidates.sort_unstable();
        for (std::cmp::Reverse(len), name) in candidates.into_iter().take(SLOTS) {
            selected.insert(name);
            remaining -= len;
            if remaining <= MAX_BYTES {
                break;
            }
        }
        require(remaining <= MAX_BYTES, TOO_MANY)?;
    }
    Ok(selected)
}

impl Package {
    pub(crate) fn controller_input(&self) -> io::Result<OwnedFd> {
        if self.mapped.is_empty() {
            return Ok(self.input.try_clone()?.into());
        }
        // Exactly one datagram, queued before spawn. No paths, inherited
        // directory capabilities or globally inheritable descriptors.
        require(self.mapped.len() <= SLOTS, TOO_MANY)?;
        let (tx, rx) = UnixDatagram::pair()?;
        tx.set_nonblocking(true)?;
        let handles: Vec<_> = std::iter::once(&self.input)
            .chain(&self.mapped)
            .map(AsFd::as_fd)
            .collect();
        let mut control = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(SLOTS + 1))];
        let mut rights = SendAncillaryBuffer::new(&mut control);
        let sent = rights.push(SendAncillaryMessage::ScmRights(&handles))
            && sendmsg(
                &tx,
                &[IoSlice::new(b"CWD2")],
                &mut rights,
                SendFlags::empty(),
            )? == 4;
        require(sent, "Could not hand off the selected application data.")?;
        Ok(OwnedFd::from(rx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, recvmsg};
    use std::fs::File;
    use std::io::IoSliceMut;
    use std::os::unix::fs::{FileExt, MetadataExt};

    #[test]
    fn project_largest_data_only_and_keep_the_small_wire() {
        let exe = Path::new(ENTRY);
        let dll = Path::new("SDL2.dll");
        let (a, b) = (Path::new("a.pack"), Path::new("b.pack"));
        assert!(plan([(exe, MAX_BYTES - 7), (a, 7)]).unwrap().is_empty());
        let files = [(b, MAX_BYTES / 2), (exe, 30), (dll, 40), (a, MAX_BYTES / 2)];
        assert_eq!(plan(files).unwrap(), BTreeSet::from([a]));
        assert_eq!(
            plan([(exe, 1), (a, TOTAL - 1)]).unwrap(),
            BTreeSet::from([a])
        );
        assert!(plan([(exe, 1), (a, TOTAL)]).is_err());
        assert!(plan([(exe, MAX_BYTES), (dll, 1)]).is_err());
        let paths: Vec<_> = (0..=SLOTS).map(|i| format!("p{i}")).collect();
        assert!(plan(paths.iter().map(|p| (Path::new(p), MAX_BYTES + 1))).is_err());
        let many = paths.iter().map(|p| (Path::new(p), 1));
        assert!(plan(many.chain([(exe, MAX_BYTES)])).is_err());
    }

    #[test]
    fn all_data_handles_arrive_in_one_ordered_message_after_sender_exit() {
        let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
        std::fs::create_dir_all(&scratch).unwrap();
        let root = tempfile::tempdir_in(scratch).unwrap();
        let make = |n: usize| {
            let (rx, tx) =
                super::super::anonymous_package(File::open(root.path()).unwrap()).unwrap();
            tx.write_all_at(&[n as u8], 0).unwrap();
            rx
        };
        let payload = Package {
            input: make(0),
            mapped: (1..=SLOTS).map(make).collect(),
            sha256: String::new(),
            save_key: None,
            bytes: 1,
        };
        let rx = payload.controller_input().unwrap();
        drop(payload);
        let mut buf = [0; 8];
        let mut cmsg = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(SLOTS + 1))];
        let mut incoming = RecvAncillaryBuffer::new(&mut cmsg);
        let msg = recvmsg(
            &rx,
            &mut [IoSliceMut::new(&mut buf)],
            &mut incoming,
            RecvFlags::DONTWAIT,
        )
        .unwrap();
        assert_eq!(&buf[..msg.bytes], b"CWD2");
        let mut data = incoming.drain();
        let Some(RecvAncillaryMessage::ScmRights(fds)) = data.next() else {
            panic!("missing handles")
        };
        let mut count = 0;
        for fd in fds {
            let f = File::from(fd);
            let meta = f.metadata().unwrap();
            assert_eq!(meta.nlink(), 0);
            assert_eq!(meta.mode() & 0o7777, 0o400);
            let mut b = [0];
            f.read_exact_at(&mut b, 0).unwrap();
            assert_eq!(b, [count]);
            count += 1;
        }
        assert!(data.next().is_none());
        assert_eq!(usize::from(count), SLOTS + 1);
        assert_eq!(root.path().read_dir().unwrap().count(), 0);
    }
}
