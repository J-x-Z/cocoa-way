import AppKit
import Metal
import QuartzCore

/// One pending revision, plus one or two admitted jobs. Only the owner holds
/// frame data. A resize reuses the original upload, never a second busy slot.
struct ConsoleMetalFIFO {
    struct Ticket: Sendable {
        let id: UInt64
        let revision: UInt64
        let slot: Int
    }

    private struct Slot {
        var revision: UInt64 = 0
        var ticket: UInt64?
        var gpuDone = false
        var displayed = false
    }

    private enum Request { case frame, redraw }
    private var slots: [Slot]
    private var serial: UInt64 = 0
    private var revision: UInt64 = 0
    private var request: Request?
    var pending: Bool { request != nil }
    private(set) var drops = 0
    var inFlight: Int { slots.filter { $0.ticket != nil }.count }

    init(depth: Int) {
        precondition((1...2).contains(depth))
        slots = Array(repeating: Slot(), count: depth)
    }

    mutating func offer() {
        if request == .frame { drops += 1 }
        revision &+= 1
        request = .frame
    }

    mutating func redraw() {
        if revision != 0 && !pending { request = .redraw }
    }

    mutating func take() -> Ticket? {
        guard pending, let index = slots.firstIndex(where: { $0.revision == revision })
            ?? slots.firstIndex(where: { $0.ticket == nil }),
              slots[index].ticket == nil else { return nil }
        request = nil
        serial &+= 1
        slots[index] = Slot(revision: revision, ticket: serial)
        return Ticket(id: serial, revision: revision, slot: index)
    }

    mutating func finish(_ ticket: Ticket, gpu: Bool = false, display: Bool = false) {
        let index = ticket.slot
        guard slots[index].ticket == ticket.id else { return }
        if gpu { slots[index].gpuDone = true }
        if display { slots[index].displayed = true }
        if slots[index].gpuDone && slots[index].displayed { slots[index].ticket = nil }
    }

    mutating func detach() {
        request = nil
        for i in slots.indices {
            // A removed layer may never present. Do not reuse a texture until
            // the GPU is done, even when the next layer has already attached.
            slots[i].displayed = true
            if slots[i].gpuDone { slots[i].ticket = nil }
        }
    }
}

/// All mutable Metal resources are confined to one serial render queue.
final class ConsoleMetalRenderer: @unchecked Sendable {
    let device: MTLDevice
    private let commands: MTLCommandQueue
    private let pipeline: MTLRenderPipelineState
    private var uploads: [(revision: UInt64, texture: MTLTexture)?]

    init?(depth: Int) {
        guard (1...2).contains(depth), let device = MTLCreateSystemDefaultDevice(),
              let commands = device.makeCommandQueue() else { return nil }
        let source = """
        #include <metal_stdlib>
        using namespace metal;
        struct Vertex { float4 position [[position]]; float2 uv; };
        vertex Vertex consoleVertex(uint id [[vertex_id]]) {
            float2 uv = float2((id << 1) & 2, id & 2);
            return {float4(uv * float2(2, -2) + float2(-1, 1), 0, 1), uv};
        }
        fragment half4 consolePixel(Vertex v [[stage_in]], texture2d<half> pixels [[texture(0)]]) {
            constexpr sampler s(coord::normalized, address::clamp_to_edge, filter::linear);
            return half4(pixels.sample(s, v.uv).rgb, 1.0h);
        }
        """
        guard let library = try? device.makeLibrary(source: source, options: nil) else { return nil }
        let descriptor = MTLRenderPipelineDescriptor()
        descriptor.vertexFunction = library.makeFunction(name: "consoleVertex")
        descriptor.fragmentFunction = library.makeFunction(name: "consolePixel")
        descriptor.colorAttachments[0].pixelFormat = .bgra8Unorm
        guard let pipeline = try? device.makeRenderPipelineState(descriptor: descriptor) else { return nil }
        self.device = device
        self.commands = commands
        self.pipeline = pipeline
        uploads = Array(repeating: nil, count: depth)
    }

