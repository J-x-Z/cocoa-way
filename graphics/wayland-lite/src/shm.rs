use std::{
    fs::File,
    io,
    os::unix::fs::FileExt,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
    protocol::{
        wl_buffer::WlBuffer,
        wl_shm::{self, Error, Format, WlShm},
        wl_shm_pool::{self, WlShmPool},
    },
};

use crate::State;

pub const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
const MAX_DIMENSION: u32 = 16_384;
// Scrollable clients such as foot reserve a sparse file and move their
// buffer within it. We retain the fd, not the mapping; reads and allocations
// remain bounded by the visible rectangle and MAX_FRAME_BYTES.
const MAX_POOL_BYTES: u64 = 512 * 1024 * 1024;
const MAX_POOLS: usize = 32;

/// Native-endian 32-bit words; ARGB alpha is premultiplied, XRGB is opaque.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    Argb8888,
    Xrgb8888,
}

pub(crate) struct Pool {
    shm: WlShm,
    file: File,
    size: AtomicU64,
}

impl Pool {
    fn grow(&self, size: i32) -> Result<(), Error> {
        let size = u64::try_from(size).map_err(|_| Error::InvalidStride)?;
        if size <= self.size.load(Ordering::Relaxed) || size > MAX_POOL_BYTES {
            return Err(Error::InvalidStride);
        }
        self.validate(size)?;
        self.size.store(size, Ordering::Relaxed);
        Ok(())
    }

    fn validate(&self, size: u64) -> Result<(), Error> {
        let meta = self.file.metadata().map_err(|_| Error::InvalidFd)?;
        if !meta.is_file() || meta.len() < size {
            return Err(Error::InvalidFd);
        }
        Ok(())
    }
}

pub(crate) struct Buffer {
    pool: Arc<Pool>,
    offset: u64,
    stride: u64,
    row: usize,
    len: usize,
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
}

impl Buffer {
    pub fn read_error(&self) {
        self.pool
            .shm
            .post_error(Error::InvalidFd, "unreadable shm backing file");
    }

    fn new(
        pool: &Arc<Pool>,
        offset: i32,
        width: i32,
        height: i32,
        stride: i32,
        format: WEnum<Format>,
    ) -> Result<Self, Error> {
        let format = match format {
            WEnum::Value(Format::Argb8888) => PixelFormat::Argb8888,
            WEnum::Value(Format::Xrgb8888) => PixelFormat::Xrgb8888,
            _ => return Err(Error::InvalidFormat),
        };
        let invalid = Error::InvalidStride;
        let offset = u64::try_from(offset).map_err(|_| invalid)?;
        let stride = u64::try_from(stride).map_err(|_| invalid)?;
        let width = u32::try_from(width).map_err(|_| invalid)?;
        let height = u32::try_from(height).map_err(|_| invalid)?;
        if !(1..=MAX_DIMENSION).contains(&width) || !(1..=MAX_DIMENSION).contains(&height) {
            return Err(invalid);
        }
        let row = (width as usize).checked_mul(4).ok_or(invalid)?;
        let len = row.checked_mul(height as usize).ok_or(invalid)?;
        let span = stride.checked_mul(u64::from(height)).ok_or(invalid)?;
        let end = offset.checked_add(span).ok_or(invalid)?;
        let size = pool.size.load(Ordering::Relaxed);
        if stride < row as u64 || len > MAX_FRAME_BYTES || end > size {
            return Err(invalid);
        }
        pool.validate(size)?;
        Ok(Self {
            pool: pool.clone(),
            offset,
            stride,
            row,
            len,
            width,
            height,
            format,
        })
    }

