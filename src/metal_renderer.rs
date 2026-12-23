use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSError, NSString};
use objc2_metal::*;
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use smithay::reexports::wayland_server::backend::ObjectId;
use smithay::reexports::wayland_server::protocol::wl_shm::Format;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use winit::window::Window;

#[path = "texture_lifetime.rs"]
mod texture_lifetime;
use texture_lifetime::{
    BudgetError, BudgetWake, FrameGate, FrameLifetime, PrepareError, TextureBudget,
    TextureReservation, TextureVersions, UpdateError,
};

#[path = "render_geometry.rs"]
pub(crate) mod geometry;
use geometry::{DrawGeometry, SurfaceMapping};

// All three shaders share one vertex function; each has its own fragment function.
const SHADER_SOURCE: &str = r#"
#include <metal_stdlib>
using namespace metal;

struct VertexOut {
    float4 position [[position]];
    float2 texcoord;
};

struct Rect { float x, y, w, h; };
struct DrawUV { float2 corners[4]; float4 bounds; };

vertex VertexOut vert_main(uint vid [[vertex_id]],
                           constant Rect& rect [[buffer(0)]],
                           constant DrawUV& mapping [[buffer(1)]]) {
    // Z-pattern (BL, BR, TL, TR) — the N-pattern (BL,BR,TR,TL) leaves
    // a left-diamond region uncovered between the two triangles.
    float2 pos[4] = {float2(0,0), float2(1,0), float2(0,1), float2(1,1)};
    VertexOut out;
    out.position = float4(rect.x + pos[vid].x * rect.w,
                          rect.y + pos[vid].y * rect.h, 0.0, 1.0);
    out.texcoord = mapping.corners[vid];
    return out;
}

fragment float4 frag_blit(VertexOut in [[stage_in]],
                          constant DrawUV& mapping [[buffer(0)]],
                          texture2d<float> tex [[texture(0)]]) {
    constexpr sampler s(filter::linear, address::clamp_to_edge);
    return tex.sample(s, clamp(in.texcoord, mapping.bounds.xy, mapping.bounds.zw));
}

fragment float4 frag_border(VertexOut in [[stage_in]],
                             constant float4& color [[buffer(1)]],
                             constant float&  width [[buffer(2)]]) {
    float d = min(min(in.texcoord.x, 1.0-in.texcoord.x),
                  min(in.texcoord.y, 1.0-in.texcoord.y));
    if (d < width) return color;
    discard_fragment();
    return float4(0);
}

"#;

// Rect packed as four floats for the vertex buffer (NDC space)
#[repr(C)]
struct RectUniform {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

#[repr(C, align(16))]
struct UvUniform {
    corners: [[f32; 2]; 4],
    bounds: [f32; 4],
}

impl From<DrawGeometry> for UvUniform {
    fn from(geometry: DrawGeometry) -> Self {
        Self {
            corners: geometry.uv,
            bounds: geometry.sample_bounds,
        }
    }
}

// Safety: caller ensures the reference outlives the GPU call.
#[inline(always)]
unsafe fn as_bytes<T>(v: &T) -> NonNull<c_void> {
    unsafe { NonNull::new_unchecked(v as *const T as *mut c_void) }
}
#[inline(always)]
unsafe fn slice_bytes<T>(v: &[T]) -> NonNull<c_void> {
    unsafe { NonNull::new_unchecked(v.as_ptr() as *mut c_void) }
}

struct FrameState {
    drawable: Retained<ProtocolObject<dyn CAMetalDrawable>>,
    command_buffer: Retained<ProtocolObject<dyn MTLCommandBuffer>>,
    encoder: Retained<ProtocolObject<dyn MTLRenderCommandEncoder>>,
    lifetime: Arc<FrameLifetime>,
}

struct TextureResource {
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
    width: i32,
    height: i32,
    reservation: Arc<TextureReservation>,
}

/// Short-lived admission, consumed synchronously before any other cache mutation.
/// Newly allocated storage remains charged even if the SHM snapshot fails.
pub(crate) struct PixelPreflight {
    owner: Weak<TextureCache>,
    surface_id: ObjectId,
    frame: std::sync::Weak<FrameLifetime>,
    width: i32,
    height: i32,
    format: Format,
    damage: Option<BufferDamage>,
    resource: Option<TextureResource>,
    cached_image: Option<Weak<CachedImage>>,
}

impl PixelPreflight {
    fn accepts_cached_image(&self, image: Option<&Rc<CachedImage>>) -> bool {
        self.damage.is_none()
            && image.is_some_and(|image| {
                image.compatible(self.width, self.height, self.format)
                    && self
                        .cached_image
                        .as_ref()
                        .is_some_and(|prepared| prepared.ptr_eq(&Rc::downgrade(image)))
            })
    }

    /// Choose before scratch checkout, not after taking an unused SHM snapshot.
    pub(crate) fn draw_or_snapshot(
        self,
        cached: impl FnOnce(Self) -> PixelDrawResult,
        snapshot: impl FnOnce(Self) -> Option<PixelDrawResult>,
    ) -> Option<PixelDrawResult> {
        if self.cached_image.is_some() {
            Some(cached(self))
        } else {
            snapshot(self)
        }
    }

    fn validate(
        &self,
        owner: &Rc<TextureCache>,
        surface_id: &ObjectId,
        geometry: DrawGeometry,
        frame: Option<&Arc<FrameLifetime>>,
    ) -> Result<(), PixelDrawResult> {
        if geometry.width <= 0
            || geometry.height <= 0
            || self.surface_id != *surface_id
            || !self.owner.ptr_eq(&Rc::downgrade(owner))
        {
            return Err(PixelDrawResult::Rejected);
        }
        if !frame.is_some_and(|frame| frame.accepts_preflight(&self.frame)) {
            return Err(PixelDrawResult::Deferred);
        }
        Ok(())
    }
}

// Identity changes even when an upload reuses the same Metal storage.
struct CachedImage {
    width: i32,
    height: i32,
    format: Format,
}

impl CachedImage {
    fn compatible(&self, width: i32, height: i32, format: Format) -> bool {
        (self.width, self.height, self.format) == (width, height, format)
    }

