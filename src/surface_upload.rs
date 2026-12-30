use super::Format;
use cocoa_way_kernels::Channels;
pub(crate) use cocoa_way_kernels::DamagePlan;

// All uploads for a display, including Rootless children, run on its event
// thread. Sample with the existing performance snapshot; no locks or timer.
#[derive(Clone, Copy, Default, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Transfers {
    pub backend: Backend,
    pub aether_damage_calls: u64,
    pub aether_converted_pixels: u64,
    pub uploads: u64,
    pub partial_uploads: u64,
    pub shared_uploads: u64,
    pub shared_pixel_bytes: u64,
    pub uploaded_pixel_bytes: u64,
    pub equivalent_full_pixel_bytes: u64,
}

#[derive(Clone, Copy, Default, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Backend {
    AetherLlvm,
    AetherC,
    #[default]
    Rust,
}

thread_local! {
    static TRANSFERS: std::cell::Cell<Transfers> = std::cell::Cell::new(Transfers {
        backend: match cocoa_way_kernels::engine() {
            "aether-llvm" => Backend::AetherLlvm,
            "aether-c" => Backend::AetherC,
            _ => Backend::Rust,
        },
        ..Default::default()
    });
}

pub(crate) fn transfers() -> Transfers {
    Transfers {
        aether_damage_calls: cocoa_way_kernels::damage_calls(),
        ..TRANSFERS.get()
    }
}

// Logical bytes in a shared upload are counted in the total. They never pass
// through replaceRegion; this is not a measurement of bus or GPU bandwidth.
pub(super) fn record_shared(width: i32, height: i32) {
    let full = width as u64 * height as u64 * 4;
    let mut t = TRANSFERS.get();
    t.uploads = t.uploads.saturating_add(1);
    t.shared_uploads = t.shared_uploads.saturating_add(1);
    t.shared_pixel_bytes = t.shared_pixel_bytes.saturating_add(full);
    t.uploaded_pixel_bytes = t.uploaded_pixel_bytes.saturating_add(full);
    t.equivalent_full_pixel_bytes = t.equivalent_full_pixel_bytes.saturating_add(full);
    TRANSFERS.set(t);
}

pub(super) fn record_upload(snapshot: &crate::render::PixelSnapshot<'_>) {
    let full = snapshot.data.width as u64 * snapshot.data.height as u64 * 4;
    let partial = snapshot.full_stride.is_none();
    let mut t = TRANSFERS.get();
    t.uploads = t.uploads.saturating_add(1);
    t.partial_uploads = t.partial_uploads.saturating_add(u64::from(partial));
    t.uploaded_pixel_bytes = t.uploaded_pixel_bytes.saturating_add(if partial {
        snapshot.pixels.len() as u64
    } else {
        full
    });
    t.equivalent_full_pixel_bytes = t.equivalent_full_pixel_bytes.saturating_add(full);
    TRANSFERS.set(t);
}

/// Convert the packed, private snapshot after leaving Smithay's SIGBUS guard.
pub(crate) fn swizzle(format: Format, pixels: &mut [u8]) -> bool {
    let (channels, opaque) = match format {
        Format::Abgr8888 => (Channels::SwapRB, false),
        Format::Xbgr8888 => (Channels::SwapRB, true),
        Format::Rgba8888 => (Channels::Rotate, false),
        Format::Rgbx8888 => (Channels::Rotate, true),
        Format::Bgra8888 => (Channels::Reverse, false),
        Format::Bgrx8888 => (Channels::Reverse, true),
        _ => return false,
    };
    if !cocoa_way_kernels::convert(pixels, channels, opaque) {
        return false;
    }
    let mut t = TRANSFERS.get();
    t.aether_converted_pixels = t
        .aether_converted_pixels
        .saturating_add((pixels.len() / 4) as u64);
    TRANSFERS.set(t);
    true
}