    static func valid(_ frame: BridgeSurface.Frame) -> Bool {
        (1...16384).contains(frame.width) && (1...16384).contains(frame.height)
            && (frame.width * 4...65536).contains(frame.stride)
            && frame.height <= (64 << 20) / frame.stride
            && frame.pixels.count == frame.height * frame.stride
    }

    /// One synchronous upload from owned BGRX data. The Data pointer cannot
    /// escape withUnsafeBytes. The fourth channel is ignored in the shader.
    func upload(_ frame: BridgeSurface.Frame, ticket: ConsoleMetalFIFO.Ticket) -> Int? {
        guard Self.valid(frame) else { return nil }
        let index = ticket.slot
        if uploads[index]?.revision == ticket.revision { return 0 }
        let texture: MTLTexture
        if let current = uploads[index]?.texture,
           current.width == frame.width, current.height == frame.height {
            texture = current
        } else {
            uploads[index] = nil
            let desc = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm,
                width: frame.width, height: frame.height, mipmapped: false)
            desc.usage = .shaderRead
            desc.storageMode = .shared
            guard let next = device.makeTexture(descriptor: desc) else { return nil }
            texture = next
        }
        let row = 4 * frame.width
        frame.pixels.withUnsafeBytes { bytes in
            let base = bytes.baseAddress!
            if frame.stride.isMultiple(of: 4) {
                texture.replace(region: MTLRegionMake2D(0, 0, frame.width, frame.height),
                                mipmapLevel: 0, withBytes: base, bytesPerRow: frame.stride)
            } else {
                for y in 0..<frame.height {
                    texture.replace(region: MTLRegionMake2D(0, y, frame.width, 1),
                                    mipmapLevel: 0, withBytes: base.advanced(by: y * frame.stride),
                                    bytesPerRow: row)
                }
            }
        }
        uploads[index] = (ticket.revision, texture)
        return row * frame.height
    }

    func encode(_ ticket: ConsoleMetalFIFO.Ticket, into target: MTLTexture) -> MTLCommandBuffer? {
        guard let upload = uploads[ticket.slot], upload.revision == ticket.revision,
              let command = commands.makeCommandBuffer() else { return nil }
        let pass = MTLRenderPassDescriptor()
        let color = pass.colorAttachments[0]!
        color.texture = target
        color.loadAction = .clear
        color.clearColor = MTLClearColorMake(0, 0, 0, 1)
        color.storeAction = .store
        guard let encoder = command.makeRenderCommandEncoder(descriptor: pass) else { return nil }
        let source = upload.texture
        let w = Double(target.width), h = Double(target.height)
        let scale = min(w / Double(source.width), h / Double(source.height))
        let width = scale * Double(source.width), height = scale * Double(source.height)
        encoder.setViewport(MTLViewport(originX: (w - width) / 2, originY: (h - height) / 2,
                                        width: width, height: height, znear: 0, zfar: 1))
        encoder.setRenderPipelineState(pipeline)
        encoder.setFragmentTexture(source, index: 0)
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
        return command
    }
}

/// A retired layer never becomes visible again, including after an outstanding
/// nextDrawable() returns. Only AppKit changes the layer tree and geometry.
private final class ConsoleMetalTarget: @unchecked Sendable {
    let layer: CAMetalLayer
    private let lock = NSLock()
    private var live = true

    @MainActor init(device: MTLDevice, depth: Int) {
        let layer = CAMetalLayer()
        layer.device = device
        layer.pixelFormat = .bgra8Unorm
        layer.colorspace = CGColorSpace(name: CGColorSpace.sRGB)
        layer.framebufferOnly = true
        layer.isOpaque = true
        layer.displaySyncEnabled = true
        layer.presentsWithTransaction = false
        layer.allowsNextDrawableTimeout = true
        layer.maximumDrawableCount = depth + 1
        self.layer = layer
    }