    fn preflight(
        self: &Rc<Self>,
        width: i32,
        height: i32,
        format: Format,
        damage: Option<BufferDamage>,
    ) -> Option<Weak<Self>> {
        (damage.is_none() && self.compatible(width, height, format)).then(|| Rc::downgrade(self))
    }
}

// Slots cover size changes too; a busy old-sized resource cannot be replaced.
struct CachedTexture {
    textures: TextureVersions<TextureResource>,
    buffer_id: ObjectId,
    alpha: TextureAlpha,
    image: Rc<CachedImage>,
}

type TextureCache = RefCell<HashMap<ObjectId, CachedTexture>>;

thread_local! {
    // Caches are main-thread owned; only byte reservations cross completion threads.
    static TEXTURE_CACHES: RefCell<Vec<Weak<TextureCache>>> = const { RefCell::new(Vec::new()) };
}

fn new_texture_cache() -> Rc<TextureCache> {
    let cache = Rc::new(RefCell::new(HashMap::new()));
    TEXTURE_CACHES.with(|caches| {
        let mut caches = caches.borrow_mut();
        caches.retain(|cache| cache.strong_count() != 0);
        caches.push(Rc::downgrade(&cache));
    });
    cache
}

#[derive(Default)]
struct TextureReclamation {
    removed: bool,
    pending: bool,
}

fn reclaim_idle_texture_spares() -> TextureReclamation {
    let mut reclamation = TextureReclamation::default();
    TEXTURE_CACHES.with(|caches| {
        caches.borrow_mut().retain(|cache| {
            let Some(cache) = cache.upgrade() else {
                return false;
            };
            if let Ok(mut entries) = cache.try_borrow_mut() {
                for entry in entries.values_mut() {
                    reclamation.removed |= entry.textures.prune_idle() != 0;
                    reclamation.pending |= entry.textures.has_alternates();
                }
            }
            true
        });
    });
    reclamation
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PixelDrawResult {
    Drawn,
    /// No frame/idle slot/budget/allocation. Retain the latest commit for retry.
    Deferred,
    /// Invalid dimensions/range; no texture was changed.
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextureAlpha {
    Opaque,
    Premultiplied,
}

impl TextureAlpha {
    fn uses_blending(self) -> bool {
        self == Self::Premultiplied
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BufferDamage {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub struct MetalRenderer {
    pub window: Arc<Window>,
    pub width: u32,
    pub height: u32,
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    layer: Retained<CAMetalLayer>,
    command_queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    opaque_blit_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    alpha_blit_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    border_pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    // Set for the duration of one rendered frame
    frame: RefCell<Option<FrameState>>,
    frame_gate: Arc<FrameGate>,
    // surface ObjectId → cached GPU texture
    texture_cache: Rc<TextureCache>,
    texture_budget: Arc<TextureBudget>,
    budget_wake: Arc<BudgetWake>,
    allocation_warning: Cell<bool>,
    trace: crate::latency_trace::LatencyTrace,
    trace_frames: RefCell<Vec<u64>>,
    native_frame_source: Option<crate::display_link::NativeFrameSource>,
}

impl MetalRenderer {
    pub fn new(window: Window) -> Result<Self, String> {
        let window = Arc::new(window);
        unsafe {
            // ── 1. Get Metal device ──────────────────────────────────────────
            let device_ptr = MTLCreateSystemDefaultDevice();
            let device: Retained<ProtocolObject<dyn MTLDevice>> =
                Retained::from_raw(device_ptr).ok_or("No Metal device available")?;
            log::info!("Metal device: {:?}", device.name());

            // ── 2. Create CAMetalLayer and attach to the NSView ──────────────
            let layer = CAMetalLayer::new();
            layer.setDevice(Some(&device));
            layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
            layer.setDisplaySyncEnabled(true);
            layer.setFramebufferOnly(false); // needed for texture reads if required
            let scale = window.scale_factor();
            let () = objc2::msg_send![&layer, setContentsScale: scale as f64];

            // Attach the Metal layer to the window's NSView using raw ObjC sends.
            // winit 0.29 on macOS exposes an AppKitWindowHandle { ns_view }.
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let ns_view: *mut objc2::runtime::AnyObject =
                match window.window_handle().map_err(|e| e.to_string())?.as_raw() {
                    RawWindowHandle::AppKit(h) => h.ns_view.as_ptr() as *mut _,
                    _ => return Err("Non-AppKit window handle".into()),
                };
            let () = objc2::msg_send![ns_view, setWantsLayer: true];
            let () = objc2::msg_send![ns_view, setLayer: &*layer];

            let size = window.inner_size();
            let cg_size = objc2_foundation::CGSize {
                width: size.width as f64,
                height: size.height as f64,
            };
            layer.setDrawableSize(cg_size);

            // ── 3. Command queue ─────────────────────────────────────────────
            let command_queue = device
                .newCommandQueue()
                .ok_or("Failed to create command queue")?;

            // ── 4. Compile shaders ───────────────────────────────────────────
            let src = NSString::from_str(SHADER_SOURCE);
            let library = device
                .newLibraryWithSource_options_error(&src, None)
                .map_err(|e: Retained<NSError>| {
                    format!("Shader compile error: {}", e.localizedDescription())
                })?;

            let vert = library
                .newFunctionWithName(&NSString::from_str("vert_main"))
                .ok_or("Missing vert_main")?;
            let frag_blit = library
                .newFunctionWithName(&NSString::from_str("frag_blit"))
                .ok_or("Missing frag_blit")?;
            let frag_border = library
                .newFunctionWithName(&NSString::from_str("frag_border"))
                .ok_or("Missing frag_border")?;

            // ── 5. Pipeline states ───────────────────────────────────────────
            let opaque_blit_pipeline = make_pipeline(&device, &vert, &frag_blit, false)?;
            let alpha_blit_pipeline = make_pipeline(&device, &vert, &frag_blit, true)?;
            let border_pipeline = make_pipeline(&device, &vert, &frag_border, true)?;
            let wake_window = window.clone();
            let budget_wake = BudgetWake::new(move || wake_window.request_redraw());
            budget_wake.set_drawable_size(size.width, size.height);

            Ok(Self {
                width: size.width,
                height: size.height,
                window,
                device,
                layer,
                command_queue,
                opaque_blit_pipeline,
                alpha_blit_pipeline,
                border_pipeline,
                frame: RefCell::new(None),
                frame_gate: Arc::new(FrameGate::default()),
                texture_cache: new_texture_cache(),
                texture_budget: TextureBudget::shared(),
                budget_wake,
                allocation_warning: Cell::new(false),
                trace: crate::latency_trace::LatencyTrace::default(),
                trace_frames: RefCell::new(Vec::new()),
                native_frame_source: None,
            })
        }
    }

    pub fn set_trace(&mut self, trace: crate::latency_trace::LatencyTrace) {
        self.trace = trace;
    }

    pub fn enable_native_frame_source(&mut self) {
        match crate::display_link::NativeFrameSource::new(&self.layer, self.window.clone()) {
            Ok(Some(source)) => {
                self.native_frame_source = Some(source);
                log::info!("Experimental CAMetalDisplayLink frame source enabled");
            }
            Ok(None) => log::warn!("CAMetalDisplayLink unavailable; retaining window frame clock"),
            Err(error) => log::warn!("Native frame source unavailable: {error}"),
        }
    }

    pub fn uses_native_frame_source(&self) -> bool {
        self.native_frame_source.is_some()
    }

    pub fn ready_for_redraw(&self) -> bool {
        self.frame_gate.ready()
            && self
                .native_frame_source
                .as_ref()
                .is_none_or(|source| source.has_drawable())
    }

    pub fn begin_trace_frame(&self, frames: Vec<u64>) {
        if !self.trace.enabled() {
            return;
        }
        let window = u64::from(self.window.id());
        for id in &frames {
            self.trace.record(
                crate::latency_trace::Stage::ComposeStarted,
                crate::latency_trace::Tags {
                    correlation_id: Some(crate::latency_trace::Tag::U64(*id)),
                    window_id: Some(crate::latency_trace::Tag::U64(window)),
                    ..Default::default()
                },
            );
        }
        *self.trace_frames.borrow_mut() = frames;
    }

    pub fn discard_trace_frame(&self) {
        self.trace_frames.borrow_mut().clear();
    }

    /// Keep only correlations belonging to owners actually submitted this frame.
    /// Their ComposeStarted events were already emitted by `begin_trace_frame`.
    pub fn retain_trace_frames(&self, submitted_ids: &[u64]) {
        retain_submitted_trace_frames(&mut self.trace_frames.borrow_mut(), submitted_ids);
    }

    pub fn set_scale_factor(&mut self, scale: f64) {
        unsafe {
            let () = objc2::msg_send![&self.layer, setContentsScale: scale];
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.width = width;
        self.height = height;
        self.budget_wake.set_drawable_size(width, height);
        unsafe {
            self.layer.setDrawableSize(objc2_foundation::CGSize {
                width: width as f64,
                height: height as f64,
            });
        }
    }

    /// Coalesce GPU retirements on the next normal event-loop turn. Allocation
    /// pressure can still reclaim idle spares across all windows immediately.
    pub fn trim_retired_textures(&self) {
        if !self.budget_wake.take_trim_request() {
            return;
        }
        for entry in self.texture_cache.borrow_mut().values_mut() {
            if entry.textures.has_alternates() {
                let size = entry
                    .textures
                    .current()
                    .map(|texture| (texture.width, texture.height));
                entry
                    .textures
                    .retain_idle_spare(|texture| Some((texture.width, texture.height)) == size);
            }
        }
    }

    /// Begin a frame: set clear colour, acquire drawable, start the render pass.
    pub fn clear(&self, r: f32, g: f32, b: f32, a: f32) -> bool {
        let mut frame_slot = self.frame.borrow_mut();
        // Drop any leftover frame state from a previous incomplete frame.
        *frame_slot = None;
        // Fail before consuming a drawable or any caller-owned buffer commits.
        let Some(lifetime) = self.frame_gate.begin() else {
            return false;
        };

        let acquire_started = (self.trace.enabled() && !self.trace_frames.borrow().is_empty())
            .then(crate::latency_trace::now_ns);
        let drawable = match &self.native_frame_source {
            Some(source) => source.take_drawable(),
            None => unsafe { self.layer.nextDrawable() },
        };
        if let Some(started) = acquire_started {
            // Sample both boundaries before enqueueing, also when acquisition fails.
            let finished = crate::latency_trace::now_ns();
            let frames = self.trace_frames.borrow();
            let window = u64::from(self.window.id());
            self.trace.record_frame_at_ns(
                crate::latency_trace::Stage::DrawableAcquireStarted,
                started,
                &frames,
                window,
            );
            self.trace.record_frame_at_ns(
                crate::latency_trace::Stage::DrawableAcquireFinished,
                finished,
                &frames,
                window,
            );
        }
        let Some(drawable) = drawable else {
            log::warn!("Metal: nextDrawable returned nil");
            return false;
        };
        let Some(cmd_buf) = self.command_queue.commandBuffer() else {
            log::warn!("Metal: commandBuffer returned nil");
            return false;
        };

        let rp = unsafe {
            let desc = MTLRenderPassDescriptor::new();
            let ca = desc.colorAttachments().objectAtIndexedSubscript(0);
            let texture = drawable.texture();
            ca.setTexture(Some(&texture));
            ca.setLoadAction(MTLLoadAction::Clear);
            ca.setStoreAction(MTLStoreAction::Store);
            ca.setClearColor(MTLClearColor {
                red: r as f64,
                green: g as f64,
                blue: b as f64,
                alpha: a as f64,
            });
            desc
        };

        let Some(encoder) = cmd_buf.renderCommandEncoderWithDescriptor(&rp) else {
            log::warn!("Metal: renderCommandEncoder returned nil");
            return false;
        };

        *frame_slot = Some(FrameState {
            drawable,
            command_buffer: cmd_buf,
            encoder,
            lifetime,
        });
        true
    }

    pub fn swap_buffers(&self) -> Result<bool, String> {
        let mut frame_slot = self.frame.borrow_mut();
        let Some(frame) = frame_slot.take() else {
            return Ok(false);
        };
        unsafe {
            frame.encoder.endEncoding();
            let lifetime = frame.lifetime.clone();
            let window = self.window.clone();
            let completed = block2::RcBlock::new(
                move |_command_buffer: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
                    // Always release ownership, including GPU errors and tracing-disabled runs.
                    if lifetime.complete() {
                        window.request_redraw();
                    }
                },
            );
            let () = objc2::msg_send![&*frame.command_buffer, addCompletedHandler: &*completed];
            let compose_finished = (self.trace.enabled() && !self.trace_frames.borrow().is_empty())
                .then(crate::latency_trace::now_ns);
            let traced_frames = std::mem::take(&mut *self.trace_frames.borrow_mut());
            if let Some(finished) = compose_finished {
                let window = u64::from(self.window.id());
                self.trace.record_frame_at_ns(
                    crate::latency_trace::Stage::ComposeFinished,
                    finished,
                    &traced_frames,
                    window,
                );
                let trace = self.trace.clone();
                let callback_frames = traced_frames.clone();
                let completed = block2::RcBlock::new(
                    move |command_buffer: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
                        let arrived = crate::latency_trace::now_ns();
                        let command_buffer = command_buffer.as_ref();
                        trace.record_frame_at_ns(
                            crate::latency_trace::Stage::GPUCompletionCallback,
                            arrived,
                            &callback_frames,
                            window,
                        );
                        if command_buffer.status() == MTLCommandBufferStatus::Completed {
                            let started = command_buffer.GPUStartTime();
                            let finished = command_buffer.GPUEndTime();
                            for &id in &callback_frames {
                                trace.gpu_execution(
                                    started,
                                    finished,
                                    crate::latency_trace::Tags {
                                        correlation_id: Some(crate::latency_trace::Tag::U64(id)),
                                        window_id: Some(crate::latency_trace::Tag::U64(window)),
                                        ..Default::default()
                                    },
                                );
                            }
                        } else {
                            trace.record_frame_at_ns(
                                crate::latency_trace::Stage::GPUCommandFailed,
                                arrived,
                                &callback_frames,
                                window,
                            );
                        }
                    },
                );
                // Metal copies the block; it owns only trace state and numeric IDs.
                let () = objc2::msg_send![&*frame.command_buffer, addCompletedHandler: &*completed];
                let trace = self.trace.clone();
                let callback_frames = traced_frames.clone();
                let block = block2::RcBlock::new(
                    move |drawable: NonNull<ProtocolObject<dyn MTLDrawable>>| {
                        let arrived = crate::latency_trace::now_ns();
                        let presented = drawable.as_ref().presentedTime();
                        trace.record_frame_at_ns(
                            crate::latency_trace::Stage::MetalPresentedCallback,
                            arrived,
                            &callback_frames,
                            window,
                        );
                        for id in &callback_frames {
                            trace.presented(
                                presented,
                                crate::latency_trace::Tags {
                                    correlation_id: Some(crate::latency_trace::Tag::U64(*id)),
                                    window_id: Some(crate::latency_trace::Tag::U64(window)),
                                    ..Default::default()
                                },
                            );
                        }
                    },
                );
                let () = objc2::msg_send![&*frame.drawable, addPresentedHandler: &*block];
            }
            // CAMetalDrawable implements MTLDrawable; cast via raw ObjC message send.
            let () = objc2::msg_send![&*frame.command_buffer, presentDrawable: &*frame.drawable];
            if !traced_frames.is_empty() {
                let submitted = crate::latency_trace::now_ns();
                for id in traced_frames {
                    self.trace.record_at_ns(
                        crate::latency_trace::Stage::CPUSubmitted,
                        submitted,
                        crate::latency_trace::Tags {
                            correlation_id: Some(crate::latency_trace::Tag::U64(id)),
                            window_id: Some(crate::latency_trace::Tag::U64(u64::from(
                                self.window.id(),
                            ))),
                            ..Default::default()
                        },
                    );
                }
            }
            frame.command_buffer.commit();
        }
        Ok(true)
    }

    pub fn request_redraw(&self) {
        if let Some(source) = &self.native_frame_source {
            source.request_frame();
        } else {
            self.window.request_redraw();
        }
    }

    // ── Texture cache helpers ─────────────────────────────────────────────────

    pub fn evict_texture(&self, surface_id: &ObjectId) {
        self.texture_cache.borrow_mut().remove(surface_id);
    }

    pub fn cached_surface_size(&self, surface_id: &ObjectId) -> Option<(i32, i32)> {
        self.texture_cache
            .borrow()
            .get(surface_id)
            .and_then(|entry| entry.textures.current())
            .map(|texture| (texture.width, texture.height))
    }

    /// Render from cache using only surf_id — no buf_id required.
    /// Returns true if a cached texture was found and drawn.
    pub fn draw_from_cache(
        &self,
        surface_id: &ObjectId,
        phys_x: i32,
        phys_y: i32,
        scale: f64,
        mapping: SurfaceMapping,
    ) -> bool {
        let mut cache = self.texture_cache.borrow_mut();
        let Some(entry) = cache.get_mut(surface_id) else {
            return false;
        };
        let Some(resource) = entry.textures.current() else {
            return false;
        };
        let Some(geometry) = mapping.geometry((resource.width, resource.height), scale) else {
            return false;
        };
        let frame_ref = self.frame.borrow();
        let Some(frame) = frame_ref.as_ref() else {
            return false;
        };
        entry.textures.mark_read(&frame.lifetime);
        let resource = entry.textures.current().unwrap();
        frame.lifetime.retain_reservation(&resource.reservation);
        let texture = &resource.texture;
        let rect = self.to_ndc(phys_x, phys_y, geometry.width, geometry.height);
        let uv = UvUniform::from(geometry);
        unsafe {
            let enc = &frame.encoder;
            let pipeline = if entry.alpha.uses_blending() {
                &self.alpha_blit_pipeline
            } else {
                &self.opaque_blit_pipeline
            };
            enc.setRenderPipelineState(pipeline);
            enc.setVertexBytes_length_atIndex(
                as_bytes(&rect),
                std::mem::size_of::<RectUniform>(),
                0,
            );
            enc.setFragmentTexture_atIndex(Some(texture), 0);
            enc.setVertexBytes_length_atIndex(as_bytes(&uv), std::mem::size_of::<UvUniform>(), 1);
            enc.setFragmentBytes_length_atIndex(as_bytes(&uv), std::mem::size_of::<UvUniform>(), 0);
            enc.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, 0, 4);
        }
        true
    }

    // ── Draw calls ───────────────────────────────────────────────────────────

    /// Draw a new buffer snapshot; cache-only draws must use `draw_from_cache`.
    /// `Deferred` must not be counted as rendered or discard the caller's latest commit.
    #[cfg(test)]
    pub fn draw_pixels(
        &self,
        surface_id: ObjectId,
        buffer_id: ObjectId,
        x: i32,
        y: i32,
        geometry: DrawGeometry,
        tex_w: i32,
        tex_h: i32,
        bytes_per_row: usize,
        pixels: &[u8],
        alpha: TextureAlpha,
        damage: &[BufferDamage],
    ) -> PixelDrawResult {
        if geometry.width <= 0
            || geometry.height <= 0
            || !valid_pixel_range(tex_w, tex_h, bytes_per_row, pixels.len())
        {
            return PixelDrawResult::Rejected;
        }
        let format = match alpha {
            TextureAlpha::Opaque => Format::Xrgb8888,
            TextureAlpha::Premultiplied => Format::Argb8888,
        };
        let prepared = match self.preflight_pixels(&surface_id, tex_w, tex_h, format, damage) {
            Ok(prepared) => prepared,
            Err(result) => return result,
        };
        self.draw_prepared_pixels(
            prepared,
            surface_id,
            buffer_id,
            x,
            y,
            geometry,
            tex_w,
            tex_h,
            bytes_per_row,
            pixels,
            alpha,
        )
    }

    /// Admit storage before calling the existing SIGBUS-guarded SHM snapshotter.
    /// No pixel pointer is needed here, and no extra host snapshot is retained.
    pub(crate) fn preflight_pixels(
        &self,
        surface_id: &ObjectId,
        tex_w: i32,
        tex_h: i32,
        format: Format,
        damage: &[BufferDamage],
    ) -> Result<PixelPreflight, PixelDrawResult> {
        if tex_w <= 0 || tex_h <= 0 {
            return Err(PixelDrawResult::Rejected);
        }
        let frame = self
            .frame
            .borrow()
            .as_ref()
            .map(|frame| Arc::downgrade(&frame.lifetime))
            .ok_or(PixelDrawResult::Deferred)?;
        let damage = coalesce_damage(damage, tex_w, tex_h);
        let prepared = |resource, cached_image| PixelPreflight {
            owner: Rc::downgrade(&self.texture_cache),
            surface_id: surface_id.clone(),
            frame: frame.clone(),
            width: tex_w,
            height: tex_h,
            format,
            damage,
            resource,
            cached_image,
        };
        let compatible =
            |texture: &TextureResource| texture.width == tex_w && texture.height == tex_h;
        // At most one retry. The sweep also covers idle spares in OTHER renderer
        // caches, without borrowing them or invoking window code under a budget lock.
        for attempt in 0..2 {
            let mut cache = self.texture_cache.borrow_mut();
            let mut retry_in_place = false;
            let allocation = if let Some(entry) = cache.get_mut(surface_id) {
                if entry.textures.current().is_some_and(compatible)
                    && let Some(image) = entry.image.preflight(tex_w, tex_h, format, damage)
                {
                    return Ok(prepared(None, Some(image)));
                }
                entry.textures.retain_idle_spare(compatible);
                retry_in_place = entry.textures.current_busy()
                    || entry
                        .textures
                        .current()
                        .is_some_and(|texture| texture.reservation.has_readers());
                entry.textures.prepare_matching(compatible, |idle| {
                    self.allocate_texture(tex_w, tex_h, idle.map(|texture| &texture.reservation))
                })
            } else {
                self.allocate_texture(tex_w, tex_h, None)
                    .map(Some)
                    .map_err(PrepareError::Allocation)
            };
            // A pressure sweep must be able to reclaim this cache too.
            drop(cache);
            let denial = match allocation {
                Ok(resource) => return Ok(prepared(resource, None)),
                Err(PrepareError::Busy) => {
                    self.frame_gate.defer_redraw();
                    return Err(PixelDrawResult::Deferred);
                }
                Err(PrepareError::Allocation(Some(BudgetError::Pressure))) if attempt == 0 => {
                    reclaim_idle_texture_spares();
                    continue;
                }
                Err(PrepareError::Allocation(denial)) => denial,
            };
            // Completion may race the failed reservation and the pressure sweep.
            // Observe alternates as well as reader counts: a just-idled alternate
            // can still own the charge even after its last reader has disappeared.
            let reclamation = if denial == Some(BudgetError::Pressure) {
                reclaim_idle_texture_spares()
            } else {
                TextureReclamation::default()
            };
            let result = texture_preflight_result(
                denial,
                retry_in_place,
                denial == Some(BudgetError::Pressure)
                    && self.texture_budget.has_reclaimable_readers(),
                &reclamation,
            );
            if result == PixelDrawResult::Rejected || !self.allocation_warning.replace(true) {
                log::warn!(
                    "Metal texture admission {result:?} ({tex_w}x{tex_h}, {denial:?}); {}",
                    self.texture_budget.describe(&self.budget_wake)
                );
            }
            if result == PixelDrawResult::Deferred {
                if reclamation.removed {
                    // The last completion may already have run. Schedule this
                    // bounded retry ourselves rather than waiting for another one.
                    self.request_redraw();
                } else if retry_in_place {
                    self.frame_gate.defer_until_idle();
                } else {
                    self.texture_budget.defer(&self.budget_wake);
                }
            }
            return Err(result);
        }
        unreachable!("bounded allocation retry returns on its second attempt")
    }

    fn allocate_texture(
        &self,
        width: i32,
        height: i32,
        idle: Option<&Arc<TextureReservation>>,
    ) -> Result<TextureResource, Option<BudgetError>> {
        let desc = unsafe { MTLTextureDescriptor::new() };
        desc.setTextureType(MTLTextureType::MTLTextureType2D);
        desc.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        unsafe {
            desc.setWidth(width as usize);
            desc.setHeight(height as usize);
        }
        desc.setUsage(MTLTextureUsage::ShaderRead);
        let layout = self.device.heapTextureSizeAndAlignWithDescriptor(&desc);
        let bytes = texture_reservation_bytes(layout, width, height).ok_or(None)?;
        let reservation = self
            .texture_budget
            .try_reserve_replacing(bytes, &self.budget_wake, idle)
            .map_err(Some)?;
        let texture = self.device.newTextureWithDescriptor(&desc).ok_or(None)?;
        if texture.allocatedSize() > reservation.bytes {
            return Err(None);
        }
        Ok(TextureResource {
            texture,
            width,
            height,
            reservation,
        })
    }

    /// `prepared` must come from this renderer, for this surface and upload, with
    /// no intervening cache mutation. Snapshot failure simply drops the token.
    pub(crate) fn draw_prepared_pixels(
        &self,
        prepared: PixelPreflight,
        surface_id: ObjectId,
        buffer_id: ObjectId,
        x: i32,
        y: i32,
        geometry: DrawGeometry,
        tex_w: i32,
        tex_h: i32,
        bytes_per_row: usize,
        pixels: &[u8],
        alpha: TextureAlpha,
    ) -> PixelDrawResult {
        let frame_ref = self.frame.borrow();
        if let Err(result) = prepared.validate(
            &self.texture_cache,
            &surface_id,
            geometry,
            frame_ref.as_ref().map(|frame| &frame.lifetime),
        ) {
            if result == PixelDrawResult::Deferred && frame_ref.is_some() {
                self.frame_gate.defer_redraw();
            }
            return result;
        }
        let frame = frame_ref.as_ref().unwrap();

        let texture = self.get_or_create_texture(
            prepared,
            surface_id,
            buffer_id,
            tex_w,
            tex_h,
            bytes_per_row,
            pixels,
            alpha,
            &frame.lifetime,
        );
        let texture = match texture {
            Ok(texture) => texture,
            Err(result) => return result,
        };

        self.encode_pixels(frame, &texture, x, y, geometry, alpha);
        PixelDrawResult::Drawn
    }

    pub(crate) fn draw_prepared_cached(
        &self,
        prepared: PixelPreflight,
        surface_id: ObjectId,
        buffer_id: ObjectId,
        x: i32,
        y: i32,
        geometry: DrawGeometry,
    ) -> PixelDrawResult {
        let frame_ref = self.frame.borrow();
        if let Err(result) = prepared.validate(
            &self.texture_cache,
            &surface_id,
            geometry,
            frame_ref.as_ref().map(|frame| &frame.lifetime),
        ) {
            if result == PixelDrawResult::Deferred && frame_ref.is_some() {
                self.frame_gate.defer_redraw();
            }
            return result;
        }
        let frame = frame_ref.as_ref().unwrap();
        let mut cache = self.texture_cache.borrow_mut();
        let Some(entry) = cache.get_mut(&surface_id) else {
            return PixelDrawResult::Rejected;
        };
        if !prepared.accepts_cached_image(Some(&entry.image)) || entry.textures.current().is_none()
        {
            return PixelDrawResult::Rejected;
        }
        // Read-only reuse is safe even with in-flight readers. Never replaceRegion.
        entry.textures.mark_read(&frame.lifetime);
        let resource = entry.textures.current().unwrap();
        frame.lifetime.retain_reservation(&resource.reservation);
        entry.buffer_id = buffer_id;
        self.allocation_warning.set(false);
        self.encode_pixels(frame, &resource.texture, x, y, geometry, entry.alpha);
        PixelDrawResult::Drawn
    }

    fn encode_pixels(
        &self,
        frame: &FrameState,
        texture: &ProtocolObject<dyn MTLTexture>,
        x: i32,
        y: i32,
        geometry: DrawGeometry,
        alpha: TextureAlpha,
    ) {
        let rect = self.to_ndc(x, y, geometry.width, geometry.height);
        let uv = UvUniform::from(geometry);
        unsafe {
            let enc = &frame.encoder;
            let pipeline = if alpha.uses_blending() {
                &self.alpha_blit_pipeline
            } else {
                &self.opaque_blit_pipeline
            };
            enc.setRenderPipelineState(pipeline);
            enc.setVertexBytes_length_atIndex(
                as_bytes(&rect),
                std::mem::size_of::<RectUniform>(),
                0,
            );
            enc.setFragmentTexture_atIndex(Some(texture), 0);
            enc.setVertexBytes_length_atIndex(as_bytes(&uv), std::mem::size_of::<UvUniform>(), 1);
            enc.setFragmentBytes_length_atIndex(as_bytes(&uv), std::mem::size_of::<UvUniform>(), 0);
            enc.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, 0, 4);
        }
    }

    pub fn draw_border(&self, x: i32, y: i32, width: i32, height: i32, border_width: f32) {
        if width <= 0 || height <= 0 {
            return;
        }
        let frame_ref = self.frame.borrow();
        let Some(frame) = frame_ref.as_ref() else {
            return;
        };
        let rect = self.to_ndc(x, y, width, height);
        let color: [f32; 4] = [0.0, 0.6, 1.0, 1.0];
        let bw = border_width / width as f32;
        let uv = UvUniform {
            corners: [[0.0, 1.0], [1.0, 1.0], [0.0, 0.0], [1.0, 0.0]],
            bounds: [0.0, 0.0, 1.0, 1.0],
        };
        unsafe {
            let enc = &frame.encoder;
            enc.setRenderPipelineState(&self.border_pipeline);
            enc.setVertexBytes_length_atIndex(
                as_bytes(&rect),
                std::mem::size_of::<RectUniform>(),
                0,
            );
            enc.setFragmentBytes_length_atIndex(
                slice_bytes(&color),
                std::mem::size_of_val(&color),
                1,
            );
            enc.setFragmentBytes_length_atIndex(as_bytes(&bw), std::mem::size_of::<f32>(), 2);
            enc.setVertexBytes_length_atIndex(as_bytes(&uv), std::mem::size_of::<UvUniform>(), 1);
            enc.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, 0, 4);
        }
    }

    fn to_ndc(&self, x: i32, y: i32, w: i32, h: i32) -> RectUniform {
        let fw = self.width as f32;
        let fh = self.height as f32;
        RectUniform {
            x: (2.0 * x as f32 / fw) - 1.0,
            y: 1.0 - (2.0 * (y as f32 + h as f32) / fh),
            w: 2.0 * w as f32 / fw,
            h: 2.0 * h as f32 / fh,
        }
    }

    fn get_or_create_texture(
        &self,
        prepared: PixelPreflight,
        surface_id: ObjectId,
        buffer_id: ObjectId,
        tex_w: i32,
        tex_h: i32,
        bytes_per_row: usize,
        pixels: &[u8],
        alpha: TextureAlpha,
        frame: &Arc<FrameLifetime>,
    ) -> Result<Retained<ProtocolObject<dyn MTLTexture>>, PixelDrawResult> {
        let mut cache = self.texture_cache.borrow_mut();

        if (prepared.width, prepared.height) != (tex_w, tex_h)
            || !valid_pixel_range(tex_w, tex_h, bytes_per_row, pixels.len())
        {
            return Err(PixelDrawResult::Rejected);
        }

        if prepared.cached_image.is_some()
            && !prepared.accepts_cached_image(cache.get(&surface_id).map(|entry| &entry.image))
        {
            return Err(PixelDrawResult::Rejected);
        }

        let entry = cache
            .entry(surface_id.clone())
            .or_insert_with(|| CachedTexture {
                textures: TextureVersions::new(),
                buffer_id: buffer_id.clone(),
                alpha,
                image: Rc::new(CachedImage {
                    width: tex_w,
                    height: tex_h,
                    format: prepared.format,
                }),
            });
        let same_size = entry
            .textures
            .current()
            .is_some_and(|texture| texture.width == tex_w && texture.height == tex_h);
        let damage = prepared.damage;
        let same_format = entry.image.format == prepared.format;
        if !same_size || !same_format || damage.is_some() {
            let previous = entry
                .textures
                .current()
                .map(|texture| texture.reservation.clone());
            let result = entry.textures.update_matching(
                |texture| texture.width == tex_w && texture.height == tex_h,
                |idle, is_current| {
                    let same_size = idle
                        .is_some_and(|texture| texture.width == tex_w && texture.height == tex_h);
                    // Idle alternates contain an older image (or old dimensions).
                    let upload = texture_upload_damage(
                        is_current,
                        same_size && same_format,
                        damage,
                        tex_w,
                        tex_h,
                    )?;
                    let byte_offset = (upload.y as usize)
                        .checked_mul(bytes_per_row)?
                        .checked_add((upload.x as usize).checked_mul(4)?)?;
                    let region = MTLRegion {
                        origin: MTLOrigin {
                            x: upload.x as usize,
                            y: upload.y as usize,
                            z: 0,
                        },
                        size: MTLSize {
                            width: upload.width as usize,
                            height: upload.height as usize,
                            depth: 1,
                        },
                    };
                    let (texture, reservation) = if same_size {
                        let idle = idle.unwrap();
                        (idle.texture.clone(), idle.reservation.clone())
                    } else {
                        let resource = prepared.resource?;
                        (resource.texture, resource.reservation)
                    };
                    // Excludes ALL encoded/submitted GPU readers of this storage.
                    unsafe {
                        texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
                            region,
                            0,
                            NonNull::new_unchecked(pixels.as_ptr().add(byte_offset) as *mut _),
                            bytes_per_row,
                        );
                    }
                    Some(TextureResource {
                        texture,
                        width: tex_w,
                        height: tex_h,
                        reservation,
                    })
                },
            );
            if let Err(error) = result {
                if entry.textures.current().is_none() {
                    cache.remove(&surface_id);
                }
                return Err(match error {
                    UpdateError::Busy => {
                        self.frame_gate.defer_redraw();
                        PixelDrawResult::Deferred
                    }
                    UpdateError::Rejected => PixelDrawResult::Rejected,
                });
            }
            let current = &entry.textures.current().unwrap().reservation;
            current.set_retired(false);
            if let Some(previous) = previous
                && !Arc::ptr_eq(&previous, current)
            {
                previous.set_retired(true);
            }
            // Pair retirement with trimming: a completion racing retirement is
            // either seen here or requests maintenance. Keep just one compatible spare.
            entry
                .textures
                .retain_idle_spare(|texture| texture.width == tex_w && texture.height == tex_h);
            entry.image = Rc::new(CachedImage {
                width: tex_w,
                height: tex_h,
                format: prepared.format,
            });
        }
        entry.buffer_id = buffer_id;
        entry.alpha = alpha;
        self.allocation_warning.set(false);
        // Default command buffers retain encoded Metal textures through completion;
        // this CPU-only fence additionally prevents replaceRegion while they are read.
        entry.textures.mark_read(frame);
        frame.retain_reservation(&entry.textures.current().unwrap().reservation);
        Ok(entry.textures.current().unwrap().texture.clone())
    }
}

fn retain_submitted_trace_frames(frames: &mut Vec<u64>, submitted_ids: &[u64]) {
    frames.retain(|id| submitted_ids.contains(id));
}

fn valid_pixel_range(width: i32, height: i32, bytes_per_row: usize, len: usize) -> bool {
    let row_bytes = (width.max(0) as usize).checked_mul(4);
    let required = (height.max(0) as usize)
        .checked_sub(1)
        .and_then(|rows| rows.checked_mul(bytes_per_row))
        .and_then(|prefix| prefix.checked_add(row_bytes?));
    width > 0
        && height > 0
        && row_bytes.is_some_and(|row_bytes| bytes_per_row >= row_bytes)
        && required.is_some_and(|required| len >= required)
}

fn texture_admission_result(
    error: Option<BudgetError>,
    retry_in_place: bool,
    reclaimable_readers: bool,
) -> PixelDrawResult {
    // Idle current images cannot be silently evicted: their wl_buffers were
    // released. The fair share prevents monopoly; exhausted idle capacity and
    // impossible requests must fail explicitly, not wait for nonexistent work.
    if error == Some(BudgetError::Pressure) && (retry_in_place || reclaimable_readers) {
        PixelDrawResult::Deferred
    } else {
        PixelDrawResult::Rejected
    }
}

fn texture_preflight_result(
    error: Option<BudgetError>,
    retry_in_place: bool,
    reclaimable_readers: bool,
    reclamation: &TextureReclamation,
) -> PixelDrawResult {
    if error == Some(BudgetError::Pressure) && (reclamation.removed || reclamation.pending) {
        PixelDrawResult::Deferred
    } else {
        texture_admission_result(error, retry_in_place, reclaimable_readers)
    }
}

fn texture_reservation_bytes(layout: MTLSizeAndAlign, width: i32, height: i32) -> Option<usize> {
    let packed = usize::try_from(width)
        .ok()?
        .checked_mul(usize::try_from(height).ok()?)?
        .checked_mul(4)?;
    if packed == 0 {
        return None;
    }
    // Heap payload sizes need not include standalone allocation page padding.
    // Reserve whole 64KiB granules (or Metal's larger alignment), and still verify
    // allocatedSize before publishing any texture. This covers 4/16/64KiB pages.
    let align = layout.align.max(64 * 1024);
    layout
        .size
        .max(packed)
        .checked_add(align - 1)
        .map(|bytes| bytes / align * align)
}

fn texture_upload_damage(
    is_current: bool,
    same_size: bool,
    damage: Option<BufferDamage>,
    width: i32,
    height: i32,
) -> Option<BufferDamage> {
    if is_current && same_size {
        damage
    } else {
        Some(BufferDamage {
            x: 0,
            y: 0,
            width,
            height,
        })
    }
}

fn coalesce_damage(damage: &[BufferDamage], width: i32, height: i32) -> Option<BufferDamage> {
    let mut bounds: Option<(i32, i32, i32, i32)> = None;
    for rect in damage {
        let x1 = rect.x.clamp(0, width);
        let y1 = rect.y.clamp(0, height);
        let x2 = rect.x.saturating_add(rect.width).clamp(0, width);
        let y2 = rect.y.saturating_add(rect.height).clamp(0, height);
        if x2 <= x1 || y2 <= y1 {
            continue;
        }
        bounds = Some(match bounds {
            Some((left, top, right, bottom)) => {
                (left.min(x1), top.min(y1), right.max(x2), bottom.max(y2))
            }
            None => (x1, y1, x2, y2),
        });
    }
    bounds.map(|(x1, y1, x2, y2)| BufferDamage {
        x: x1,
        y: y1,
        width: x2 - x1,
        height: y2 - y1,
    })
}

#[cfg(test)]
#[path = "render_metal_tests.rs"]
mod headless_tests;

#[cfg(test)]
mod tests {
    use super::{BufferDamage, TextureAlpha, coalesce_damage, texture_upload_damage};