    pub fn snapshot(
        &self,
        region: Option<crate::Damage>,
        capture: &mut crate::Capture,
    ) -> io::Result<Vec<u8>> {
        self.pool
            .validate(self.pool.size.load(Ordering::Relaxed))
            .map_err(|_| io::Error::from(io::ErrorKind::UnexpectedEof))?;
        let (offset, row, len) = if let Some(d) = region {
            if d.width == 0
                || d.height == 0
                || d.width > self.width
                || d.height > self.height
                || d.x > self.width - d.width
                || d.y > self.height - d.height
            {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let offset = self.offset + u64::from(d.y) * self.stride + u64::from(d.x) * 4;
            let row = d.width as usize * 4;
            (offset, row, row * d.height as usize)
        } else {
            (self.offset, self.row, self.len)
        };
        let spare = region.is_none().then_some(capture);
        read_pixels(&self.pool.file, offset, self.stride, row, len, spare)
    }

    pub(crate) fn read_bands(
        &self,
        scratch: &mut [u8],
        consume: impl FnMut(usize, &[u8]),
    ) -> io::Result<()> {
        self.pool
            .validate(self.pool.size.load(Ordering::Relaxed))
            .map_err(|_| io::Error::from(io::ErrorKind::UnexpectedEof))?;
        bands(
            &self.pool.file,
            self.offset,
            self.stride,
            self.row,
            self.len,
            scratch,
            consume,
        )
    }
}

fn bands(
    file: &File,
    offset: u64,
    stride: u64,
    row: usize,
    len: usize,
    scratch: &mut [u8],
    mut consume: impl FnMut(usize, &[u8]),
) -> io::Result<()> {
    if scratch.len() < row {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let step = scratch.len() / row * row;
    for pos in (0..len).step_by(step) {
        let y = pos / row;
        let part = &mut scratch[..step.min(len - pos)];
        fill(file, offset + y as u64 * stride, stride, row, part)?;
        consume(y, part);
    }
    Ok(())
}

fn read_pixels(
    file: &File,
    offset: u64,
    stride: u64,
    row: usize,
    len: usize,
    spare: Option<&mut crate::Capture>,
) -> io::Result<Vec<u8>> {
    // Never let a small patch consume the spare or retain the capacity of
    // a previous desktop. Every byte is overwritten before publication.
    let spare = spare
        .filter(|_| crate::forward::SPARE_BYTES.contains(&len))
        .and_then(|capture| match &mut capture.layers {
            #[cfg(feature = "layer-lease")]
            Some(layers) => layers
                .take(len)
                .or_else(|| capture.spare.as_ref()?.try_recv().ok()),
            #[cfg(not(feature = "layer-lease"))]
            Some(layers) => layers.take(len),
            None => capture.spare.as_ref()?.try_recv().ok(),
        })
        .filter(|buf| buf.len() == len);
    let mut bytes = if let Some(full) = spare {
        full
    } else {
        let mut fresh = Vec::new();
        fresh.try_reserve_exact(len).map_err(io::Error::other)?;
        fresh.resize(len, 0);
        fresh
    };
    fill(file, offset, stride, row, &mut bytes)?;
    Ok(bytes)
}

fn fill(file: &File, offset: u64, stride: u64, row: usize, bytes: &mut [u8]) -> io::Result<()> {
    // A concurrent truncate after fstat yields a short pread, not a SIGBUS.
    if stride == row as u64 {
        file.read_exact_at(bytes, offset)?;
    } else {
        for (y, line) in bytes.chunks_exact_mut(row).enumerate() {
            // The entire padded span was checked at creation.
            file.read_exact_at(line, offset + y as u64 * stride)?;
        }
    }
    Ok(())
}

impl GlobalDispatch<WlShm, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlShm>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let shm = init.init(new, ());
        shm.format(Format::Argb8888);
        shm.format(Format::Xrgb8888);
    }
}

impl Dispatch<WlShm, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        shm: &WlShm,
        request: wl_shm::Request,
        _: &(),
        dh: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let wl_shm::Request::CreatePool { id, fd, size } = request {
            state.pools.retain(|pool| pool.strong_count() != 0);
            if state.pools.len() >= MAX_POOLS {
                return state.limit(dh, c"too many live shm pools");
            }
            let pool = Arc::new(Pool {
                shm: shm.clone(),
                file: File::from(fd),
                size: AtomicU64::new(0),
            });
            if let Err(error) = pool.grow(size) {
                return shm.post_error(error, "invalid shm pool size or backing file");
            }
            state.pools.push(Arc::downgrade(&pool));
            init.init(id, pool);
        }
    }
}