    @MainActor func detach() {
        lock.withLock { live = false }
        layer.removeFromSuperlayer()
    }

    enum Event: Sendable {
        case submitted(Int)
        case completed(Bool)
        case presented(CFTimeInterval)
        case aborted(Int)
    }

    func render(_ frame: BridgeSurface.Frame, ticket: ConsoleMetalFIFO.Ticket,
                renderer: ConsoleMetalRenderer, send: @escaping @Sendable (Event) -> Void) {
        guard lock.withLock({ live }),
              let bytes = renderer.upload(frame, ticket: ticket) else {
            send(.aborted(0))
            return
        }
        guard lock.withLock({ live }), let drawable = layer.nextDrawable(),
              lock.withLock({ live }),
              let command = renderer.encode(ticket, into: drawable.texture) else {
            send(.aborted(bytes))
            return
        }
        drawable.addPresentedHandler { value in send(.presented(value.presentedTime)) }
        command.addCompletedHandler { buffer in send(.completed(buffer.status == .completed)) }
        command.present(drawable)
        send(.submitted(bytes))
        command.commit()
    }
}

@MainActor final class WindowMetal {
    struct Stats {
        fileprivate(set) var submitted = 0
        fileprivate(set) var completed = 0
        fileprivate(set) var presented = 0
        fileprivate(set) var skipped = 0
        fileprivate(set) var failed = 0
        fileprivate(set) var copyBytes = 0
        fileprivate(set) var firstPresentedTime: CFTimeInterval?
        fileprivate(set) var lastPresentedTime: CFTimeInterval?
        fileprivate(set) var lastPresentedSequence: UInt64?

        mutating func record(sequence: UInt64, time: CFTimeInterval) {
            guard time.isFinite, time > 0 else { skipped += 1; return }
            presented += 1
            firstPresentedTime = min(firstPresentedTime ?? time, time)
            if time >= (lastPresentedTime ?? 0) {
                lastPresentedTime = time
                lastPresentedSequence = sequence
            }
        }
    }

    private weak var view: NSView?
    private var renderer: ConsoleMetalRenderer?
    private let worker = DispatchQueue(label: "cocoa-way.windows.metal", qos: .userInteractive)
    private let depth: Int
    private var fifo: ConsoleMetalFIFO
    private var target: ConsoleMetalTarget?
    private var generation: UInt64 = 0
    private var latest: BridgeSurface.Frame?
    private var visible = true
    var isEnabled: Bool { renderer != nil }
    private(set) var stats = Stats()
    var queueDrops: Int { fifo.drops }
    var onPresented: ((UInt64, CFTimeInterval) -> Void)?

    init?(view: NSView, fifoDepth: Int = 1) {
        guard let renderer = ConsoleMetalRenderer(depth: fifoDepth) else { return nil }
        self.renderer = renderer
        self.depth = fifoDepth
        self.fifo = ConsoleMetalFIFO(depth: fifoDepth)
        self.view = view
        view.wantsLayer = true
        guard view.layer != nil else { return nil }
    }

    deinit {
        if let target {
            DispatchQueue.main.async { target.detach() }
        }
    }

    /// Call after ConsoleView.accept. No drawable acquisition, GPU wait or
    /// pixel upload on the main thread. False means use the underlying CG view.
    @discardableResult
    func present(_ frame: BridgeSurface.Frame) -> Bool {
        guard isEnabled, ConsoleMetalRenderer.valid(frame) else {
            clear()
            return false
        }
        latest = frame
        fifo.offer()
        pump()
        return target != nil
    }

    func resize() {
        guard isEnabled, latest != nil else { return }
        if updateLayer() { fifo.redraw() }
        pump()
    }

    func setVisible(_ value: Bool) {
        visible = value
        if value { resize() } else { detach() }
    }