    #[test]
    fn empty_damage_routes_without_snapshot_only_for_the_same_image_layout() {
        use super::*;
        let owner = new_texture_cache();
        let gate = Arc::new(FrameGate::default());
        let frame = gate.begin().unwrap();
        let image = Rc::new(CachedImage {
            width: 2,
            height: 3,
            format: Format::Argb8888,
        });
        let damage = Some(BufferDamage {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        });
        for (cached, width, height, format, damage, expected_copies) in [
            (None, 2, 3, Format::Argb8888, None, 1), // First frame.
            (Some(&image), 2, 3, Format::Argb8888, None, 0),
            (Some(&image), 3, 3, Format::Argb8888, None, 1),
            (Some(&image), 2, 4, Format::Argb8888, None, 1),
            (Some(&image), 2, 3, Format::Abgr8888, None, 1), // Same alpha, new channel order.
            (Some(&image), 2, 3, Format::Xrgb8888, None, 1), // New alpha contract.
            (Some(&image), 2, 3, Format::Argb8888, damage, 1),
        ] {
            let prepared = PixelPreflight {
                owner: Rc::downgrade(&owner),
                surface_id: ObjectId::null(),
                frame: Arc::downgrade(&frame),
                width,
                height,
                format,
                damage,
                resource: None,
                cached_image: cached
                    .and_then(|image| image.preflight(width, height, format, damage)),
            };
            let snapshots = Cell::new(0);
            let cached_draws = Cell::new(0);
            let copies_before = crate::render::tests::snapshot_copies();
            assert_eq!(
                prepared.draw_or_snapshot(
                    |prepared| {
                        assert!(prepared.accepts_cached_image(cached));
                        cached_draws.set(cached_draws.get() + 1);
                        PixelDrawResult::Drawn
                    },
                    |_| {
                        snapshots.set(snapshots.get() + 1);
                        let source = vec![42; (width * height * 4) as usize];
                        let pixels = crate::render::tests::snapshot_fixture(
                            smithay::wayland::shm::BufferData {
                                offset: 0,
                                width,
                                height,
                                stride: width * 4,
                                format,
                            },
                            &source,
                        )
                        .unwrap();
                        assert_eq!(pixels.len(), source.len());
                        Some(PixelDrawResult::Drawn)
                    },
                ),
                Some(PixelDrawResult::Drawn)
            );
            assert_eq!(snapshots.get(), expected_copies);
            assert_eq!(
                crate::render::tests::snapshot_copies() - copies_before,
                expected_copies
            );
            assert_eq!(cached_draws.get(), 1 - expected_copies);
        }
    }

