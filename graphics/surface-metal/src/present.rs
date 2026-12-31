use super::*;
use block2::RcBlock;
use objc2_quartz_core::CAMetalDrawable;
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicUsize, Ordering},
};

#[cfg(test)]
mod tests;

const MAX_PRESENTS: usize = 2;
const MAX_OVERLAYS: usize = cocoa_way_core::raster::MAX_POPUPS;
const BACKGROUND: MTLClearColor = MTLClearColor {
    red: 16.0 / 255.0,
    green: 16.0 / 255.0,
    blue: 16.0 / 255.0,
    alpha: 1.0,
};

const SHADERS: &str = r#"
#include <metal_stdlib>
using namespace metal;
struct Vertex { float4 position [[position]]; float2 uv; };
inline Vertex vertex_at(float2 p, float2 uv) {
    return {float4(2.0f * p.x - 1.0f, 1.0f - 2.0f * p.y, 0.0f, 1.0f), uv};
}
vertex Vertex fit_vertex(uint id [[vertex_id]]) {
    float2 uv = float2(id & 1u, id >> 1u);
    return vertex_at(uv, uv);
}
struct Quad { float4 bounds, uv; };
vertex Vertex overlay_vertex(uint id [[vertex_id]], constant Quad &q [[buffer(0)]]) {
    float2 corner = float2(id & 1u, id >> 1u);
    return vertex_at(mix(q.bounds.xy, q.bounds.zw, corner), mix(q.uv.xy, q.uv.zw, corner));
}
fragment float4 fit_fragment(Vertex v [[stage_in]], texture2d<float> src [[texture(0)]]) {
    constexpr sampler s(coord::normalized, address::clamp_to_edge, filter::linear);
    return src.sample(s, v.uv);
}
"#;

/// Shared by presentation and hit testing. Use the same valid logical size
/// passed to present_layers_with_notice, not the backing texture dimensions.
pub fn viewport(size: Size, width: usize, height: usize) -> MTLViewport {
    let (w, h) = (f64::from(size.w), f64::from(size.h));
    let (tw, th) = (width as f64, height as f64);
    let scale = (tw / w).min(th / h);
    let width = (w * scale).round().max(1.0);
    let height = (h * scale).round().max(1.0);
    MTLViewport {
        originX: ((tw - width) / 2.0).floor(),
        originY: ((th - height) / 2.0).floor(),
        width,
        height,
        znear: 0.0,
        zfar: 1.0,
    }
}

#[cfg(feature = "linear-game")]
const PACKED_SHADERS: &str = r#"
// Same normalized clamp-to-edge bilinear filter as fit_fragment. No padding
// is present between rows, including the last row of a clipped popup.
fragment float4 packed_fragment(Vertex v [[stage_in]],
                                const device uchar4 *src [[buffer(0)]],
                                constant uint4 &info [[buffer(1)]]) {
    const uint2 last = info.xy - 1u;
    float2 pos = clamp(v.uv * float2(info.xy) - 0.5f, float2(0), float2(last));
    uint2 lo = uint2(pos), hi = min(lo + 1u, last);
    float2 f = pos - float2(lo);
    uint y = lo.y * info.x, next = hi.y * info.x;
    float4 a = mix(float4(src[y + lo.x]), float4(src[y + hi.x]), f.x);
    float4 b = mix(float4(src[next + lo.x]), float4(src[next + hi.x]), f.x);
    float4 rgba = mix(a, b, f.y).bgra * (1.0f / 255.0f);
    if (info.z != 0u) rgba.a = 1.0f;
    return rgba;
}
"#;

pub(super) struct Presenter {
    pipeline: Metal<dyn MTLRenderPipelineState>,
    overlay_pipeline: Metal<dyn MTLRenderPipelineState>,
    #[cfg(feature = "linear-game")]
    packed: [Metal<dyn MTLRenderPipelineState>; 2],
    in_flight: Arc<AtomicUsize>,
    trace: bool,
    limit: usize,
}

