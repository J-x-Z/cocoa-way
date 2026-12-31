//! One ordered, untransformed surface per receiver on Apple silicon. Upload
//! alone is never a presentation, release fence or scanout signal. The optional
//! `present` feature renders a root and up to eight same-queue overlays
//! into an application-supplied Metal drawable.
//! Accepts packed XRGB/ARGB8888 up to 8 MiB (9 MiB for game sessions)
//! and 4096 pixels per edge.

use cocoa_way_core::{Buffer, Damage, Format, Key, MAX_DAMAGE, Rect, Size, Storage, raster::Image};
use cocoa_way_kernels::{BufferDamage, DamagePlan, MAX_INPUTS, REGIONS};
use objc2::{
    rc::{Retained, autoreleasepool},
    runtime::ProtocolObject,
};
use objc2_foundation::NSString;
use objc2_metal::*;
use std::{mem::size_of_val, ptr::NonNull, sync::Arc};

pub use std::io::{Error, ErrorKind, Result};

#[cfg(feature = "game-session")]
mod shared;
#[cfg(feature = "game-session")]
pub use shared::{ReceivePixels, ReceivePool};

/// Static dispatch: the ordinary viewer never allocates shared receive slots.
pub trait UploadSource: std::ops::Deref<Target = [u8]> + Sized {
    #[cfg(feature = "game-session")]
    #[doc(hidden)]
    fn direct(_image: &Image<Self>) -> Option<&Arc<ReceivePixels>> {
        None
    }
}
impl UploadSource for Vec<u8> {}

#[cfg(feature = "late-latch")]
mod latch;
#[cfg(feature = "late-latch")]
pub use latch::{FrameLatch, LatchPoll};

#[cfg(feature = "present")]
mod present;
#[cfg(feature = "present")]
pub use present::{Overlay, Presentation, viewport as fitted_viewport};

// Wine can add the non-client area outside a 1920x1080 swapchain. Keep
// receive slots and GPU uploads on the same bounded per-image budget.
#[cfg(feature = "game-session")]
const MAX_BYTES: usize = 2048 * 1152 * 4;
#[cfg(not(feature = "game-session"))]
const MAX_BYTES: usize = 8 << 20;
const MAX_EDGE: u32 = 4096;
const IN_FLIGHT: usize = 3;
type Metal<T> = Retained<ProtocolObject<T>>;

const KERNEL: &str = r#"
#include <metal_stdlib>
using namespace metal;
struct Patch { uint x, y, width, first, opaque; };
kernel void upload(device const uchar4 *src [[buffer(0)]],
                   constant Patch &p [[buffer(1)]],
                   texture2d<float, access::write> dst [[texture(0)]],
                   uint2 i [[thread_position_in_grid]]) {
    uchar4 bgra = src[p.first + i.y * p.width + i.x];
    if (p.opaque) bgra.a = 255;
    dst.write(float4(bgra.bgra) / 255.0f, uint2(p.x, p.y) + i);
}
"#;

#[derive(Debug, Clone, Copy)]
pub struct Submission {
    pub serial: u64,
    /// Pixel bytes copied into Metal staging, not command metadata or readback.
    pub uploaded_bytes: usize,
    /// Pixel bytes read by Metal directly from a completed host receive.
    pub shared_bytes: usize,
}

#[derive(Debug)]
pub struct Readback {
    pub serial: u64,
    pub width: u32,
    pub height: u32,
    /// Top to bottom, tightly packed, premultiplied BGRA8.
    pub bgra: Vec<u8>,
    /// GPU command duration, excluding CPU readback. None for no work or no timing.
    pub gpu_ns: Option<u64>,
}

#[derive(Default)]
struct Slot {
    upload: Option<Metal<dyn MTLBuffer>>,
    command: Option<Metal<dyn MTLCommandBuffer>>,
}

enum FramePixels {
    Uploaded(Metal<dyn MTLTexture>),
    #[cfg(feature = "linear-game")]
    Linear(Metal<dyn MTLTexture>, Arc<ReceivePixels>),
    #[cfg(feature = "linear-game")]
    Packed(Metal<dyn MTLBuffer>, Arc<ReceivePixels>),
}

