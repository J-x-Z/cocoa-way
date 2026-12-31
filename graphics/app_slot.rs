//! One dedicated virtgpu staging allocation, either inherited from the lab
//! launcher or owned by the managed Linux bridge for the entire session.
use cocoa_way_core::raster::slot::{Capacity, OFFSET, Slot};
use std::{
    fs::File,
    io,
    num::NonZeroU64,
    os::fd::{AsRawFd, FromRawFd},
    ptr::NonNull,
    sync::atomic::{AtomicU64, Ordering},
};

#[cfg(all(feature = "game-slot", target_os = "linux"))]
#[path = "game_blob.rs"]
mod game_blob;

struct Mapping {
    capacity: Capacity,
    base: NonNull<u8>,
    _owner: File,
    #[cfg(target_os = "linux")]
    prime: bool,
}

// SAFETY: ownership moves once to the image worker; no borrowed pixel
// storage escapes that worker. The kernel mapping outlives that access.
unsafe impl Send for Mapping {}

fn inherited(fd: i32) -> io::Result<File> {
    // SAFETY: these commands take no pointers. The launcher transfers
    // each fixed descriptor once, before we open any local files.
    if unsafe { libc::fcntl(fd, libc::F_GETFD) } < 0
        || unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: validated above, with unique ownership in this process.
    Ok(unsafe { File::from_raw_fd(fd) })
}

#[cfg(target_os = "linux")]
pub fn render_node() -> io::Result<File> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    let file = inherited(4)?;
    let meta = file.metadata()?;
    // SAFETY: F_GETFL only inspects this owned descriptor.
    let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
    if flags < 0 {
        return Err(io::Error::last_os_error());
    }
    if !meta.file_type().is_char_device()
        || meta.rdev() != libc::makedev(226, 128)
        || flags & libc::O_PATH != 0
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected renderD128 on fd4",
        ));
    }
    Ok(file)
}

#[cfg(any(target_os = "linux", test))]
fn dma_write(mut sync: impl FnMut(u64) -> io::Result<()>, store: impl FnOnce()) -> io::Result<()> {
    // linux/dma-buf.h: both START and END must restart on EINTR/EAGAIN.
    // Retry only the ioctl, never replay the payload or publish the notice early.
    const WRITE: u64 = 2;
    const END: u64 = 4;
    let mut restart = |flags| loop {
        match sync(flags) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::yield_now(),
            result => break result,
        }
    };
    restart(WRITE)?;
    store();
    restart(WRITE | END)
}