    #[test]
    fn cached_preflight_rejects_stale_image_owner_geometry_and_frame() {
        use super::*;
        let owner = new_texture_cache();
        let gate = Arc::new(FrameGate::default());
        let frame = gate.begin().unwrap();
        let other_frame = gate.begin().unwrap();
        let image = Rc::new(CachedImage {
            width: 2,
            height: 3,
            format: Format::Argb8888,
        });
        let prepared = PixelPreflight {
            owner: Rc::downgrade(&owner),
            surface_id: ObjectId::null(),
            frame: Arc::downgrade(&frame),
            width: 2,
            height: 3,
            format: Format::Argb8888,
            damage: None,
            resource: None,
            cached_image: image.preflight(2, 3, Format::Argb8888, None),
        };
        let geometry = SurfaceMapping {
            buffer_scale: 1,
            transform: smithay::reexports::wayland_server::protocol::wl_output::Transform::Normal,
            viewport: Default::default(),
        }
        .geometry((2, 3), 1.0)
        .unwrap();
        assert_eq!(
            prepared.validate(&owner, &ObjectId::null(), geometry, Some(&frame)),
            Ok(())
        );
        assert!(prepared.accepts_cached_image(Some(&image)));
        let replaced = Rc::new(CachedImage {
            width: 2,
            height: 3,
            format: Format::Argb8888,
        });
        assert!(!prepared.accepts_cached_image(Some(&replaced)));
        assert!(!prepared.accepts_cached_image(None));
        assert_eq!(
            prepared.validate(
                &new_texture_cache(),
                &ObjectId::null(),
                geometry,
                Some(&frame)
            ),
            Err(PixelDrawResult::Rejected)
        );
        assert_eq!(
            prepared.validate(
                &owner,
                &ObjectId::null(),
                DrawGeometry {
                    width: 0,
                    ..geometry
                },
                Some(&frame)
            ),
            Err(PixelDrawResult::Rejected)
        );
        assert_eq!(
            prepared.validate(&owner, &ObjectId::null(), geometry, None),
            Err(PixelDrawResult::Deferred)
        );
        assert_eq!(
            prepared.validate(&owner, &ObjectId::null(), geometry, Some(&other_frame)),
            Err(PixelDrawResult::Deferred)
        );
        frame.complete();
        assert_eq!(
            prepared.validate(&owner, &ObjectId::null(), geometry, Some(&frame)),
            Err(PixelDrawResult::Deferred)
        );
        drop(image);
        assert!(!prepared.accepts_cached_image(Some(&replaced)));
    }