impl FramePixels {
    #[cfg(feature = "linear-game")]
    fn lease(&self) -> Option<&Arc<ReceivePixels>> {
        match self {
            Self::Uploaded(_) => None,
            Self::Linear(_, owner) | Self::Packed(_, owner) => Some(owner),
        }
    }

    #[cfg(test)]
    fn texture(&self) -> &Metal<dyn MTLTexture> {
        match self {
            Self::Uploaded(tex) => tex,
            #[cfg(feature = "linear-game")]
            Self::Linear(tex, _) => tex,
            #[cfg(feature = "linear-game")]
            Self::Packed(..) => panic!("expected a texture"),
        }
    }
}

struct Frame {
    key: Key,
    desc: Buffer,
    pixels: FramePixels,
    slot: Option<usize>,
    reserved: Option<Arc<Blocked>>,
}

struct Blocked {
    serial: u64,
    // Identity only, never dereferenced. The viewer keeps the receiver
    // credit (and therefore this allocation) until it submits or abandons.
    pixels: usize,
    damage: Damage,
}

/// One per admitted update. Keep with the immutable image until staged, or
/// drop to abandon the update. A fresh token cannot use a reserved base.
#[derive(Default)]
pub struct UploadRetry(Option<Arc<Blocked>>);

pub struct MetalReceiver {
    device: Metal<dyn MTLDevice>,
    queue: Metal<dyn MTLCommandQueue>,
    pipeline: Metal<dyn MTLComputePipelineState>,
    slots: [Slot; IN_FLIGHT],
    frame: Option<Frame>,
    serial: u64,
    #[cfg(feature = "linear-game")]
    linear_game_frames: u64,
    #[cfg(feature = "linear-game")]
    packed_game_frames: u64,
    #[cfg(feature = "present")]
    presenter: Option<present::Presenter>,
}

/// Pixels borrowed only for synchronous staging. A Wayland SHM snapshot
/// must not need a second, owned copy just to enter the same upload path.
#[derive(Clone, Copy)]
pub struct Raster<'a> {
    pub key: Key,
    pub serial: u64,
    pub desc: Buffer,
    pub bytes: &'a [u8],
}

impl<'a, P: UploadSource> From<&'a Image<P>> for Raster<'a> {
    fn from(image: &'a Image<P>) -> Self {
        Self {
            key: image.key,
            serial: image.serial,
            desc: image.desc,
            bytes: image.bytes(),
        }
    }
}

fn validate(image: &Raster<'_>, damage: &Damage) -> Result<()> {
    let d = image.desc;
    let size = d.pixels;
    if image.key.id == 0
        || image.key.generation == 0
        || !matches!(d.format, Format::Xrgb8888 | Format::Argb8888)
        || d.storage != Storage::Copy
        || size.w.max(size.h) > MAX_EDGE
        || d.stride != size.w * 4
        || d.byte_len() != Ok(image.bytes.len())
        || image.bytes.len() > MAX_BYTES
    {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            format!(
                "invalid raster image: {}x{}, stride {}, {} bytes (limit {MAX_BYTES})",
                size.w,
                size.h,
                d.stride,
                image.bytes.len()
            ),
        ));
    }
    if let Damage::Pixels(rects) = damage
        && (rects.len() > MAX_DAMAGE || rects.iter().any(|&r| r.clip(size) != Some(r)))
    {
        return Err(Error::new(ErrorKind::InvalidInput, "invalid damage"));
    }
    Ok(())
}

