//! Receive game frames directly into bounded, unified-memory input slots.
//! Never import a guest handle or publish an incomplete receive.
use super::*;
use std::ops::{Deref, DerefMut};

const SLOTS: usize = IN_FLIGHT + 2; // GPU readers, retained CPU base and next receive
const MIN_DIRECT: usize = 128 << 10;

struct Allocation(Metal<dyn MTLBuffer>);

// Only contents() is accessed on both threads. The lane writes an exclusive
// allocation, then hands it to immutable CPU/GPU readers. The pool cannot
// republish it until the last Image and command-completion hold are gone.
unsafe impl Send for Allocation {}
unsafe impl Sync for Allocation {}

pub struct ReceivePool {
    device: Option<Metal<dyn MTLDevice>>,
    slots: [Option<Arc<Allocation>>; SLOTS],
}

impl ReceivePool {
    pub fn new(enabled: bool) -> Self {
        let device = if enabled {
            autoreleasepool(|_| {
                // Create returns an owned reference.
                unsafe { Retained::from_raw(MTLCreateSystemDefaultDevice()) }
                    .filter(|d| d.hasUnifiedMemory())
            })
        } else {
            None
        };
        Self {
            device,
            slots: Default::default(),
        }
    }

    pub fn allocate(&mut self, len: usize, replaces: bool) -> ReceivePixels {
        if replaces
            && (MIN_DIRECT..=MAX_BYTES).contains(&len)
            && let Some(slot) = self.take(len)
        {
            return ReceivePixels(Backing::Slot(slot));
        }
        ReceivePixels(Backing::Cpu(vec![0; len]))
    }

    fn take(&mut self, len: usize) -> Option<Arc<Allocation>> {
        let device = self.device.as_ref()?;
        let mut free = None;
        for (i, entry) in self.slots.iter_mut().enumerate() {
            if let Some(slot) = entry {
                if Arc::get_mut(slot).is_none() {
                    continue;
                }
                if slot.0.length() == len {
                    return Some(slot.clone());
                }
            }
            free.get_or_insert(i);
        }
        let entry = &mut self.slots[free?];
        *entry = None;
        let buffer = autoreleasepool(|_| {
            device
                .newBufferWithLength_options(len, MTLResourceOptions::MTLResourceStorageModeShared)
        })?;
        if buffer.length() != len {
            return None;
        }
        // A Read implementation may inspect its target before initializing it.
        unsafe { buffer.contents().cast::<u8>().as_ptr().write_bytes(0, len) };
        let slot = Arc::new(Allocation(buffer));
        *entry = Some(slot.clone());
        Some(slot)
    }
}

impl cocoa_way_core::raster::ReceiveStorage<ReceivePixels> for &mut ReceivePool {
    fn allocate(&mut self, bytes: usize, replaces: bool) -> ReceivePixels {
        ReceivePool::allocate(self, bytes, replaces)
    }

    fn spare(
        &mut self,
        base: &ReceivePixels,
        busy: bool,
        large_band: bool,
    ) -> Option<ReceivePixels> {
        if !(MIN_DIRECT..=MAX_BYTES).contains(&base.len())
            || (!busy && !large_band && matches!(base.0, Backing::Slot(_)))
        {
            return None;
        }
        self.take(base.len())
            .map(|s| ReceivePixels(Backing::Slot(s)))
    }
}

enum Backing {
    Slot(Arc<Allocation>),
    Cpu(Vec<u8>),
}

pub struct ReceivePixels(Backing);

impl Default for ReceivePixels {
    fn default() -> Self {
        Self(Backing::Cpu(Vec::new()))
    }
}

impl Deref for ReceivePixels {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match &self.0 {
            Backing::Cpu(data) => data,
            // An Image lease keeps the slot out of circulation.
            Backing::Slot(s) => unsafe {
                std::slice::from_raw_parts(s.0.contents().cast::<u8>().as_ptr(), s.0.length())
            },
        }
    }
}

