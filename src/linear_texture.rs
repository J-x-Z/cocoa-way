//! Snapshot directly into a shader-readable allocation on unified memory.
//! A failed SHM read can damage this private candidate, never the current
//! image. No client mapping or forged lifetime participates in a Metal command.
use super::*;

pub(super) struct LinearStorage {
    buffer: Retained<ProtocolObject<dyn MTLBuffer>>,
    pitch: usize,
}

fn linear_layout(
    width: i32,
    height: i32,
    alignment: usize,
    max_buffer_length: usize,
) -> Option<(usize, usize)> {
    if !valid_texture_extent(width, height) || !alignment.is_power_of_two() {
        return None;
    }
    let row = width as usize * 4;
    let pitch = row.checked_next_multiple_of(alignment.max(4))?;
    let len = pitch.checked_mul(height as usize)?;
    // Padded rows may exceed the snapshot or device limit even if the
    // tightly packed source fits. Decline before charging or touching SHM.
    (pitch <= MAX_TEXTURE_SIDE as usize * 4 && len <= max_buffer_length.min(MAX_UPLOAD_BYTES))
        .then_some((pitch, len))
}

impl LinearStorage {
    pub(super) fn alignment(device: &ProtocolObject<dyn MTLDevice>) -> Option<usize> {
        if !cfg!(target_arch = "aarch64")
            || std::env::var_os("COCOA_WAY_METAL_UPLOAD").as_deref()
                == Some(std::ffi::OsStr::new("staged"))
            || !device.hasUnifiedMemory()
        {
            return None;
        }
        let align = device.minimumLinearTextureAlignmentForPixelFormat(MTLPixelFormat::BGRA8Unorm);
        (align > 0 && align.is_power_of_two()).then_some(align.max(4))
    }

    pub(super) fn capture(
        &mut self,
        source: &smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer,
        expected: (i32, i32, Format),
    ) -> Option<TextureAlpha> {
        let (bytes, pitch) = self.contents();
        crate::render::capture_linear(source, expected, bytes, pitch)
    }

    pub(super) fn contents(&mut self) -> (&mut [u8], usize) {
        // SAFETY: the containing slot is either freshly allocated or removed
        // from the idle alternates. No GPU reads and no live CPU slices.
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(
                self.buffer.contents().as_ptr().cast(),
                self.buffer.length(),
            )
        };
        (bytes, self.pitch)
    }

    pub(super) fn allocate(
        device: &ProtocolObject<dyn MTLDevice>,
        budget: &Arc<TextureBudget>,
        wake: &Arc<BudgetWake>,
        alignment: usize,
        width: i32,
        height: i32,
    ) -> Option<TextureResource> {
        let (pitch, len) = linear_layout(width, height, alignment, device.maxBufferLength())?;
        // Reserve a real second image, with no replacement credit. On pressure
        // the normal path can still update a writable current texture in place.
        let charge = len.checked_next_multiple_of(64 * 1024)?;
        let reservation = budget.try_reserve_replacing(charge, wake, None).ok()?;
        let buffer = device
            .newBufferWithLength_options(len, MTLResourceOptions::MTLResourceStorageModeShared)?;
        if buffer.allocatedSize() > reservation.bytes || buffer.length() != len {
            return None;
        }
        let desc = upload_descriptor(width, height)?;
        desc.setStorageMode(MTLStorageMode::Shared);
        let texture = buffer.newTextureWithDescriptor_offset_bytesPerRow(&desc, 0, pitch)?;
        Some(TextureResource {
            texture,
            width,
            height,
            reservation,
            linear: Some(Rc::new(Self { buffer, pitch })),
            missing: Cell::new(DamagePlan::default()),
        })
    }
}

impl MetalRenderer {
    pub(super) fn linear_target(
        &self,
        entry: Option<&mut CachedTexture>,
        w: i32,
        h: i32,
    ) -> Option<TextureResource> {
        let alignment = self.linear_alignment?;
        // Tiny menus, thin strips and cursor surfaces don't need a second
        // resident allocation. Avoid pathological row padding as well.
        if w < 128 || i64::from(w) * i64::from(h) < 65536 {
            return None;
        }
        if let Some(entry) = entry {
            if let Some(spare) = entry
                .textures
                .take_idle_alternate(|s| s.linear.is_some() && s.width == w && s.height == h)
            {
                return Some(spare);
            }
            if !entry.textures.has_room() {
                return None;
            }
        }
        LinearStorage::allocate(
            &self.device,
            &self.texture_budget,
            &self.budget_wake,
            alignment,
            w,
            h,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_layout_checks_alignment_and_padded_device_extent() {
        let len = 4096 * 173;
        assert_eq!(linear_layout(1022, 173, 256, len), Some((4096, len)));
        assert_eq!(linear_layout(1022, 173, 256, len - 1), None);
        for alignment in [0, 3, usize::MAX] {
            assert_eq!(linear_layout(1022, 173, alignment, len), None);
        }
        assert_eq!(
            linear_layout(8192, 8192, 256, usize::MAX),
            Some((32768, MAX_UPLOAD_BYTES))
        );
        // The source fits by four bytes. A padded linear copy does not.
        assert!(valid_texture_extent(8191, 8193));
        assert_eq!(linear_layout(8191, 8193, 256, usize::MAX), None);
    }

    #[cfg(target_arch = "aarch64")]
    #[test]
    #[ignore = "explicit opt-in: buffer-backed Metal textures on Apple silicon"]
    fn headless_metal_republished_spare_clears_damage_and_survives_resize_readers() {
        objc2::rc::autoreleasepool(|_| {
            let device = unsafe {
                Retained::<ProtocolObject<dyn MTLDevice>>::from_raw(MTLCreateSystemDefaultDevice())
            }
            .expect("Metal device required");
            let alignment =
                device.minimumLinearTextureAlignmentForPixelFormat(MTLPixelFormat::BGRA8Unorm);
            let budget = TextureBudget::shared();
            let wake = BudgetWake::new(|| {});
            let (w, h) = (1022, 173);
            let full = DamagePlan::full(w, h);
            let mut versions = TextureVersions::new();
            for _ in 0..2 {
                let resource =
                    LinearStorage::allocate(&device, &budget, &wake, alignment, w, h).unwrap();
                versions.publish_separate(resource).unwrap();
                versions.finish_upload(full, true);
            }
            for _ in 0..4 {
                let mut spare = versions.take_idle_alternate(|_| true).unwrap();
                assert_eq!(spare.missing.get(), full);
                let storage = Rc::get_mut(spare.linear.as_mut().unwrap()).unwrap();
                storage.contents().0.fill(0x44);
                versions.publish_separate(spare).unwrap();
                versions.finish_upload(full, true);
                assert!(versions.current().unwrap().missing.get().is_empty());
            }
            let gate = Arc::new(FrameGate::default());
            let reader = gate.begin().unwrap();
            versions.mark_read(&reader);
            reader.retain_reservation(&versions.current().unwrap().reservation);
            let resized =
                LinearStorage::allocate(&device, &budget, &wake, alignment, w + 1, h).unwrap();
            versions.publish_separate(resized).unwrap();
            versions.finish_upload(DamagePlan::full(w + 1, h), false);
            assert_eq!(versions.alternates().count(), 1);
            assert!(versions.take_idle_alternate(|_| true).is_none());
            reader.complete();
            versions.retain_upload_spare(w + 1, h);
            assert!(!versions.has_alternates());
            assert_eq!(versions.current().unwrap().width, w + 1);
        });
    }
}