/// A popup in absolute, top-left logical coordinates of the root, not of
/// the preceding popup. The source must share the root's upload queue.
pub struct Overlay<'a> {
    pub source: &'a mut MetalReceiver,
    pub x: i32,
    pub y: i32,
    pub logical: Size,
}

fn check_logical(size: Size) -> Result<()> {
    // Wayland logical extents are positive signed integers, not texture sizes.
    if size.w == 0 || size.h == 0 || size.w.max(size.h) > i32::MAX as u32 {
        return Err(Error::new(ErrorKind::InvalidInput, "invalid logical size"));
    }
    Ok(())
}

impl Overlay<'_> {
    // Clip in logical space before converting to floats. Both rectangles
    // follow the same cut, so a clipped edge never rescales the whole popup.
    fn quad(&self, root: Size) -> Option<[f32; 8]> {
        fn axis(offset: i32, length: u32, limit: u32) -> Option<[f32; 4]> {
            let start = i64::from(offset);
            let lo = start.max(0);
            let hi = (start + i64::from(length)).min(i64::from(limit));
            if lo >= hi {
                return None;
            }
            Some([
                lo as f32 / limit as f32,
                hi as f32 / limit as f32,
                (lo - start) as f32 / length as f32,
                (hi - start) as f32 / length as f32,
            ])
        }
        let [x0, x1, u0, u1] = axis(self.x, self.logical.w, root.w)?;
        let [y0, y1, v0, v1] = axis(self.y, self.logical.h, root.h)?;
        Some([x0, y0, x1, y1, u0, v0, u1, v1])
    }
}

// The callbacks can arrive in either order. In particular, a zero from the
// drawable must not mask a later command error, or vice versa.
#[derive(Debug, Default)]
struct Callbacks {
    command: OnceLock<MTLCommandBufferStatus>,
    drawable: OnceLock<f64>,
}

/// Nonblocking receipt. Retaining this does not hold a drawable or command.
#[derive(Debug, Clone)]
pub struct Presentation {
    pub serial: u64,
    callbacks: Arc<Callbacks>,
    timing: Option<Arc<CommandTimes>>,
}

#[derive(Debug, Default)]
struct CommandTimes {
    encode: f64,
    commit: OnceLock<f64>,
    gpu: OnceLock<(f64, f64)>,
}

impl Presentation {
    fn new(serial: u64) -> Self {
        Self {
            serial,
            callbacks: Arc::default(),
            timing: None,
        }
    }

    /// Final status from the present command's completion handler, if called.
    pub fn command_status(&self) -> Option<MTLCommandBufferStatus> {
        self.callbacks.command.get().copied()
    }

    /// Opt-in QA only: media-clock encode, commit call and GPU interval.
    /// This is the host composite, not the guest render or the display time.
    pub fn command_times(&self) -> Option<[f64; 4]> {
        let t = self.timing.as_ref()?;
        let &(begin, end) = t.gpu.get()?;
        (self.command_status()? == MTLCommandBufferStatus::Completed
            && begin.is_finite()
            && end.is_finite()
            && begin > 0.
            && end >= begin)
            .then_some([t.encode, *t.commit.get()?, begin, end])
    }

    /// True only if the drawable callback supplied zero (no confirmed display).
    pub fn drawable_returned_zero(&self) -> bool {
        self.callbacks.drawable.get() == Some(&0.0)
    }

    /// Presentation credit, not evidence of a positive display timestamp.
    /// A drawable may signal before its command completion is delivered.
    #[cfg(feature = "display-credit")]
    pub fn display_feedback(&self) -> Option<f64> {
        if self.command_status() == Some(MTLCommandBufferStatus::Error) {
            return Some(0.0);
        }
        self.callbacks.drawable.get().copied()
    }

    /// A failed command is terminal even if the drawable callback never runs.
    pub fn is_pending(&self) -> bool {
        match self.command_status() {
            Some(MTLCommandBufferStatus::Error) => false,
            Some(MTLCommandBufferStatus::Completed) => self.callbacks.drawable.get().is_none(),
            _ => true,
        }
    }