    /// Reveal the lower CG view (e.g. BootMark). No old image is resubmitted.
    func clear() {
        latest = nil
        detach()
    }

    func disable() {
        clear()
        renderer = nil
    }

    func summary() -> String {
        let first = stats.firstPresentedTime.map { String($0) } ?? "none"
        let last = stats.lastPresentedTime.map { String($0) } ?? "none"
        let sequence = stats.lastPresentedSequence.map { String($0) } ?? "none"
        return "ramfb_metal fifo=\(depth) inflight=\(fifo.inFlight) pending=\(fifo.pending ? 1 : 0) " +
            "submitted=\(stats.submitted) completed=\(stats.completed) failed=\(stats.failed) " +
            "presented=\(stats.presented) skipped=\(stats.skipped) queue_drop=\(queueDrops) " +
            "copy_bytes=\(stats.copyBytes) first_presented_time=\(first) " +
            "last_presented_time=\(last) last_presented_sequence=\(sequence)"
    }

    private func detach() {
        fifo.detach()
        guard let target else { return }
        generation &+= 1
        target.detach()
        self.target = nil
        view?.needsDisplay = true
    }

    /// Size in backing pixels, not points. No polling when occluded.
    @discardableResult
    private func updateLayer() -> Bool {
        guard visible, let renderer, let view, let window = view.window, window.isVisible,
              !window.isMiniaturized, window.occlusionState.contains(.visible),
              !view.isHiddenOrHasHiddenAncestor, let root = view.layer else {
            detach()
            return false
        }
        let backing = view.convertToBacking(view.bounds).size
        let size = CGSize(width: backing.width.rounded(), height: backing.height.rounded())
        guard size.width >= 1, size.height >= 1, size.width <= 16384, size.height <= 16384 else {
            detach()
            return false
        }
        let next = target ?? ConsoleMetalTarget(device: renderer.device, depth: depth)
        let layer = next.layer
        guard layer.superlayer !== root || layer.frame != root.bounds ||
                layer.contentsScale != window.backingScaleFactor || layer.drawableSize != size else {
            return false
        }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layer.contentsScale = window.backingScaleFactor
        layer.frame = root.bounds
        layer.drawableSize = size
        if layer.superlayer !== root { root.addSublayer(layer) }
        CATransaction.commit()
        target = next
        return true
    }

    private func pump() {
        guard let renderer, fifo.pending, let frame = latest else { return }
        updateLayer()
        guard let target, let ticket = fifo.take() else { return }
        let sequence = frame.sequence
        let epoch = generation
        let send: @Sendable (ConsoleMetalTarget.Event) -> Void = { [weak self] event in
            DispatchQueue.main.async { [weak self] in
                self?.receive(event, ticket: ticket, sequence: sequence, epoch: epoch)
            }
        }
        worker.async { [renderer] in
            autoreleasepool { target.render(frame, ticket: ticket, renderer: renderer, send: send) }
        }
    }

    private func receive(_ event: ConsoleMetalTarget.Event, ticket: ConsoleMetalFIFO.Ticket,
                         sequence: UInt64, epoch: UInt64) {
        switch event {
        case .submitted(let bytes):
            stats.copyBytes += bytes
            stats.submitted += 1
            return
        case .completed(let success):
            fifo.finish(ticket, gpu: true, display: !success)
            if success {
                stats.completed += 1
            } else {
                stats.failed += 1
                if generation == epoch { disable() }
            }
        case .presented(let time):
            stats.record(sequence: sequence, time: time)
            fifo.finish(ticket, display: true)
            if epoch == generation && time.isFinite && time > 0 { onPresented?(sequence, time) }
        case .aborted(let bytes):
            stats.copyBytes += bytes
            fifo.finish(ticket, gpu: true, display: true)
            if generation == epoch {
                stats.failed += 1
                disable()
            }
        }
        pump()
    }
}