// Image holds the retained, fully applied contents (including any overlap).
// Merge only if that saves dispatches without buying them with extra traffic.
fn compact_regions<'a>(
    input: &'a [Rect],
    size: Size,
    bytes: usize,
    output: &'a mut [Rect; REGIONS],
) -> (&'a [Rect], usize) {
    if input.len() < 2 || input.len() > MAX_INPUTS || cocoa_way_kernels::engine() == "rust" {
        return (input, bytes);
    }
    let mut batch = [BufferDamage::default(); MAX_INPUTS];
    for (to, r) in batch.iter_mut().zip(input) {
        *to = BufferDamage {
            x: r.x,
            y: r.y,
            width: r.w as i32,
            height: r.h as i32,
        };
    }
    let (w, h) = (size.w as i32, size.h as i32);
    let plan = DamagePlan::build(&batch[..input.len()], w, h);
    if plan.is_empty() || plan.regions().len() >= input.len() {
        return (input, bytes);
    }
    let Some(merged) = plan.packed_len(w, h).filter(|&n| n <= bytes) else {
        return (input, bytes);
    };
    for (to, r) in output.iter_mut().zip(plan.regions()) {
        *to = Rect {
            x: r.x,
            y: r.y,
            w: r.width as u32,
            h: r.height as u32,
        };
    }
    (&output[..plan.regions().len()], merged)
}

fn grid(w: u32, h: u32) -> MTLSize {
    MTLSize {
        width: w as usize,
        height: h as usize,
        depth: 1,
    }
}

impl MetalReceiver {
    pub fn new() -> Result<Self> {
        autoreleasepool(|_| {
            // The Create function transfers a retained device, or null.
            let device = unsafe { Retained::from_raw(MTLCreateSystemDefaultDevice()) }
                .filter(|d| d.hasUnifiedMemory())
                .ok_or_else(|| Error::new(ErrorKind::Unsupported, "need unified-memory Metal"))?;
            let queue = device
                .newCommandQueue()
                .ok_or(Error::other("Metal queue"))?;
            let lib = device
                .newLibraryWithSource_options_error(&NSString::from_str(KERNEL), None)
                .map_err(|e| Error::other(e.localizedDescription().to_string()))?;
            let function = lib
                .newFunctionWithName(&NSString::from_str("upload"))
                .ok_or(Error::other("Metal upload kernel"))?;
            let pipeline = device
                .newComputePipelineStateWithFunction_error(&function)
                .map_err(|e| Error::other(e.localizedDescription().to_string()))?;
            Ok(Self {
                device,
                queue,
                pipeline,
                slots: Default::default(),
                frame: None,
                serial: 0,
                #[cfg(feature = "linear-game")]
                linear_game_frames: 0,
                #[cfg(feature = "linear-game")]
                packed_game_frames: 0,
                #[cfg(feature = "present")]
                presenter: None,
            })
        })
    }

    /// Full snapshots accepted as linear textures on this receiver. Redraws,
    /// GPU completions and display feedback do not increment this counter.
    #[cfg(feature = "linear-game")]
    pub fn linear_game_frames(&self) -> u64 {
        self.linear_game_frames
    }

    #[cfg(feature = "linear-game")]
    pub fn packed_game_frames(&self) -> u64 {
        self.packed_game_frames
    }

    fn texture(&self, size: Size) -> Result<Metal<dyn MTLTexture>> {
        let desc = unsafe { MTLTextureDescriptor::new() };
        desc.setTextureType(MTLTextureType::MTLTextureType2D);
        desc.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        desc.setStorageMode(MTLStorageMode::Shared);
        let usage = MTLTextureUsage::ShaderWrite;
        #[cfg(feature = "present")]
        let usage = usage | MTLTextureUsage::ShaderRead;
        desc.setUsage(usage);
        // The validated dimensions are nonzero and capped before allocation.
        unsafe {
            desc.setWidth(size.w as usize);
            desc.setHeight(size.h as usize);
        }
        self.device
            .newTextureWithDescriptor(&desc)
            .ok_or_else(|| Error::other("Metal output texture"))
    }

    // Check all commands, not just the latest: a failed earlier patch would
    // invalidate the base used by every later partial submission.
    fn available(&mut self) -> Result<Option<usize>> {
        let mut free = None;
        for (i, slot) in self.slots.iter_mut().enumerate() {
            match slot.command.as_ref().map(|c| c.status()) {
                Some(MTLCommandBufferStatus::Error) => {
                    slot.command = None;
                    return Err(Error::other("Metal upload command failed"));
                }
                None | Some(MTLCommandBufferStatus::Completed) if free.is_none() => free = Some(i),
                _ => {}
            }
        }
        Ok(free)
    }