    /// Only a successful command and Metal's positive, finite drawable
    /// presentedTime confirm display. Never a commit, callback or GPU time.
    pub fn presented_time(&self) -> Option<f64> {
        if self.command_status()? != MTLCommandBufferStatus::Completed {
            return None;
        }
        let time = *self.callbacks.drawable.get()?;
        (time.is_finite() && time > 0.0).then_some(time)
    }

    fn track_command(
        &self,
        command: &ProtocolObject<dyn MTLCommandBuffer>,
        in_flight: &Arc<AtomicUsize>,
    ) {
        let callbacks = self.callbacks.clone();
        let timing = self.timing.clone();
        let outstanding = in_flight.clone();
        let completed = RcBlock::new(move |c: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
            // SAFETY: Metal supplies the completed command for this callback.
            let command = unsafe { c.as_ref() };
            if let Some(trace) = &timing {
                // SAFETY: GPU timestamps are read only at command completion.
                let _ = trace
                    .gpu
                    .set(unsafe { (command.GPUStartTime(), command.GPUEndTime()) });
            }
            let _ = callbacks.command.set(command.status());
            outstanding.fetch_sub(1, Ordering::Release);
        });
        // SAFETY: Metal copies the block before returning. The command has
        // not been committed, so completion cannot precede the increment.
        unsafe { command.addCompletedHandler(NonNull::from(&*completed).as_ptr()) };
        in_flight.fetch_add(1, Ordering::Relaxed);
    }
}

impl MetalReceiver {
    /// Share compiled pipelines, not per-surface resources or damage history.
    pub fn sibling(&self) -> Result<Self> {
        let queue = self
            .device
            .newCommandQueue()
            .ok_or(Error::other("Metal queue"))?;
        Ok(self.receiver_on(queue))
    }

    /// Create an empty popup receiver. Uploads and draws stay ordered on the
    /// same queue; the frame, upload slots and serial are independent.
    pub fn overlay(&self) -> Result<MetalReceiver> {
        Ok(self.receiver_on(self.queue.clone()))
    }

    fn receiver_on(&self, queue: Metal<dyn MTLCommandQueue>) -> Self {
        Self {
            device: self.device.clone(),
            queue,
            pipeline: self.pipeline.clone(),
            slots: Default::default(),
            frame: None,
            serial: 0,
            #[cfg(feature = "linear-game")]
            linear_game_frames: 0,
            #[cfg(feature = "linear-game")]
            packed_game_frames: 0,
            presenter: self.presenter.as_ref().map(|p| Presenter {
                pipeline: p.pipeline.clone(),
                overlay_pipeline: p.overlay_pipeline.clone(),
                #[cfg(feature = "linear-game")]
                packed: p.packed.clone(),
                in_flight: Arc::default(),
                trace: p.trace,
                limit: p.limit,
            }),
        }
    }