impl DerefMut for ReceivePixels {
    fn deref_mut(&mut self) -> &mut [u8] {
        match &mut self.0 {
            Backing::Cpu(data) => data,
            // Only the receive thread has &mut. In-flight reads retain the outer
            // Arc, so Arc::make_mut makes a private CPU copy before a delta.
            Backing::Slot(s) => unsafe {
                std::slice::from_raw_parts_mut(s.0.contents().cast::<u8>().as_ptr(), s.0.length())
            },
        }
    }
}

impl Clone for ReceivePixels {
    fn clone(&self) -> Self {
        Self(Backing::Cpu(self.to_vec()))
    }
}

impl UploadSource for ReceivePixels {
    fn direct(image: &Image<Self>) -> Option<&Arc<ReceivePixels>> {
        matches!(image.backing().0, Backing::Slot(_)).then_some(image.backing())
    }
}

impl ReceivePixels {
    pub(super) fn input<'a>(
        owner: &'a Arc<Self>,
        device: &ProtocolObject<dyn MTLDevice>,
        image: &Raster<'_>,
    ) -> Option<&'a ProtocolObject<dyn MTLBuffer>> {
        let Backing::Slot(slot) = &owner.0 else {
            return None;
        };
        if !std::ptr::eq::<[u8]>(&***owner, image.bytes) || !std::ptr::eq(&*slot.0.device(), device)
        {
            return None;
        }
        Some(&slot.0)
    }

    #[cfg(feature = "linear-game")]
    pub(super) fn sample(
        owner: &Arc<Self>,
        device: &ProtocolObject<dyn MTLDevice>,
        image: &Raster<'_>,
    ) -> Option<FramePixels> {
        // input proves this is the entire completed host allocation, starting
        // at offset zero. Never construct a view over arbitrary raster bytes.
        let buffer = Self::input(owner, device, image)?;
        let format = MTLPixelFormat::BGRA8Unorm;
        if !device.supportsFamily(MTLGPUFamily::Apple7)
            || buffer.storageMode() != MTLStorageMode::Shared
        {
            return None;
        }
        let alignment = device.minimumLinearTextureAlignmentForPixelFormat(format);
        let pitch = image.desc.stride as usize;
        let Size { w, h } = image.desc.pixels;
        if pitch != w as usize * 4 || pitch.checked_mul(h as usize)? != buffer.length() {
            return None;
        }
        // Preserve the actual window and input coordinates even with an
        // odd border width. A buffer read requires only texel alignment.
        if alignment == 0 || !pitch.is_multiple_of(alignment) {
            let Backing::Slot(slot) = &owner.0 else {
                return None;
            };
            return Some(FramePixels::Packed(slot.0.clone(), owner.clone()));
        }
        // SAFETY: try_upload validated both extents and the packed byte count.
        // SAFETY: try_upload validated both extents and the packed byte count.
        let desc = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                format, w as usize, h as usize, false,
            )
        };
        desc.setStorageMode(MTLStorageMode::Shared);
        desc.setUsage(MTLTextureUsage::ShaderRead);
        desc.setAllowGPUOptimizedContents(false);
        if image.desc.format == Format::Xrgb8888 {
            desc.setSwizzle(MTLTextureSwizzleChannels {
                red: MTLTextureSwizzle::Red,
                green: MTLTextureSwizzle::Green,
                blue: MTLTextureSwizzle::Blue,
                alpha: MTLTextureSwizzle::One,
            });
        }
        let texture = buffer.newTextureWithDescriptor_offset_bytesPerRow(&desc, 0, pitch)?;
        (texture.swizzle() == desc.swizzle()).then(|| FramePixels::Linear(texture, owner.clone()))
    }

    pub(super) fn pin(owner: &Arc<Self>, command: &ProtocolObject<dyn MTLCommandBuffer>) {
        // The command can outlive the window. Retain CPU ownership too, not
        // just Metal's buffer reference, until the GPU has stopped reading.
        let hold = std::sync::Mutex::new(Some(owner.clone()));
        let completed =
            block2::RcBlock::new(move |_: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
                if let Ok(mut held) = hold.lock() {
                    held.take();
                }
            });
        unsafe { command.addCompletedHandler(NonNull::from(&*completed).as_ptr()) };
    }
}