    /// Submit each new retained image in order; pass Full after skipping damage.
    /// No CPU wait for completion. On WouldBlock retry with the latest image.
    /// Any error invalidates readback and forces a full refresh on recovery.
    pub fn submit(&mut self, image: &Image, damage: &Damage) -> Result<Submission> {
        self.submit_raster(image.into(), damage)
    }

    /// Same serial, format, size and damage contract as `submit`.
    pub fn submit_raster(&mut self, image: Raster<'_>, damage: &Damage) -> Result<Submission> {
        self.try_upload(
            image,
            damage,
            None,
            #[cfg(feature = "game-session")]
            None,
        )?
        .ok_or_else(|| ErrorKind::WouldBlock.into())
    }

    /// Like `submit`, but Ok(None) reserves the last texture for an exact
    /// retry. Hold receiver credit and retry with the same image, damage
    /// and token. Abandoning or replacing a blocked update forces Full.
    pub fn poll_ordered<P: UploadSource>(
        &mut self,
        image: &Image<P>,
        damage: &Damage,
        retry: &mut UploadRetry,
    ) -> Result<Option<Submission>> {
        self.try_upload(
            image.into(),
            damage,
            Some(retry),
            #[cfg(feature = "game-session")]
            P::direct(image),
        )
    }

    fn try_upload(
        &mut self,
        image: Raster<'_>,
        damage: &Damage,
        mut ordered: Option<&mut UploadRetry>,
        #[cfg(feature = "game-session")] source: Option<&Arc<ReceivePixels>>,
    ) -> Result<Option<Submission>> {
        autoreleasepool(|_| {
            let retry = ordered.as_mut().and_then(|r| r.0.take());
            let previous = self
                .frame
                .take()
                .filter(|old| match (&old.reserved, &retry) {
                    (None, None) => true,
                    (Some(base), Some(ticket)) => {
                        Arc::ptr_eq(base, ticket)
                            && ticket.serial == image.serial
                            && ticket.pixels == image.bytes.as_ptr().addr()
                            && ticket.damage == *damage
                            && old.key == image.key
                            && old.desc == image.desc
                    }
                    _ => false,
                });
            validate(&image, damage)?;
            if image.serial <= self.serial {
                return Err(Error::new(ErrorKind::InvalidInput, "stale image serial"));
            }
            let free = self.available()?;
            let size = image.desc.pixels;
            let full = [size.rect()];
            #[cfg(feature = "linear-game")]
            if let Some(owner) = source
                && (matches!(damage, Damage::Full)
                    || matches!(damage, Damage::Pixels(rs) if rs.as_slice() == full))
                && let Some(pixels) = ReceivePixels::sample(owner, &self.device, &image)
            {
                if matches!(pixels, FramePixels::Packed(..)) {
                    self.packed_game_frames += 1;
                } else {
                    self.linear_game_frames += 1;
                }
                self.frame = Some(Frame {
                    key: image.key,
                    desc: image.desc,
                    pixels,
                    slot: None,
                    reserved: None,
                });
                self.serial = image.serial;
                return Ok(Some(Submission {
                    serial: self.serial,
                    uploaded_bytes: 0,
                    shared_bytes: image.bytes.len(),
                }));
            }
            let rects = match (damage, &previous) {
                (Damage::Pixels(rs), Some(old))
                    if old.key == image.key && old.desc == image.desc =>
                {
                    rs.as_slice()
                }
                _ => &full,
            };
            let slot = if rects.is_empty() {
                None
            } else if let Some(i) = free {
                Some(i)
            } else {
                if let Some(token) = ordered {
                    let ticket = retry.filter(|_| previous.is_some()).unwrap_or_else(|| {
                        Arc::new(Blocked {
                            serial: image.serial,
                            pixels: image.bytes.as_ptr().addr(),
                            damage: damage.clone(),
                        })
                    });
                    if let Some(mut old) = previous
                        && old.key == image.key
                        && old.desc == image.desc
                    {
                        old.reserved = Some(Arc::clone(&ticket));
                        self.frame = Some(old);
                    }
                    token.0 = Some(ticket);
                }
                return Ok(None);
            };
            // Keep the previous lease through backpressure or empty damage,
            // but never patch it. The new Image already includes every delta.
            #[cfg(feature = "linear-game")]
            let (rects, previous) = if slot.is_some()
                && previous
                    .as_ref()
                    .is_some_and(|f| f.pixels.lease().is_some())
            {
                (full.as_slice(), None)
            } else {
                (rects, previous)
            };
            // Two successive updates can cover the same large viewport. Merge
            // before capping, otherwise a repeated rectangle forces full staging.
            let total: usize = rects.iter().map(|r| (r.w * r.h * 4) as usize).sum();
            let mut compact = [size.rect(); REGIONS];
            let (rects, bytes) = compact_regions(rects, size, total, &mut compact);
            let (rects, uploaded_bytes) = if bytes > image.bytes.len() {
                (full.as_slice(), image.bytes.len())
            } else {
                (rects, bytes)
            };
            let pixels = match previous {
                Some(old) if old.desc.pixels == size => old.pixels,
                _ => FramePixels::Uploaded(self.texture(size)?),
            };
            let mut shared_bytes = 0;
            if let Some(i) = slot {
                let texture = match &pixels {
                    FramePixels::Uploaded(tex) => tex,
                    #[cfg(feature = "linear-game")]
                    _ => return Err(Error::other("cannot patch a shared frame")),
                };
                let direct = self.encode(
                    i,
                    &image,
                    rects,
                    uploaded_bytes,
                    texture,
                    #[cfg(feature = "game-session")]
                    source,
                )?;
                if direct {
                    shared_bytes = uploaded_bytes;
                }
            }
            self.frame = Some(Frame {
                key: image.key,
                desc: image.desc,
                pixels,
                slot,
                reserved: None,
            });
            self.serial = image.serial;
            Ok(Some(Submission {
                serial: self.serial,
                uploaded_bytes: uploaded_bytes - shared_bytes,
                shared_bytes,
            }))
        })
    }