    /// On backpressure, wake once behind all queued uploads. A hidden
    /// window may never receive another display tick.
    pub fn after_uploads(&self, wake: impl Fn() + Send + Sync + 'static) -> Result<()> {
        autoreleasepool(|_| {
            let fence = self
                .queue
                .commandBuffer()
                .ok_or(Error::other("Metal completion"))?;
            let completed =
                RcBlock::new(move |_: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
                    wake();
                });
            // SAFETY: the uncommitted fence copies and owns the callback.
            unsafe { fence.addCompletedHandler(NonNull::from(&*completed).as_ptr()) };
            fence.commit();
            Ok(())
        })
    }
    /// Assign to the app-owned CAMetalLayer before acquiring any drawables.
    pub fn device(&self) -> &ProtocolObject<dyn MTLDevice> {
        &self.device
    }

    /// Compile once at setup, outside the display loop. No layer is required.
    pub fn prepare_present(&mut self) -> Result<()> {
        if self.presenter.is_none() {
            self.presenter = Some(autoreleasepool(|_| Presenter::new(&self.device))?);
        }
        Ok(())
    }

    /// Check before acquiring a drawable. This cannot predict layer availability.
    pub fn can_present(&self) -> bool {
        self.frame.is_some() && self.has_present_credit()
    }

    pub(crate) fn has_present_credit(&self) -> bool {
        self.presenter
            .as_ref()
            .is_some_and(|p| p.in_flight.load(Ordering::Acquire) < p.limit)
    }

    /// Configure a measurement before the first presentation, never mid-flight.
    pub fn trace_present(&mut self, limit: usize) -> Result<()> {
        let p = self.presenter.as_mut().ok_or(ErrorKind::NotFound)?;
        if !(1..=MAX_PRESENTS).contains(&limit) || p.in_flight.load(Ordering::Acquire) != 0 {
            return Err(ErrorKind::InvalidInput.into());
        }
        p.trace = true;
        p.limit = limit;
        Ok(())
    }

    /// Enqueue a render of the latest submission, including redraws after resize.
    /// Pass a fresh, unpresented BGRA8Unorm drawable on this receiver's device
    /// (framebuffer-only is fine, presentsWithTransaction must be false). Drop
    /// the caller's drawable reference promptly; poll the receipt on later ticks.
    /// WouldBlock means two present commands are outstanding; retry next tick.
    pub fn present_latest(
        &mut self,
        drawable: &ProtocolObject<dyn CAMetalDrawable>,
    ) -> Result<Presentation> {
        self.present_latest_with_notice(drawable, |_, _| {})
    }

    /// Notify the viewer when the drawable callback fires, including zero-time
    /// callbacks. The command can still fail; only the receipt confirms display.
    /// Called on a Metal thread: enqueue a notice, never block or touch AppKit.
    pub fn present_latest_with_notice(
        &mut self,
        drawable: &ProtocolObject<dyn CAMetalDrawable>,
        notify: impl Fn(u64, f64) + Send + Sync + 'static,
    ) -> Result<Presentation> {
        self.present_with_notice(drawable, None, &mut [], notify)
    }

    /// Fit the root's logical size to the drawable and composite up to eight
    /// premultiplied popups, back to front, clipped to that fitted viewport.
    /// Use `overlay()`, not `sibling()`, for sources. The drawable contract
    /// and callback threading match `present_latest_with_notice`; both the
    /// receipt and notice identify only the root submission.
    pub fn present_layers_with_notice(
        &mut self,
        drawable: &ProtocolObject<dyn CAMetalDrawable>,
        logical: Size,
        overlays: &mut [Overlay<'_>],
        notify: impl Fn(u64, f64) + Send + Sync + 'static,
    ) -> Result<Presentation> {
        self.present_with_notice(drawable, Some(logical), overlays, notify)
    }

    fn present_with_notice(
        &mut self,
        drawable: &ProtocolObject<dyn CAMetalDrawable>,
        logical: Option<Size>,
        overlays: &mut [Overlay<'_>],
        notify: impl Fn(u64, f64) + Send + Sync + 'static,
    ) -> Result<Presentation> {
        autoreleasepool(|_| {
            // A known failed patch must invalidate the retained base just as in submit.
            self.available().inspect_err(|_| self.frame = None)?;
            let frame = self.frame.as_ref().ok_or(ErrorKind::NotFound)?;
            let presenter = self
                .presenter
                .as_ref()
                .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "call prepare_present first"))?;
            if !self.can_present() {
                return Err(ErrorKind::WouldBlock.into());
            }
            // SAFETY: CAMetalDrawable supplies a retained texture; encode checks
            // its device, dimensions and format before binding it as a target.
            let target = unsafe { drawable.texture() };
            let logical = logical.unwrap_or(frame.desc.pixels);
            let begin = presenter
                .trace
                .then(|| objc2_quartz_core::CACurrentMediaTime());
            let command = presenter.encode(&self.queue, frame, &target, logical, overlays)?;
            let serial = self.serial;
            let mut receipt = Presentation::new(serial);
            let callbacks = receipt.callbacks.clone();
            let presented = RcBlock::new(move |d: NonNull<ProtocolObject<dyn MTLDrawable>>| {
                // SAFETY: Metal supplies a live drawable for this callback.
                let time = unsafe { d.as_ref().presentedTime() };
                let _ = callbacks.drawable.set(time);
                notify(serial, time);
            });
            // SAFETY: Metal copies the block before presentation. Neither
            // handler retains the receiver, command or drawable.
            unsafe { drawable.addPresentedHandler(NonNull::from(&*presented).as_ptr()) };
            if let Some(encode) = begin {
                receipt.timing = Some(Arc::new(CommandTimes {
                    encode,
                    commit: OnceLock::new(),
                    gpu: OnceLock::new(),
                }));
            }
            receipt.track_command(&command, &presenter.in_flight);
            command.presentDrawable(ProtocolObject::from_ref(drawable));
            if let Some(timing) = &receipt.timing {
                let _ = timing.commit.set(objc2_quartz_core::CACurrentMediaTime());
            }
            command.commit();
            Ok(receipt)
        })
    }
}