    #[test]
    fn empty_damage_can_reuse_inflight_image_without_writable_storage() {
        use super::*;
        let mut versions = TextureVersions::new();
        let image = Rc::new(CachedImage {
            width: 2,
            height: 3,
            format: Format::Argb8888,
        });
        versions
            .update_matching(|_| true, |_, _| Some(image.clone()))
            .unwrap();
        let gate = Arc::new(FrameGate::default());
        let first = gate.begin().unwrap();
        versions.mark_read(&first);
        assert!(versions.current_busy());
        let second = gate.begin().unwrap();
        let prepared = versions
            .current()
            .unwrap()
            .preflight(2, 3, Format::Argb8888, None);
        assert!(prepared.is_some());
        versions.mark_read(&second);
        first.complete();
        assert!(
            versions.current_busy(),
            "cached draws retain their own reader fence"
        );
        assert!(Rc::ptr_eq(versions.current().unwrap(), &image));
        second.complete();
        assert!(!versions.current_busy());
    }

    #[test]
    fn retaining_submitted_trace_ids_only_filters_existing_correlations_in_order() {
        let mut frames = vec![11, 22, 33, 44];
        super::retain_submitted_trace_frames(&mut frames, &[44, 22, 22, 99]);
        assert_eq!(frames, [22, 44]);
        super::retain_submitted_trace_frames(&mut frames, &[22, 44]);
        assert_eq!(frames, [22, 44]); // Idempotent, no new correlations or start events.
        super::retain_submitted_trace_frames(&mut frames, &[]);
        assert!(frames.is_empty());
    }

