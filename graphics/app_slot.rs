//! Opt-in app-slot lab only. The G2 launcher binds a single dedicated
//! virtgpu staging allocation before either process sees the CWT1 stream.
use cocoa_way_core::raster::slot::{Capacity, OFFSET, Slot};
use std::{
    fs::File,
    io,
    num::NonZeroU64,
    os::fd::{AsRawFd, FromRawFd},
    ptr::NonNull,
    sync::atomic::{AtomicU64, Ordering},
};

struct Mapping {
    capacity: Capacity,
    base: NonNull<u8>,
    _owner: File,
}

// SAFETY: ownership moves once to the image worker; no borrowed pixel
// storage escapes that worker. The kernel mapping outlives that access.
unsafe impl Send for Mapping {}

impl Mapping {
    fn inherit(
        fd: i32,
        offset: u64,
        #[cfg(target_os = "linux")] capacity: Capacity,
    ) -> io::Result<Self> {
        // SAFETY: check the fixed private descriptor before taking ownership.
        if unsafe { libc::fcntl(fd, libc::F_GETFD) } < 0
            || unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0
        {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: called once by the lab entry point before opening any files.
        let owner = unsafe { File::from_raw_fd(fd) };
        #[cfg(target_os = "macos")]
        let (prot, capacity) = {
            if offset != 0 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let len = owner.metadata()?.len();
            let cap = [Capacity::Small, Capacity::Hd]
                .into_iter()
                .find(|s| len == s.bytes() as u64)
                .ok_or(io::ErrorKind::InvalidData)?;
            (libc::PROT_READ, cap)
        };
        #[cfg(target_os = "linux")]
        let prot = {
            use std::os::unix::fs::FileTypeExt;
            if !owner.metadata()?.file_type().is_char_device() || offset == 0 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            libc::PROT_READ | libc::PROT_WRITE
        };
        let off = i64::try_from(offset).map_err(|_| io::ErrorKind::InvalidInput)?;
        // SAFETY: the paired lab launcher owns this fixed-size allocation;
        // mmap checks the platform-specific offset and page alignment.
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
        let base = NonNull::new(p.cast()).ok_or(io::ErrorKind::InvalidData)?;
        Ok(Self {
            capacity,
            base,
            _owner: owner,
        })
    }

    fn word(&self, index: usize) -> &AtomicU64 {
        assert!(index < 2);
        // SAFETY: aligned header words, followed by a disjoint payload.
        unsafe { AtomicU64::from_ptr(self.base.as_ptr().cast::<u64>().add(index)) }
    }

    #[cfg(target_os = "linux")]
    fn publish(&mut self, serial: u64, bytes: &[u8]) -> io::Result<()> {
        if !self.capacity.eligible(bytes.len()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: one producer. Channel retains its sole credit until the
        // snapshot is complete. No application pointers go on the wire.
        unsafe {
            std::ptr::copy_nonoverlapping(
                bytes.as_ptr(),
                self.base.as_ptr().add(OFFSET),
                bytes.len(),
            )
        }
        self.word(1).store(serial.to_le(), Ordering::Release);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn copy(&self, serial: u64, bytes: &mut [u8]) -> io::Result<()> {
        if !self.capacity.eligible(bytes.len())
            || self.word(1).load(Ordering::Acquire) != serial.to_le()
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // SAFETY: copy only the locally admitted payload. Never borrow
        // guest-controlled memory as a Rust slice or parse it in place.
        unsafe {
            libc::memcpy(
                bytes.as_mut_ptr().cast(),
                self.base.as_ptr().add(OFFSET).cast(),
                bytes.len(),
            );
        }
        std::sync::atomic::fence(Ordering::SeqCst);
        if self.word(1).load(Ordering::Acquire) != serial.to_le() {
            return Err(io::ErrorKind::InvalidData.into());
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
    use std::io::Read;
    if resource == 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut map = Mapping::inherit(3, offset, capacity)?;
    let mut nonce = [0; 4];
    File::open("/dev/urandom")?.read_exact(&mut nonce)?;
    let id =
        NonZeroU64::new((u64::from(u32::from_le_bytes(nonce).max(1)) << 32) | u64::from(resource))
            .unwrap();
    map.word(1).store(0, Ordering::Relaxed);
    map.word(0).store(id.get().to_le(), Ordering::Release);
    Ok(Slot::writer(id, capacity, move |serial, bytes| {
        map.publish(serial, bytes)
    }))
}

#[cfg(target_os = "macos")]
pub fn host() -> io::Result<Slot> {
    let map = Mapping::inherit(7, 0)?;
    let id = NonZeroU64::new(u64::from_le(map.word(0).load(Ordering::Acquire)))
        .ok_or(io::ErrorKind::InvalidData)?;
    if id.get() >> 32 == 0 || id.get() as u32 == 0 || map.word(1).load(Ordering::Acquire) != 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Slot::reader(id, map.capacity, move |serial, bytes| {
        map.copy(serial, bytes)
    }))
}