impl Presenter {
    fn new(device: &ProtocolObject<dyn MTLDevice>) -> Result<Self> {
        #[cfg(feature = "linear-game")]
        let code = [SHADERS, PACKED_SHADERS].concat();
        #[cfg(not(feature = "linear-game"))]
        let code = SHADERS;
        let library = device
            .newLibraryWithSource_options_error(&NSString::from_str(code.as_ref()), None)
            .map_err(|e| Error::other(e.localizedDescription().to_string()))?;
        let function = |name: &str| {
            library
                .newFunctionWithName(&NSString::from_str(name))
                .ok_or_else(|| Error::other(format!("Metal function {name}")))
        };
        let desc = MTLRenderPipelineDescriptor::new();
        desc.setVertexFunction(Some(&*function("fit_vertex")?));
        desc.setFragmentFunction(Some(&*function("fit_fragment")?));
        // SAFETY: The pipeline has one color output, at attachment zero.
        let color = unsafe { desc.colorAttachments().objectAtIndexedSubscript(0) };
        color.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        // Both texture formats already contain premultiplied color after upload.
        color.setBlendingEnabled(true);
        color.setSourceRGBBlendFactor(MTLBlendFactor::One);
        color.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        color.setSourceAlphaBlendFactor(MTLBlendFactor::One);
        color.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        let build = || {
            device
                .newRenderPipelineStateWithDescriptor_error(&desc)
                .map_err(|e| Error::other(e.localizedDescription().to_string()))
        };
        let pipeline = build()?;
        desc.setVertexFunction(Some(&*function("overlay_vertex")?));
        let overlay_pipeline = build()?;
        #[cfg(feature = "linear-game")]
        let packed = {
            desc.setFragmentFunction(Some(&*function("packed_fragment")?));
            let overlay = build()?;
            desc.setVertexFunction(Some(&*function("fit_vertex")?));
            [build()?, overlay]
        };
        Ok(Self {
            pipeline,
            overlay_pipeline,
            #[cfg(feature = "linear-game")]
            packed,
            in_flight: Arc::default(),
            trace: false,
            limit: MAX_PRESENTS,
        })
    }