impl Mapping {
    fn inherit(
        fd: i32,
        offset: u64,
        #[cfg(target_os = "linux")] capacity: Capacity,
    ) -> io::Result<Self> {
        let owner = inherited(fd)?;
        #[cfg(target_os = "macos")]
        let (prot, capacity) = {
            if offset != 0 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let len = owner.metadata()?.len();
            let cap = [Capacity::Small, Capacity::Hd, Capacity::Managed]
                .into_iter()
                .find(|s| len == s.bytes() as u64)
                .ok_or(io::ErrorKind::InvalidData)?;
            (libc::PROT_READ, cap)
        };
        #[cfg(target_os = "linux")]
        let prot = {
            use std::os::unix::fs::FileTypeExt;
            let meta = owner.metadata()?;
            if offset == 0 {
                if capacity != Capacity::Small
                    || meta.file_type().is_char_device()
                    || meta.len() != Capacity::Small.bytes() as u64
                {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "expected a 1 MiB PRIME fd3",
                    ));
                }
            } else if !meta.file_type().is_char_device() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            libc::PROT_READ | libc::PROT_WRITE
        };
        Self::map(owner, offset, capacity, prot)
    }

    fn map(owner: File, offset: u64, capacity: Capacity, prot: i32) -> io::Result<Self> {
        let off = i64::try_from(offset).map_err(|_| io::ErrorKind::InvalidInput)?;
        // SAFETY: the owner keeps this fixed-size allocation alive. The
        // kernel checks the device-specific offset and page alignment.
        let p = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                capacity.bytes(),
                prot,
                libc::MAP_SHARED,
                owner.as_raw_fd(),
                off,
            )
        };
        if p == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        let Some(base) = NonNull::new(p.cast()) else {
            // SAFETY: even an unusable null mapping must be released on success.
            unsafe { libc::munmap(p, capacity.bytes()) };
            return Err(io::ErrorKind::InvalidData.into());
        };
        Ok(Self {
            capacity,
            base,
            _owner: owner,
            #[cfg(target_os = "linux")]
            prime: offset == 0,
        })
    }

    fn word(&self, index: usize) -> &AtomicU64 {
        assert!(index < 2);
        // SAFETY: aligned header words, followed by a disjoint payload.
        unsafe { AtomicU64::from_ptr(self.base.as_ptr().cast::<u64>().add(index)) }
    }

    #[cfg(target_os = "linux")]
    fn write(&mut self, store: impl FnOnce(&Self)) -> io::Result<()> {
        if !self.prime {
            store(self);
            return Ok(());
        }
        let sync = |flags: u64| {
            let request = libc::_IOW::<u64>(u32::from(b'b'), 0);
            // SAFETY: dma_buf_sync has exactly one __u64; ioctl borrows it
            // only for this call. ENOTTY is fatal, including on ordinary files.
            let rc = unsafe { libc::ioctl(self._owner.as_raw_fd(), request, &flags) };
            if rc == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        };
        dma_write(sync, || store(self))
    }

    #[cfg(target_os = "linux")]
    fn publish(&mut self, serial: u64, bytes: &[u8]) -> io::Result<()> {
        if !self.capacity.eligible(bytes.len()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.write(|map| {
            // SAFETY: one producer. Channel retains its sole credit until the
            // snapshot is complete. No application pointers go on the wire.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    bytes.as_ptr(),
                    map.base.as_ptr().add(OFFSET),
                    bytes.len(),
                )
            }
            map.word(1).store(serial.to_le(), Ordering::Release);
        })
    }

    #[cfg(target_os = "macos")]
    fn copy(&self, serial: u64, bytes: &mut [u8], request: &Host) -> io::Result<()> {
        self.copy_rows(serial, bytes.len(), [bytes], request)
    }

    #[cfg(target_os = "macos")]
    fn copy_rows<'a>(
        &self,
        serial: u64,
        len: usize,
        rows: impl IntoIterator<Item = &'a mut [u8]>,
        request: &Host,
    ) -> io::Result<()> {
        if !self.capacity.eligible(len) || self.word(1).load(Ordering::Acquire) != serial.to_le() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        #[cfg(feature = "game-slot")]
        let start = std::time::Instant::now();
        let mut copied = 0;
        for row in rows {
            if row.len() > len - copied {
                return Err(io::ErrorKind::InvalidData.into());
            }
            // SAFETY: the packed source stays within the admitted mapping.
            // Only the independent private destination is a Rust slice.
            unsafe {
                libc::memcpy(
                    row.as_mut_ptr().cast(),
                    self.base.as_ptr().add(OFFSET + copied).cast(),
                    row.len(),
                );
            }
            copied += row.len();
        }
        #[cfg(feature = "game-slot")]
        let elapsed = start.elapsed().as_nanos() as u64;
        std::sync::atomic::fence(Ordering::SeqCst);
        if self.word(1).load(Ordering::Acquire) != serial.to_le() || copied != len {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if let Some(stats) = request.stats() {
            stats.bytes.fetch_add(copied as u64, Ordering::Relaxed);
            stats.frames.fetch_add(1, Ordering::Relaxed);
            #[cfg(feature = "game-slot")]
            {
                stats.copy_ns.fetch_add(elapsed, Ordering::Relaxed);
                stats.longest_ns.fetch_max(elapsed, Ordering::Relaxed);
            }
        }
        Ok(())
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: sole owner of this exact mapping.
        unsafe {
            libc::munmap(self.base.as_ptr().cast(), self.capacity.bytes());
        }
    }
}

