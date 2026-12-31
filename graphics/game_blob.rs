//! Private Linux render file for one managed slot. No PRIME export or
//! inherited lab descriptor: closing this file retires its GEM handle/context.
use super::Capacity;
use std::{
    fs::File,
    io,
    mem::{offset_of, size_of},
    os::{
        fd::AsRawFd,
        unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
    },
};

// Linux LP64 drm.h and virtgpu_drm.h. Explicit padding is zero on input.
const DRM: u32 = b'd' as u32;
const VERSION: u32 = 0;
const CONTEXT_INIT: u32 = 0x40 + 0x0b;
const CREATE_BLOB: u32 = 0x40 + 0x0a;
const MAP: u32 = 0x40 + 0x01;
const HOST3D: u32 = 2;
const MAPPABLE: u32 = 1;

#[repr(C)]
#[derive(Default)]
struct Version {
    version: [i32; 3],
    pad: u32,
    name_len: u64,
    name: u64,
    date_len: u64,
    date: u64,
    desc_len: u64,
    desc: u64,
}

#[repr(C)]
struct Context {
    num_params: u32,
    pad: u32,
    ctx_set_params: u64,
}

#[repr(C)]
#[derive(Default)]
struct Blob {
    blob_mem: u32,
    blob_flags: u32,
    bo_handle: u32,
    res_handle: u32,
    size: u64,
    pad: u32,
    cmd_size: u32,
    cmd: u64,
    blob_id: u64,
}

#[repr(C)]
#[derive(Default)]
struct Map {
    offset: u64,
    handle: u32,
    pad: u32,
}

// The ioctl argument is signed on musl and unsigned long on glibc.
#[cfg(target_arch = "aarch64")]
const _: () = {
    assert!(Capacity::Managed.bytes() == 9 << 20);
    assert!(size_of::<Version>() == 64 && offset_of!(Version, name) == 24);
    assert!(size_of::<Context>() == 16 && offset_of!(Context, ctx_set_params) == 8);
    assert!(size_of::<Blob>() == 48 && offset_of!(Blob, res_handle) == 12);
    assert!(offset_of!(Blob, size) == 16 && offset_of!(Blob, blob_id) == 40);
    assert!(size_of::<Map>() == 16 && offset_of!(Map, handle) == 8);
    assert!(libc::_IOWR::<Version>(DRM, VERSION) as u32 == 0xc0406400);
    assert!(libc::_IOWR::<Context>(DRM, CONTEXT_INIT) as u32 == 0xc010644b);
    assert!(libc::_IOWR::<Blob>(DRM, CREATE_BLOB) as u32 == 0xc030644a);
    assert!(libc::_IOWR::<Map>(DRM, MAP) as u32 == 0xc0106441);
};

unsafe fn request<T>(fd: &File, nr: u32, data: &mut T) -> io::Result<()> {
    let op = libc::_IOWR::<T>(DRM, nr);
    // SAFETY: callers pair each DRM number with its exact UAPI object and
    // keep any embedded user buffers live until this synchronous call returns.
    match unsafe { libc::ioctl(fd.as_raw_fd(), op, std::ptr::from_mut(data)) } {
        0 => Ok(()),
        -1 => Err(io::Error::last_os_error()),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

fn render_file() -> io::Result<File> {
    // The production launcher drops privileges before invoking the bridge.
    // SAFETY: these process identity queries have no pointer arguments.
    let ids = unsafe {
        [
            libc::getuid(),
            libc::geteuid(),
            libc::getgid(),
            libc::getegid(),
        ]
    };
    if ids != [65534; 4] {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let fd = File::options()
        .read(true)
        .write(true)
        .custom_flags(libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NOCTTY)
        .open("/dev/dri/renderD128")?;
    let meta = fd.metadata()?;
    if !meta.file_type().is_char_device() || meta.rdev() != libc::makedev(226, 128) {
        return Err(io::ErrorKind::InvalidData.into());
    }

    // A render minor alone does not identify the driver-private ioctl space.
    let mut name = [0u8; 32];
    let mut version = Version {
        name_len: name.len() as u64,
        name: name.as_mut_ptr() as u64,
        ..Version::default()
    };
    // SAFETY: name is writable for name_len; no date or description requested.
    unsafe { request(&fd, VERSION, &mut version)? };
    let expected = b"virtio_gpu";
    if version.name_len != expected.len() as u64 || &name[..expected.len()] != expected {
        return Err(io::ErrorKind::Unsupported.into());
    }
    Ok(fd)
}

pub(super) fn allocate() -> io::Result<(File, u32, u64)> {
    if !cfg!(all(
        target_arch = "aarch64",
        target_pointer_width = "64",
        target_endian = "little"
    )) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let fd = render_file()?;
    // drm_virtgpu_context_set_param: CAPSET_ID=Venus, NUM_RINGS=2.
    let params = [[1u64, 4], [2, 2]];
    let mut context = Context {
        num_params: params.len() as u32,
        pad: 0,
        ctx_set_params: params.as_ptr() as u64,
    };
    // SAFETY: two contiguous pairs of __u64, read only during CONTEXT_INIT.
    unsafe { request(&fd, CONTEXT_INIT, &mut context)? };
    let size = Capacity::Managed.bytes() as u64;
    let mut blob = Blob {
        blob_mem: HOST3D,
        blob_flags: MAPPABLE,
        size,
        ..Blob::default()
    };
    // SAFETY: no embedded command or external blob ID, only output handles.
    unsafe { request(&fd, CREATE_BLOB, &mut blob)? };
    if blob.bo_handle == 0
        || blob.res_handle == 0
        || blob.size != size
        || blob.blob_mem != HOST3D
        || blob.blob_flags != MAPPABLE
        || blob.blob_id != 0
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut map = Map {
        handle: blob.bo_handle,
        ..Map::default()
    };
    // SAFETY: DRM MAP takes the file-local GEM handle, not the host resource ID.
    unsafe { request(&fd, MAP, &mut map)? };
    if map.handle != blob.bo_handle || map.offset == 0 || map.offset > i64::MAX as u64 - size {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok((fd, blob.res_handle, map.offset))
}