    fn encode(
        &self,
        queue: &ProtocolObject<dyn MTLCommandQueue>,
        frame: &Frame,
        target: &ProtocolObject<dyn MTLTexture>,
        logical: Size,
        overlays: &mut [Overlay<'_>],
    ) -> Result<Metal<dyn MTLCommandBuffer>> {
        check_logical(logical)?;
        if overlays.len() > MAX_OVERLAYS {
            return Err(Error::new(ErrorKind::InvalidInput, "too many overlays"));
        }
        // Validate even fully clipped sources. Pin only frames actually drawn.
        let mut draws = None;
        for (i, layer) in overlays.iter_mut().enumerate() {
            check_logical(layer.logical)?;
            if !std::ptr::eq(queue, &*layer.source.queue) {
                return Err(Error::new(ErrorKind::InvalidInput, "different Metal queue"));
            }
            let quad = layer.quad(logical);
            let source = &mut *layer.source;
            source.available().inspect_err(|_| source.frame = None)?;
            let frame = source.frame.as_ref().ok_or(ErrorKind::NotFound)?;
            if let Some(quad) = quad {
                let visible = draws.get_or_insert([None; MAX_OVERLAYS]);
                visible[i] = Some((frame, quad));
            }
        }
        let (w, h) = (target.width(), target.height());
        if w == 0
            || h == 0
            || target.pixelFormat() != MTLPixelFormat::BGRA8Unorm
            || target.textureType() != MTLTextureType::MTLTextureType2D
            || target.sampleCount() != 1
            || !std::ptr::eq(&*target.device(), &*queue.device())
            || (!target.usage().is_empty()
                && !target.usage().contains(MTLTextureUsage::RenderTarget))
        {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "invalid Metal present target",
            ));
        }
        let pass = MTLRenderPassDescriptor::renderPassDescriptor();
        // SAFETY: Attachment zero matches the sole pipeline output above.
        let color = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        color.setTexture(Some(target));
        color.setLoadAction(MTLLoadAction::Clear);
        color.setClearColor(BACKGROUND);
        color.setStoreAction(MTLStoreAction::Store);
        let command = queue
            .commandBuffer()
            .ok_or_else(|| Error::other("Metal present command"))?;
        let encoder = command
            .renderCommandEncoderWithDescriptor(&pass)
            .ok_or_else(|| Error::other("Metal present encoder"))?;
        encoder.setViewport(viewport(logical, w, h));
        let draw = |source: &Frame, overlay: bool| {
            // Redraws also need a fresh hold until this command has finished.
            #[cfg(feature = "linear-game")]
            if let Some(owner) = source.pixels.lease() {
                ReceivePixels::pin(owner, &command);
            }
            let texture = |tex: &Metal<dyn MTLTexture>| {
                encoder.setRenderPipelineState(if overlay {
                    &self.overlay_pipeline
                } else {
                    &self.pipeline
                });
                // SAFETY: shader-readable texture on this queue's device.
                unsafe { encoder.setFragmentTexture_atIndex(Some(tex), 0) };
            };
            match &source.pixels {
                FramePixels::Uploaded(tex) => texture(tex),
                #[cfg(feature = "linear-game")]
                FramePixels::Linear(tex, _) => texture(tex),
                #[cfg(feature = "linear-game")]
                FramePixels::Packed(buffer, _) => {
                    let Size { w, h } = source.desc.pixels;
                    let info = [w, h, u32::from(source.desc.format == Format::Xrgb8888), 0];
                    encoder.setRenderPipelineState(&self.packed[usize::from(overlay)]);
                    // SAFETY: sample() checked tight pitch, device and allocation;
                    // the shader clamps all four taps. Metal copies info now.
                    unsafe {
                        encoder.setFragmentBuffer_offset_atIndex(Some(buffer), 0, 0);
                        encoder.setFragmentBytes_length_atIndex(
                            NonNull::from(&info).cast(),
                            size_of_val(&info),
                            1,
                        );
                    }
                }
            }
            // SAFETY: the strip uses only vertex IDs 0..4 and, for overlays,
            // the two float4s installed below.
            unsafe {
                encoder.drawPrimitives_vertexStart_vertexCount(
                    MTLPrimitiveType::TriangleStrip,
                    0,
                    4,
                );
            }
        };
        draw(frame, false);
        if let Some(draws) = &draws {
            for (source, quad) in draws.iter().flatten() {
                // SAFETY: Metal copies the two float4s into vertex buffer 0.
                unsafe {
                    encoder.setVertexBytes_length_atIndex(
                        NonNull::from(quad).cast(),
                        size_of_val(quad),
                        0,
                    );
                }
                draw(source, true);
            }
        }
        encoder.endEncoding();
        Ok(command)
    }
}