    fn encode(
        &mut self,
        index: usize,
        image: &Raster<'_>,
        rects: &[Rect],
        bytes: usize,
        texture: &ProtocolObject<dyn MTLTexture>,
        #[cfg(feature = "game-session")] source: Option<&Arc<ReceivePixels>>,
    ) -> Result<bool> {
        let slot = &mut self.slots[index];
        #[cfg(feature = "game-session")]
        let direct = source.and_then(|owner| ReceivePixels::input(owner, &self.device, image));
        #[cfg(not(feature = "game-session"))]
        let direct: Option<&ProtocolObject<dyn MTLBuffer>> = None;
        let upload = match direct {
            Some(buffer) => buffer,
            None => Self::stage(&self.device, slot, bytes, image, rects)?,
        };
        let command = self
            .queue
            .commandBuffer()
            .ok_or_else(|| Error::other("Metal command"))?;
        let encoder = command
            .computeCommandEncoder()
            .ok_or_else(|| Error::other("Metal encoder"))?;
        encoder.setComputePipelineState(&self.pipeline);
        // The retained command keeps both resources alive. Only this serial
        // queue writes the tracked texture; the CPU never updates it in place.
        unsafe {
            encoder.setBuffer_offset_atIndex(Some(upload), 0, 0);
            encoder.setTexture_atIndex(Some(texture), 0);
        }
        let opaque = u32::from(image.desc.format == Format::Xrgb8888);
        let mut first = 0;
        for r in rects {
            let (x, y) = (r.x as u32, r.y as u32);
            // Shared snapshots are already laid out in surface coordinates.
            // Only the packed staging path advances by the previous area.
            let patch = if direct.is_some() {
                let pitch = image.desc.pixels.w;
                [x, y, pitch, y * pitch + x, opaque]
            } else {
                [x, y, r.w, first, opaque]
            };
            // setBytes copies the five uint fields of Patch before returning.
            unsafe {
                encoder.setBytes_length_atIndex(
                    NonNull::from(&patch).cast(),
                    size_of_val(&patch),
                    1,
                );
            }
            encoder.dispatchThreads_threadsPerThreadgroup(grid(r.w, r.h), grid(16, 8));
            first += r.w * r.h;
        }
        encoder.endEncoding();
        #[cfg(feature = "game-session")]
        if let Some(owner) = source.filter(|_| direct.is_some()) {
            ReceivePixels::pin(owner, &command);
        }
        command.commit();
        slot.command = Some(command);
        Ok(direct.is_some())
    }