    #[test]
    fn upload_range_validation_remains_checked_before_any_cpu_write() {
        use super::valid_pixel_range;
        assert!(valid_pixel_range(2, 2, 16, 24));
        assert!(!valid_pixel_range(2, 2, 16, 23));
        assert!(!valid_pixel_range(2, 2, 7, 24));
        assert!(!valid_pixel_range(0, 2, 16, 24));
        assert!(!valid_pixel_range(2, 0, 16, 24));
        assert!(!valid_pixel_range(-1, 2, 16, 24));
        assert!(!valid_pixel_range(2, 3, usize::MAX, usize::MAX));
    }

    #[test]
    fn preflight_defers_just_idled_charges_even_without_reclaimable_readers() {
        use super::{BudgetError, PixelDrawResult, TextureReclamation, texture_preflight_result};
        for (removed, pending) in [(true, false), (false, true), (true, true)] {
            let reclamation = TextureReclamation { removed, pending };
            assert_eq!(
                texture_preflight_result(Some(BudgetError::Pressure), false, false, &reclamation),
                PixelDrawResult::Deferred
            );
            for error in [None, Some(BudgetError::TooLarge)] {
                assert_eq!(
                    texture_preflight_result(error, true, true, &reclamation),
                    PixelDrawResult::Rejected
                );
            }
        }
        assert_eq!(
            texture_preflight_result(
                Some(BudgetError::Pressure),
                false,
                false,
                &TextureReclamation::default(),
            ),
            PixelDrawResult::Rejected // No future work: do not defer forever.
        );
    }