impl Dispatch<WlShmPool, Arc<Pool>> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlShmPool,
        request: wl_shm_pool::Request,
        pool: &Arc<Pool>,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_shm_pool::Request::CreateBuffer {
                id,
                offset,
                width,
                height,
                stride,
                format,
            } => match Buffer::new(pool, offset, width, height, stride, format) {
                Ok(buffer) => {
                    init.init(id, buffer);
                }
                Err(error) => pool
                    .shm
                    .post_error(error, "invalid shm buffer layout or format"),
            },
            wl_shm_pool::Request::Resize { size } => {
                if let Err(error) = pool.grow(size) {
                    pool.shm
                        .post_error(error, "shm resize requires a larger backed pool");
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WlBuffer, Buffer> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlBuffer,
        _: <WlBuffer as Resource>::Request,
        _: &Buffer,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::OpenOptions, sync::mpsc::sync_channel};

    #[test]
    fn bands_exclude_padding_and_stop_on_truncation() {
        let path = std::env::temp_dir().join(format!("cw-bands-{}", std::process::id()));
        let f = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        let bytes: Vec<u8> = (0..41).collect();
        f.write_all_at(&bytes, 0).unwrap();
        let mut chunks = vec![];
        bands(&f, 1, 8, 4, 20, &mut [0u8; 11], |y, p| {
            chunks.push((y, p.to_vec()))
        })
        .unwrap();
        assert_eq!(
            chunks,
            vec![
                (0, vec![1, 2, 3, 4, 9, 10, 11, 12]),
                (2, vec![17, 18, 19, 20, 25, 26, 27, 28]),
                (4, vec![33, 34, 35, 36])
            ]
        );
        let mut rows = 0;
        let err = bands(&f, 1, 4, 4, 20, &mut [0u8; 8], |_, p| {
            rows += p.len() / 4;
            f.set_len(11).unwrap();
        })
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
        assert_eq!(rows, 2);
    }

    #[cfg(feature = "game-session")]
    #[test]
    fn framed_game_recycles_storage_without_enabling_a_full_diff() {
        let (row, len) = (1928 * 4, 1928 * 1092 * 4);
        assert!(!crate::forward::REUSABLE.contains(&len));
        let path = std::env::temp_dir().join(format!("cw-canvas-{}", std::process::id()));
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        file.set_len(len as u64).unwrap();
        let spare = vec![0xcc; len];
        let ptr = spare.as_ptr();
        let (tx, rx) = sync_channel(1);
        tx.try_send(spare).unwrap();
        let mut capture = crate::Capture {
            spare: Some(rx),
            ..Default::default()
        };
        let fresh = read_pixels(&file, 0, row as u64, row, len, Some(&mut capture)).unwrap();
        assert_eq!(fresh.as_ptr(), ptr);
        assert!(fresh.iter().all(|&v| v == 0));
    }

    #[test]
    fn spare_is_bounded_and_never_exposes_a_short_read() {
        let len = 128 << 10;
        let path = std::env::temp_dir().join(format!("cw-spare-{}", std::process::id()));
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        let (tx, rx) = sync_channel(1);
        let mut capture = crate::Capture {
            spare: Some(rx),
            ..Default::default()
        };
        let spare = vec![0xcc; len];
        let ptr = spare.as_ptr();
        tx.try_send(spare).unwrap();
        file.write_all_at(&vec![0x11; len + 1024], 0).unwrap();
        assert_eq!(
            read_pixels(&file, 0, 8, 4, 8, Some(&mut capture)).unwrap(),
            [0x11; 8]
        );
        let frame = read_pixels(&file, 0, 1024, 1024, len, Some(&mut capture)).unwrap();
        assert_eq!(frame.as_ptr(), ptr);
        assert!(frame.iter().all(|&b| b == 0x11));
        tx.try_send(frame).unwrap();
        let resized = read_pixels(&file, 0, 1024, 1024, len + 1024, Some(&mut capture)).unwrap();
        assert_eq!(resized.len(), len + 1024);
        tx.try_send(resized).unwrap();
        file.set_len(len as u64).unwrap();
        assert_eq!(
            read_pixels(&file, 0, 1024, 1024, len + 1024, Some(&mut capture))
                .unwrap_err()
                .kind(),
            io::ErrorKind::UnexpectedEof
        );
        assert!(capture.spare.as_ref().unwrap().try_recv().is_err());

        // The tree source must never borrow the composed frame, even when
        // their sizes match. A padded pread overwrites every source byte.
        let mut layers = crate::subsurface::LayerSpare::default();
        let source = vec![0xaa; len];
        let ptr = source.as_ptr();
        layers.replace(Some(source), len);
        capture.layers = Some(layers);
        tx.try_send(vec![0x33; len]).unwrap();
        file.set_len(2 * len as u64).unwrap();
        let read = read_pixels(&file, 0, 2048, 1024, len, Some(&mut capture)).unwrap();
        assert_eq!(read.as_ptr(), ptr);
        assert!(read[..len / 2].iter().all(|&b| b == 0x11));
        assert!(read[len / 2..].iter().all(|&b| b == 0));
        capture.layers.as_mut().unwrap().replace(Some(read), len);
        file.set_len((len - 1) as u64).unwrap();
        assert_eq!(
            read_pixels(&file, 0, 1024, 1024, len, Some(&mut capture))
                .unwrap_err()
                .kind(),
            io::ErrorKind::UnexpectedEof
        );
        assert!(capture.layers.unwrap().take(len).is_none());
        assert_eq!(capture.spare.unwrap().try_recv().unwrap(), vec![0x33; len]);
    }
}