#[cfg(target_os = "linux")]
pub fn guest(resource: u32, offset: u64, capacity: Capacity) -> io::Result<Slot> {
    if resource == 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    guest_writer(Mapping::inherit(3, offset, capacity)?, resource)
}

#[cfg(all(feature = "game-slot", target_os = "linux"))]
pub fn managed_guest() -> io::Result<Slot> {
    let (owner, resource, offset) = game_blob::allocate()?;
    let map = Mapping::map(
        owner,
        offset,
        Capacity::Managed,
        libc::PROT_READ | libc::PROT_WRITE,
    )?;
    guest_writer(map, resource)
}

#[cfg(target_os = "linux")]
fn guest_writer(mut map: Mapping, resource: u32) -> io::Result<Slot> {
    use std::io::Read;
    let mut nonce = [0; 4];
    File::open("/dev/urandom")?.read_exact(&mut nonce)?;
    let id =
        NonZeroU64::new((u64::from(u32::from_le_bytes(nonce).max(1)) << 32) | u64::from(resource))
            .unwrap();
    map.write(|map| {
        map.word(1).store(0, Ordering::Relaxed);
        map.word(0).store(id.get().to_le(), Ordering::Release);
    })?;
    Ok(Slot::writer(id, map.capacity, move |serial, bytes| {
        map.publish(serial, bytes)
    }))
}

#[cfg(target_os = "macos")]
#[derive(Default)]
pub struct Snapshots {
    frames: AtomicU64,
    bytes: AtomicU64,
    #[cfg(feature = "game-slot")]
    copy_ns: AtomicU64,
    #[cfg(feature = "game-slot")]
    longest_ns: AtomicU64,
}

#[cfg(target_os = "macos")]
impl Snapshots {
    #[cfg(feature = "game-slot")]
    pub fn copy_time(&self) -> (u64, u64) {
        (
            self.copy_ns.load(Ordering::Relaxed),
            self.longest_ns.load(Ordering::Relaxed),
        )
    }

    // One image worker, sampled only after draining the session.
    pub fn totals(&self) -> (u64, u64) {
        (
            self.frames.load(Ordering::Relaxed),
            self.bytes.load(Ordering::Relaxed),
        )
    }
}

#[cfg(target_os = "macos")]
pub enum Host {
    Cube,
    Game(std::sync::Arc<Snapshots>),
    #[cfg(feature = "game-slot")]
    Managed(std::sync::Arc<Snapshots>),
}

#[cfg(target_os = "macos")]
impl Host {
    fn stats(&self) -> Option<&Snapshots> {
        match self {
            Self::Cube => None,
            Self::Game(stats) => Some(stats),
            #[cfg(feature = "game-slot")]
            Self::Managed(stats) => Some(stats),
        }
    }

    fn binding(&self) -> (i32, &'static [Capacity]) {
        match self {
            Self::Cube => (7, &[Capacity::Small, Capacity::Hd]),
            Self::Game(_) => (7, &[Capacity::Small]),
            // The private viewer owns a gamepad stream on fd 7.
            #[cfg(feature = "game-slot")]
            Self::Managed(_) => (8, &[Capacity::Managed]),
        }
    }
}