    fn stage<'a>(
        device: &ProtocolObject<dyn MTLDevice>,
        slot: &'a mut Slot,
        bytes: usize,
        image: &Raster<'_>,
        rects: &[Rect],
    ) -> Result<&'a ProtocolObject<dyn MTLBuffer>> {
        if slot.upload.as_ref().is_none_or(|b| b.length() < bytes) {
            slot.upload = device.newBufferWithLength_options(
                bytes,
                MTLResourceOptions::MTLResourceStorageModeShared,
            );
        }
        let upload = slot
            .upload
            .as_ref()
            .ok_or_else(|| Error::other("Metal staging buffer"))?;
        // Exclusive until commit: this slot is new or its command has completed.
        let dst = unsafe {
            std::slice::from_raw_parts_mut(upload.contents().cast::<u8>().as_ptr(), bytes)
        };
        let stride = image.desc.stride as usize;
        let mut next = 0;
        for r in rects {
            let start = r.y as usize * stride + r.x as usize * 4;
            let row = r.w as usize * 4;
            let end = next + row * r.h as usize;
            if row == stride {
                dst[next..end].copy_from_slice(&image.bytes[start..start + end - next]);
            } else {
                for (to, from) in dst[next..end]
                    .chunks_exact_mut(row)
                    .zip(image.bytes[start..].chunks(stride))
                {
                    to.copy_from_slice(&from[..row]);
                }
            }
            next = end;
        }

        Ok(upload)
    }

    /// Test only. Wait for every outstanding writer and read the latest
    /// offscreen texture, not the retained raster bytes.
    pub fn readback_blocking(&mut self) -> Result<Readback> {
        autoreleasepool(|_| {
            let frame = self.frame.take().ok_or(ErrorKind::NotFound)?;
            for cmd in self.slots.iter().filter_map(|s| s.command.as_ref()) {
                // Only committed commands are stored in slots.
                unsafe { cmd.waitUntilCompleted() };
            }
            self.available()?;
            let gpu_ns = frame.slot.and_then(|i| {
                let command = self.slots[i].command.as_ref()?;
                let (start, end) = unsafe { (command.GPUStartTime(), command.GPUEndTime()) };
                (start > 0.0 && end > start && end.is_finite())
                    .then(|| ((end - start) * 1e9).round() as u64)
            });
            let Size { w, h } = frame.desc.pixels;
            let stride = frame.desc.stride as usize;
            let mut bgra = vec![0; stride * h as usize];
            let region = MTLRegion {
                origin: MTLOrigin { x: 0, y: 0, z: 0 },
                size: grid(w, h),
            };
            // Shared snapshots already hold the original BGRA bytes. Only
            // the compute path has a separate, writable texture to read back.
            match &frame.pixels {
                // SAFETY: no pending writers, exactly one BGRA8 mip.
                FramePixels::Uploaded(texture) => unsafe {
                    texture.getBytes_bytesPerRow_fromRegion_mipmapLevel(
                        NonNull::from(bgra.as_mut_slice()).cast(),
                        stride,
                        region,
                        0,
                    );
                },
                #[cfg(feature = "linear-game")]
                FramePixels::Linear(_, owner) | FramePixels::Packed(_, owner) => {
                    bgra.copy_from_slice(owner);
                }
            }
            #[cfg(feature = "linear-game")]
            if frame.pixels.lease().is_some() && frame.desc.format == Format::Xrgb8888 {
                for pixel in bgra.chunks_exact_mut(4) {
                    pixel[3] = 255;
                }
            }
            self.frame = Some(frame);
            Ok(Readback {
                serial: self.serial,
                width: w,
                height: h,
                bgra,
                gpu_ns,
            })
        })
    }
}