    #[test]
    fn alternate_or_resized_slots_require_full_upload_even_with_empty_damage() {
        let damage = BufferDamage {
            x: 1,
            y: 2,
            width: 3,
            height: 4,
        };
        let full = BufferDamage {
            x: 0,
            y: 0,
            width: 20,
            height: 30,
        };
        assert_eq!(
            texture_upload_damage(true, true, Some(damage), 20, 30),
            Some(damage)
        );
        assert_eq!(texture_upload_damage(true, true, None, 20, 30), None);
        for (current, same_size) in [(false, false), (false, true), (true, false)] {
            assert_eq!(
                texture_upload_damage(current, same_size, Some(damage), 20, 30),
                Some(full)
            );
            assert_eq!(
                texture_upload_damage(current, same_size, None, 20, 30),
                Some(full)
            );
        }
    }

    #[test]
    fn damage_is_clipped_and_coalesced() {
        let damage = [
            BufferDamage {
                x: -5,
                y: 10,
                width: 20,
                height: 15,
            },
            BufferDamage {
                x: 80,
                y: 70,
                width: 40,
                height: 40,
            },
        ];
        assert_eq!(
            coalesce_damage(&damage, 100, 90),
            Some(BufferDamage {
                x: 0,
                y: 10,
                width: 100,
                height: 80,
            })
        );
    }