#[cfg(target_os = "macos")]
pub fn host(request: Host) -> io::Result<Slot> {
    let (fd, allowed) = request.binding();
    let map = Mapping::inherit(fd, 0)?;
    if !allowed.contains(&map.capacity) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let id = NonZeroU64::new(u64::from_le(map.word(0).load(Ordering::Acquire)))
        .ok_or(io::ErrorKind::InvalidData)?;
    if id.get() >> 32 == 0 || id.get() as u32 == 0 || map.word(1).load(Ordering::Acquire) != 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    #[cfg(feature = "game-slot")]
    if matches!(request, Host::Managed(_)) {
        return Ok(Slot::row_reader(id, move |serial, rows| {
            map.copy_rows(serial, rows.payload_len(), rows.into_rows(), &request)
        }));
    }
    Ok(Slot::reader(id, map.capacity, move |serial, bytes| {
        map.copy(serial, bytes, &request)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_sync_retries_only_the_interrupted_phase() {
        use std::cell::Cell;
        let writes = Cell::new(0);
        let mut calls = vec![];
        dma_write(
            |flags| {
                calls.push((flags, writes.get()));
                match calls.len() {
                    1 | 5 => Err(io::Error::from_raw_os_error(libc::EINTR)),
                    2 | 4 => Err(io::Error::from_raw_os_error(libc::EAGAIN)),
                    _ => Ok(()),
                }
            },
            || writes.set(writes.get() + 1),
        )
        .unwrap();
        assert_eq!(calls, [(2, 0), (2, 0), (2, 0), (6, 1), (6, 1), (6, 1)]);
        for fail in [2, 6] {
            writes.set(0);
            let error = dma_write(
                |flags| {
                    if flags == fail {
                        Err(io::Error::from_raw_os_error(libc::ENOTTY))
                    } else {
                        Ok(())
                    }
                },
                || writes.set(writes.get() + 1),
            )
            .unwrap_err();
            assert_eq!(error.raw_os_error(), Some(libc::ENOTTY));
            assert_eq!(writes.get(), u32::from(fail == 6));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn slot_counts_only_stable_private_snapshots() {
        use std::os::{fd::IntoRawFd, unix::fs::FileExt};
        let path = std::env::temp_dir().join(format!("cw-slot-{}", std::process::id()));
        let file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(path).unwrap();
        file.set_len(Capacity::Small.bytes() as u64).unwrap();
        file.write_all_at(&3u64.to_le_bytes(), 8).unwrap();
        file.write_all_at(&[7], OFFSET as u64).unwrap();
        let map = Mapping::inherit(file.try_clone().unwrap().into_raw_fd(), 0).unwrap();
        let stats = std::sync::Arc::new(Snapshots::default());
        let request = Host::Game(stats.clone());
        let mut out = vec![0; 16384];
        assert!(map.copy(2, &mut out, &request).is_err());
        assert!(map.copy(3, &mut out[..100], &request).is_err());
        assert_eq!(stats.totals(), (0, 0));
        map.copy(3, &mut out, &request).unwrap();
        file.write_all_at(&[8], OFFSET as u64).unwrap();
        assert_eq!(out[0], 7);
        file.write_all_at(&4u64.to_le_bytes(), 8).unwrap();
        out.resize(32768, 0);
        map.copy(4, &mut out, &request).unwrap();
        assert_eq!(out[0], 8);
        assert_eq!(stats.totals(), (2, 49152));

        let payload: Vec<_> = (0..16384).map(|i| (i % 251) as u8).collect();
        file.write_all_at(&payload, OFFSET as u64).unwrap();
        let mut padded = vec![0xaa; 64 * 264];
        let rows = padded.chunks_exact_mut(264).map(|r| &mut r[4..260]);
        map.copy_rows(4, payload.len(), rows, &request).unwrap();
        for (line, src) in padded.chunks_exact(264).zip(payload.chunks_exact(256)) {
            assert_eq!(&line[..4], &[0xaa; 4]);
            assert_eq!(&line[4..260], src);
            assert_eq!(&line[260..], &[0xaa; 4]);
        }
        assert_eq!(stats.totals(), (3, 65536));

        // Change the mapping serial between two rows, without timing a race.
        let rows = padded.chunks_exact_mut(264).enumerate().map(|(i, line)| {
            if i == 1 {
                file.write_all_at(&5u64.to_le_bytes(), 8).unwrap();
            }
            &mut line[4..260]
        });
        assert!(map.copy_rows(4, payload.len(), rows, &request).is_err());
        assert_eq!(stats.totals(), (3, 65536));
    }
}