    #[test]
    fn empty_damage_skips_texture_upload() {
        assert_eq!(coalesce_damage(&[], 100, 90), None);
    }

    #[test]
    fn only_premultiplied_textures_use_the_alpha_pipeline() {
        assert!(!TextureAlpha::Opaque.uses_blending());
        assert!(TextureAlpha::Premultiplied.uses_blending());
    }

    #[test]
    fn idle_pressure_and_impossible_allocations_are_not_unwakeable_deferrals() {
        use super::{BudgetError, PixelDrawResult, texture_admission_result};
        assert_eq!(
            texture_admission_result(Some(BudgetError::Pressure), false, false),
            PixelDrawResult::Rejected
        );
        assert_eq!(
            texture_admission_result(Some(BudgetError::Pressure), true, false),
            PixelDrawResult::Deferred
        );
        assert_eq!(
            texture_admission_result(Some(BudgetError::Pressure), false, true),
            PixelDrawResult::Deferred
        );
        for retry in [false, true] {
            for reclaim in [false, true] {
                assert_eq!(
                    texture_admission_result(Some(BudgetError::TooLarge), retry, reclaim),
                    PixelDrawResult::Rejected
                );
                assert_eq!(
                    texture_admission_result(None, retry, reclaim),
                    PixelDrawResult::Rejected
                );
            }
        }
    }

    #[test]
    fn texture_budget_includes_standalone_page_padding_and_checks_overflow() {
        use super::{MTLSizeAndAlign, texture_reservation_bytes};
        assert_eq!(
            texture_reservation_bytes(
                MTLSizeAndAlign {
                    size: 33024,
                    align: 256
                },
                65,
                44
            ),
            Some(65536)
        );
        assert_eq!(
            texture_reservation_bytes(MTLSizeAndAlign { size: 0, align: 0 }, 3840, 2160),
            Some(33_226_752)
        );
        assert_eq!(
            texture_reservation_bytes(
                MTLSizeAndAlign {
                    size: usize::MAX,
                    align: 16384
                },
                1,
                1
            ),
            None
        );
        assert_eq!(
            texture_reservation_bytes(MTLSizeAndAlign { size: 1, align: 1 }, -1, 1),
            None
        );
    }
}

unsafe fn make_pipeline(
    device: &ProtocolObject<dyn MTLDevice>,
    vert: &ProtocolObject<dyn MTLFunction>,
    frag: &ProtocolObject<dyn MTLFunction>,
    blending: bool,
) -> Result<Retained<ProtocolObject<dyn MTLRenderPipelineState>>, String> {
    let desc = MTLRenderPipelineDescriptor::new();
    desc.setVertexFunction(Some(vert));
    desc.setFragmentFunction(Some(frag));

    let ca = unsafe { desc.colorAttachments().objectAtIndexedSubscript(0) };
    ca.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
    if blending {
        ca.setBlendingEnabled(true);
        // wl_shm defines alpha formats as premultiplied, so RGB must not be
        // multiplied by source alpha a second time during composition.
        ca.setSourceRGBBlendFactor(MTLBlendFactor::One);
        ca.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        ca.setSourceAlphaBlendFactor(MTLBlendFactor::One);
        ca.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
    }

    device
        .newRenderPipelineStateWithDescriptor_error(&desc)
        .map_err(|e: Retained<NSError>| format!("Pipeline error: {}", e.localizedDescription()))
}
