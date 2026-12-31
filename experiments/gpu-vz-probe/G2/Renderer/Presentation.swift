import AppKit
import Darwin
import Metal
import QuartzCore
import Virtualization

// Private test seat, never a global event tap. A separate vsock stream lets
// the Guest deliver transitions while the staging slot is still read-only.
private final class WaylandKeyChannel {
    static let port: UInt32 = 31921
    let listener = VZVirtioSocketListener()
    private var connection: VZVirtioSocketConnection?
    private var source: DispatchSourceRead?
    private var accepted = false
    private var outstanding: [Data] = []
    private var echo = Data()
    private var right = true

    func accept(_ incoming: VZVirtioSocketConnection, fail: @escaping () -> Void) -> Bool {
        guard !accepted else { return false }
        let fd = incoming.fileDescriptor
        guard fcntl(fd, F_SETFL, O_NONBLOCK) != -1 else { return false }
        accepted = true
        connection = incoming
        let reader = DispatchSource.makeReadSource(fileDescriptor: fd, queue: .main)
        source = reader
        reader.setCancelHandler { withExtendedLifetime(incoming) {} }
        reader.setEventHandler { [weak self] in
            guard let self, self.source != nil else { return }
            var bytes = [UInt8](repeating: 0, count: 20 - self.echo.count)
            let n = read(fd, &bytes, bytes.count)
            if n < 0 && (errno == EAGAIN || errno == EINTR) { return }
            if n == 0 && self.outstanding.isEmpty && self.echo.isEmpty { self.close(); return }
            guard n > 0 else { fail(); return }
            self.echo.append(contentsOf: bytes.prefix(n))
            guard self.echo.count == 20 else { return }
            let returned = CACurrentMediaTime()
            guard self.echo == self.outstanding.first else { fail(); return }
            self.outstanding.removeFirst()
            g2emit("g2_wayland_key_echo", ["sequence": GPUWire.u32(self.echo, 4), "returned_s": returned])
            self.echo.removeAll(keepingCapacity: true)
        }
        reader.resume()
        return true
    }

    func sendPair(_ seq: UInt32, marker: UInt64, ready: CFTimeInterval) -> Bool {
        guard let connection, outstanding.count < 4 else { return false }
        var record = Data()
        GPUWire.append(UInt32(0x314b3247), to: &record)
        GPUWire.append(seq, to: &record)
        GPUWire.append(marker, to: &record)
        GPUWire.append(UInt32(right ? 106 : 105), to: &record) // Linux KEY_RIGHT / KEY_LEFT
        let sent = CACurrentMediaTime()
        guard record.withUnsafeBytes({
            send(connection.fileDescriptor, $0.baseAddress, $0.count, MSG_NOSIGNAL)
        }) == record.count else { return false }
        outstanding.append(record)
        right.toggle()
        g2emit("g2_wayland_key", ["sequence": seq, "sent_s": sent, "ready_s": ready, "reserved": true])
        return true
    }

    func close() {
        source?.cancel()
        source = nil
        connection = nil
    }
}

final class VenusPresentation: NSObject, VZVirtioSocketListenerDelegate {
    static let port: UInt32 = 31920
    private static let magic: UInt32 = 0x32505247
    private let markerOffset: Int
    private let width: Int, height: Int
    private let maximumFrames: UInt32
    private let benchmark: Bool
    private let wayland: Bool
    private var frameReceived: CFTimeInterval = 0
    private static let sampleLines = 4...12
    private var previousRow: [UInt32] = []
    private let reserveBridge: Bool
    private let keyChannel: WaylandKeyChannel?
    private let timedKeys: Bool
    private let sustained: Bool
    private var waitingForMotion = false, moving = false
    private var pendingKeys: [(id: UInt32, ready: CFTimeInterval)] = []
    private var keyTrace: DispatchSourceTimer?
    private var responseReady: CFTimeInterval = 0
    private let checkRow: MTLBuffer?
    private let latency: Bool
    private let reverse: Bool
    private var nextEvent: CFTimeInterval = 0
    private struct Stimulus {
        let index: UInt32, sampled: CFTimeInterval, preWait: UInt64
        var scheduled: CFTimeInterval = 0
        var returned: CFTimeInterval = 0
    }
    private var stimulus = Stimulus(index: 0, sampled: 0, preWait: 0)
    private var reserved: CAMetalDrawable?
    private struct FrameSample {
        let ring0, ring1, drawableWait, composite, gpu, mainTurn: UInt64
        let input: Stimulus
    }
    private var samples: [FrameSample] = []
    private var mainTurn: UInt64 = 0
    private var presented: [UInt32: Double] = [:]

    private final class InputView: NSView {
        var click: UInt32 = 0, drag: UInt32 = 0, location: UInt32 = 0
        override var acceptsFirstResponder: Bool { true }
        override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
        override func mouseDown(with event: NSEvent) { click &+= 1; record(event) }
        override func mouseDragged(with event: NSEvent) { drag &+= 1; record(event) }
        private func record(_ event: NSEvent) {
            let point = convert(event.locationInWindow, from: nil)
            let x = UInt32(max(0, min(31, point.x * 32 / max(bounds.width, 1))))
            let y = UInt32(max(0, min(31, (bounds.height - point.y) * 32 / max(bounds.height, 1))))
            location = (y << 5) | x
        }
    }

    private let gpu: VenusVZProvider
    private let device: MTLDevice
    private let queue: MTLCommandQueue
    private let pipeline: MTLRenderPipelineState
    private var engine = "native"
    private var commandSamples: [UInt64] = []
    private var rawRGBSamples: [Int] = []
    #if CW_AETHER_GRAPHICS
    private var aether: AetherFrame?
    #endif
    private let layer = CAMetalLayer()
    private let acquireQueue = DispatchQueue(label: "dev.cocoaway.gpu.drawable", qos: .userInitiated,
                                             autoreleaseFrequency: .workItem)
    private let view = InputView()
    private let window: NSWindow
    private let listener = VZVirtioSocketListener()
    private var connection: VZVirtioSocketConnection?
    private var source: DispatchSourceRead?
    private var frame = Data()
    private var inFlight = false, connected = false
    private var next: UInt32 = 1, lastFence = 0
    private var leaseIdentity: (epoch: UInt64, resource: UInt32, marker: UInt64)?
    private var lastExtent = CGSize.zero, lastInput: (UInt32, UInt32) = (0, 0)

    init(gpu: VenusVZProvider, namespace: String, profile: VenusGraphicsProfile) throws {
        let prefix = "metal-vz-graphics-present-bench-"
        benchmark = namespace.hasPrefix(prefix)
        latency = namespace.hasPrefix(prefix + "latency-")
        reverse = namespace.hasPrefix(prefix + "latency-r-")
        wayland = profile.isBridge
        let wl = "metal-vz-graphics-present-wl-"
        let arm = wayland ? namespace.dropFirst(wl.count).prefix(2) : ""
        let split = ["i-", "s-", "a-", "p-"].contains(String(arm))
        timedKeys = ["t-", "s-", "a-", "p-"].contains(String(arm))
        keyChannel = split ? WaylandKeyChannel() : nil
        reserveBridge = split || timedKeys || (wayland && namespace.hasPrefix(wl + "r-"))
        let fullHD = profile == .singleHD || profile == .bridge1080
        let passive = benchmark || wayland
        width = passive ? (fullHD ? 1920 : 1280) : 32
        height = passive ? (fullHD ? 1080 : 720) : 32
        markerOffset = width * height * 4
        sustained = wayland && namespace.range(of: "^metal-vz-graphics-present-wl-[ap]-0[0-9]{2}-hd$",
                                                options: .regularExpression) != nil
        maximumFrames = wayland ? (sustained ? 1449 : 128) : (benchmark ? 600 : 1200)
        gpu.measureSubmits = benchmark
        guard let device = MTLCreateSystemDefaultDevice(), let queue = device.makeCommandQueue() else { throw GPUCode.unspecified }
        checkRow = wayland ? device.makeBuffer(length: width * 4 * Self.sampleLines.count, options: .storageModeShared) : nil
        guard !wayland || checkRow != nil else { throw GPUCode.unspecified }
        let library = try device.makeLibrary(source: """
            #include <metal_stdlib>
            using namespace metal;
            struct Vertex { float4 position [[position]]; float2 uv; };
            vertex Vertex vertex_main(uint i [[vertex_id]]) {
                const float2 uv = i == 0 ? float2(0,0) : i == 1 ? float2(2,0) : float2(0,2);
                return {float4(uv.x * 2 - 1, 1 - uv.y * 2, 0, 1), uv};
            }
            fragment float4 fragment_main(Vertex in [[stage_in]], device const uchar4* surface [[buffer(0)]]) {
                const float2 extent = float2(\(width), \(height));
                const uint2 p = uint2(clamp(in.uv * extent, float2(0), extent - 1.0f));
                const float4 color = float4(surface[p.y * \(width) + p.x]) / 255.0f;
                return \(wayland ? "float4(color.bgr, 1.0f)" : "color");
            }
            """, options: nil)
        let descriptor = MTLRenderPipelineDescriptor()
        descriptor.vertexFunction = library.makeFunction(name: "vertex_main")
        descriptor.fragmentFunction = library.makeFunction(name: "fragment_main")
        descriptor.colorAttachments[0].pixelFormat = .bgra8Unorm
        self.pipeline = try device.makeRenderPipelineState(descriptor: descriptor)
        #if CW_AETHER_GRAPHICS
        if ProcessInfo.processInfo.environment["G2_AETHER_PRESENT"] == "1" {
            guard sustained && fullHD && arm == "p-" else { throw GPUCode.unspecified }
            let pass = try AetherFrame(device: device, msl: G2Shader.msl, width: width,
                height: height, stride: width, destinationWidth: width, destinationHeight: height)
            let warm = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm,
                width: width, height: height, mipmapped: false)
            warm.storageMode = .private
            warm.usage = .renderTarget
            guard let target = device.makeTexture(descriptor: warm) else { throw GPUCode.unspecified }
            try pass.warm(target: target)
            aether = pass
            engine = "aether-" + G2Shader.pin
        }
        #endif
        self.gpu = gpu; self.device = device; self.queue = queue
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: passive ? 640 : 520, height: passive ? 360 : 420),
            styleMask: passive ? [.borderless] : [.titled, .resizable, .miniaturizable], backing: .buffered, defer: false)
        super.init()
        window.title = "Cocoa-Way GPU Presentation"
        window.ignoresMouseEvents = passive
        window.contentMinSize = NSSize(width: 240, height: 180)
        layer.device = device; layer.pixelFormat = .bgra8Unorm
        layer.displaySyncEnabled = true
        layer.framebufferOnly = !wayland
        layer.maximumDrawableCount = 2
        view.wantsLayer = true; view.layer = layer
        window.contentView = view
        listener.delegate = self
    }

    func start(socket: VZVirtioSocketDevice) {
        socket.setSocketListener(listener, forPort: Self.port)
        if let keyChannel {
            keyChannel.listener.delegate = self
            socket.setSocketListener(keyChannel.listener, forPort: WaylandKeyChannel.port)
        }
        if benchmark || wayland, let screen = window.screen ?? NSScreen.main {
            // This test specifies pixels, not points. Avoid a quarter-size
            // drawable on external 1x monitors and a 4x workload on Retina.
            let size = NSSize(width: CGFloat(width) / screen.backingScaleFactor,
                              height: CGFloat(height) / screen.backingScaleFactor)
            window.setFrame(NSRect(x: screen.frame.midX - size.width / 2, y: screen.frame.midY - size.height / 2,
                                   width: size.width, height: size.height), display: false)
        } else {
            window.center()
        }
        if benchmark || wayland {
            if wayland {
                // An occluded drawable may return presentedTime == 0. Show
                // the passive lab surface without activating or taking input.
                window.orderFrontRegardless()
            } else {
                window.orderBack(nil)
            }
            if wayland {
                layer.contentsScale = window.backingScaleFactor
                layer.drawableSize = view.convertToBacking(view.bounds).size
            }
        } else {
            window.makeKeyAndOrderFront(nil)
            NSApp.activate()
        }
        var profile: [String: Any] = ["device": device.name, "port": Self.port, "engine": engine,
                                      "admission": "reserve",
                                      "display_sync": layer.displaySyncEnabled,
                                      "screen_hz": window.screen?.maximumFramesPerSecond ?? 0,
                                      "visible": window.occlusionState.contains(.visible)]
        if sustained { profile["motion_probe"] = "rgb8-step-v2" }
        g2emit("g2_present_window", profile)
    }

    func listener(_ listener: VZVirtioSocketListener, shouldAcceptNewConnection connection: VZVirtioSocketConnection,
                  from socketDevice: VZVirtioSocketDevice) -> Bool {
        if let keyChannel, listener === keyChannel.listener {
            return keyChannel.accept(connection) { [weak self] in self?.disconnect("key channel") }
        }
        guard !connected, source == nil else { return false }
        let fd = dup(connection.fileDescriptor)
        guard fd >= 0 else { return false }
        guard fcntl(fd, F_SETFL, O_NONBLOCK) != -1, fcntl(fd, F_SETFD, FD_CLOEXEC) != -1 else {
            close(fd); return false
        }
        self.connection = connection; connected = true
        let source = DispatchSource.makeReadSource(fileDescriptor: fd, queue: .main)
        self.source = source
        source.setCancelHandler { close(fd) }
        source.setEventHandler { [weak self] in self?.readFrame(fd) }
        source.resume()
        return true
    }

    private func disconnect(_ reason: String) {
        keyTrace?.cancel(); keyTrace = nil
        keyChannel?.close()
        source?.cancel(); source = nil; connection = nil; reserved = nil
        if benchmark {
            // Serialize off the measured path. A missing or zero display
            // timestamp is not equivalent to the time a command completed.
            for (index, row) in samples.enumerated() {
                var event: [String: Any] = ["sequence": index + 1, "ring0_ns": row.ring0, "ring1_ns": row.ring1,
                    "drawable_wait_ns": row.drawableWait, "composite_ns": row.composite, "gpu_ns": row.gpu,
                    "main_turn_ns": row.mainTurn,
                    "presented_s": presented[UInt32(index + 1)] ?? 0]
                if latency {
                    event["challenge"] = row.input.index
                    event["sampled_s"] = row.input.sampled
                    event["scheduled_s"] = row.input.scheduled
                    event["returned_s"] = row.input.returned
                    event["pre_wait_ns"] = row.input.preWait
                }
                g2emit("g2_bench_host", event)
            }
        }
        g2emit("g2_present_disconnected", ["reason": reason, "frames": next - 1])
    }

    private func readFrame(_ fd: Int32) {
        var input = [UInt8](repeating: 0, count: 16 - frame.count)
        let count = read(fd, &input, input.count)
        if count == 0 { disconnect("eof"); return }
        if count < 0 {
            if errno != EAGAIN && errno != EINTR { disconnect("read") }
            return
        }
        guard !inFlight else { disconnect("more than one frame in flight"); return }
        frame.append(contentsOf: input.prefix(count))
        guard frame.count == 16 else { return }
        if wayland { frameReceived = CACurrentMediaTime() }
        defer { frame.removeAll(keepingCapacity: true) }
        let seq = GPUWire.u32(frame, 4), marker = GPUWire.u64(frame, 8)
        let fence = gpu.backend.owner.gpuCompletions
        // In the wl_shm lab the CPU owns the staging slot, not the unrelated
        // app GPU queue. Its publication barrier is the vsock message + token.
        guard GPUWire.u32(frame, 0) == Self.magic, seq == next, seq <= maximumFrames, marker != 0,
              let epoch = gpu.presentationEpoch, (wayland ? fence > 0 : fence > lastFence)
        else { disconnect("frame header or GPU fence"); return }
        if let identity = leaseIdentity {
            guard identity.epoch == epoch, identity.marker == marker,
                  gpu.presentationResources.contains(identity.resource) else { disconnect("surface changed"); return }
            show(fd: fd, seq: seq, marker: marker, epoch: epoch, resource: identity.resource, fence: fence)
        } else {
            // Bind the one test allocation carrying the Guest's marker outside
            // the pixel range. Never inspect arbitrary Guest memory or a frame dump.
            let matches = gpu.presentationResources.filter { id in
                if wayland && id != UInt32(truncatingIfNeeded: marker) { return false }
                guard let use = try? gpu.backend.blobs.beginProviderUse(id: id) else { return false }
                defer { _ = try? gpu.backend.blobs.finishProviderUse(use, success: true) }
                return (try? gpu.backend.blobs.withProviderBacking(use) {
                    self.matches($0, marker: marker)
                }) == true
            }
            guard matches.count == 1, let id = matches.first else { disconnect("surface identity"); return }
            leaseIdentity = (epoch, id, marker)
            g2emit("g2_present_surface_bound", ["resource": id, "generation": epoch, "pixel_bytes": markerOffset])
            show(fd: fd, seq: seq, marker: marker, epoch: epoch, resource: id, fence: fence)
        }
    }

    private func matches(_ backing: OwnedBlobBacking, marker: UInt64) -> Bool {
        let granule = Int(VenusLabConfiguration.alignment)
        let metadata = wayland ? 16 : 8
        return backing.size == (markerOffset + metadata + granule - 1) / granule * granule &&
            UInt64(littleEndian: backing.pointer.load(fromByteOffset: markerOffset, as: UInt64.self)) == marker
    }

    private func show(fd: Int32, seq: UInt32, marker: UInt64, epoch: UInt64, resource: UInt32, fence: Int) {
        if latency { stimulus.returned = CACurrentMediaTime() }
        let start = benchmark ? DispatchTime.now().uptimeNanoseconds : 0
        guard let use = try? gpu.backend.blobs.beginProviderUse(id: resource) else { disconnect("pin"); return }
        inFlight = true
        let extent = view.convertToBacking(view.bounds).size
        if extent != lastExtent {
            layer.contentsScale = window.backingScaleFactor
            layer.drawableSize = extent
            lastExtent = extent
            g2emit("g2_present_extent", ["width": extent.width, "height": extent.height])
        }
        if let drawable = reserved {
            reserved = nil
            encode(fd: fd, seq: seq, marker: marker, epoch: epoch, resource: resource, fence: fence,
                   use: use, drawable: drawable, start: start, wait: 0)
        } else {
            acquire { [self] drawable, wait in
                encode(fd: fd, seq: seq, marker: marker, epoch: epoch, resource: resource, fence: fence,
                       use: use, drawable: drawable, start: start, wait: wait)
            }
        }
    }

    private func acquire(_ ready: @escaping (CAMetalDrawable?, UInt64) -> Void) {
        if benchmark {
            // A scheduling probe, not an input event or an input latency estimate.
            let enqueued = DispatchTime.now().uptimeNanoseconds
            DispatchQueue.main.async { [self] in mainTurn = DispatchTime.now().uptimeNanoseconds - enqueued }
        }
        // Only the potentially blocking acquisition leaves the VZ/AppKit queue.
        acquireQueue.async { [layer, benchmark] in
            let before = benchmark ? DispatchTime.now().uptimeNanoseconds : 0
            let drawable = layer.nextDrawable()
            let wait = benchmark ? DispatchTime.now().uptimeNanoseconds - before : 0
            DispatchQueue.main.async { ready(drawable, wait) }
        }
    }

    private func encodeNative(_ command: MTLCommandBuffer, _ drawable: CAMetalDrawable, _ buffer: MTLBuffer) -> Bool {
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = drawable.texture
        pass.colorAttachments[0].loadAction = .dontCare
        pass.colorAttachments[0].storeAction = .store
        guard let encoder = command.makeRenderCommandEncoder(descriptor: pass) else { return false }
        encoder.setRenderPipelineState(pipeline)
        encoder.setFragmentBuffer(buffer, offset: 0, index: 0)
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
        return true
    }

    private func encode(fd: Int32, seq: UInt32, marker: UInt64, epoch: UInt64, resource: UInt32, fence: Int,
                        use: GPUOperation, drawable: CAMetalDrawable?, start: UInt64, wait: UInt64) {
        let blobs = gpu.backend.blobs
        var submitted = false
        defer {
            if !submitted {
                _ = try? blobs.finishProviderUse(use, success: true)
                inFlight = false
            }
        }
        guard source != nil else { return }
        guard gpu.presentationEpoch == epoch, wayland || gpu.backend.owner.gpuCompletions == fence,
              gpu.presentationResources.contains(resource) else { disconnect("stale drawable"); return }
        guard let drawable else { disconnect("Metal drawable"); return }
        guard !(benchmark || wayland) || (drawable.texture.width == width && drawable.texture.height == height) else {
            disconnect("benchmark drawable extent"); return
        }
        if (benchmark || wayland) && seq == 1 {
            g2emit("g2_present_texture", ["width": drawable.texture.width, "height": drawable.texture.height,
                                           "visible": window.occlusionState.contains(.visible)])
        }
        guard let backing = try? blobs.withProviderBacking(use, { $0 }), matches(backing, marker: marker),
              let buffer = device.makeBuffer(bytesNoCopy: backing.pointer, length: backing.size,
                options: .storageModeShared, deallocator: { _, _ in withExtendedLifetime(backing) {} }),
              buffer.contents() == backing.pointer else { disconnect("native buffer import"); return }
        if latency {
            let pixel = backing.pointer.load(fromByteOffset: (height / 2 * width + width / 2) * 4, as: UInt32.self)
            let red: UInt32 = stimulus.index & 1 != 0 ? 0xff : 0
            let green: UInt32 = stimulus.index & 2 != 0 ? 0xff00 : 0
            guard UInt32(littleEndian: pixel) == (0xff000000 | red | green) else {
                disconnect("stale input patch"); return
            }
        }
        guard let command = queue.makeCommandBuffer() else { disconnect("Metal command"); return }
        let encodeStart = DispatchTime.now().uptimeNanoseconds
        #if CW_AETHER_GRAPHICS
        let ticket: AetherFrame.Ticket?
        if let aether {
            do {
                ticket = try aether.encode(command: command, target: drawable.texture, source: buffer)
            } catch {
                disconnect("Aether encode: \(error)"); return
            }
        } else {
            ticket = nil
            guard encodeNative(command, drawable, buffer) else { disconnect("Metal encoder"); return }
        }
        #else
        guard encodeNative(command, drawable, buffer) else { disconnect("Metal encoder"); return }
        #endif
        let encodeNS = DispatchTime.now().uptimeNanoseconds - encodeStart
        // Validate BGRA conversion on the actual drawable. Only the bridged
        // Wayland lab enables GPU readback; it is never in the latency arms.
        let expected: UInt32
        if let checkRow {
            guard backing.size >= markerOffset + 16,
                  backing.pointer.load(fromByteOffset: markerOffset + 8, as: UInt32.self) == seq,
                  let blit = command.makeBlitCommandEncoder() else { disconnect("Wayland generation"); return }
            expected = backing.pointer.load(fromByteOffset: markerOffset + 12, as: UInt32.self)
            for (index, line) in Self.sampleLines.enumerated() {
                blit.copy(from: drawable.texture, sourceSlice: 0, sourceLevel: 0,
                          sourceOrigin: MTLOrigin(x: 0, y: line * height / 16, z: 0),
                          sourceSize: MTLSize(width: width, height: 1, depth: 1),
                          to: checkRow, destinationOffset: index * width * 4, destinationBytesPerRow: width * 4,
                          destinationBytesPerImage: width * 4)
            }
            blit.endEncoding()
        } else { expected = 0 }
        if benchmark {
            drawable.addPresentedHandler { [weak self] drawable in
                let time = drawable.presentedTime
                DispatchQueue.main.async { self?.presented[seq] = time }
            }
        } else if wayland {
            drawable.addPresentedHandler { [frameReceived] drawable in
                g2emit("g2_present_drawable", ["sequence": seq, "received_s": frameReceived,
                                               "presented_time": drawable.presentedTime])
            }
        } else if seq == 1 || seq % 120 == 0 {
            drawable.addPresentedHandler { drawable in
                g2emit("g2_present_drawable", ["sequence": seq, "presented_time": drawable.presentedTime])
            }
        }
        submitted = true
        command.addCompletedHandler { [self, backing] completed in
            // Callback delivery is an upper bound on GPU completion, not scanout.
            let callbackTime = CACurrentMediaTime()
            #if CW_AETHER_GRAPHICS
            let success = completed.status == .completed && (ticket.map { $0.validated() && $0.pointwise } ?? true)
            #else
            let success = completed.status == .completed
            #endif
            let gpuTime = max(0, completed.gpuEndTime - completed.gpuStartTime)
            DispatchQueue.main.async { [self] in
                withExtendedLifetime(backing) {
                    let settlement = try? blobs.finishProviderUse(use, success: success)
                    guard source != nil else { return }
                    guard success, settlement?.cancelled == false, gpu.presentationEpoch == epoch else {
                        disconnect("Metal command or generation"); return
                    }
                    if let checkRow {
                        let row = checkRow.contents().assumingMemoryBound(to: UInt32.self)
                        let count = width * Self.sampleLines.count
                        if previousRow.isEmpty { previousRow = Array(repeating: 0, count: count) }
                        var hash: UInt32 = 2166136261
                        var changed = 0, rows = 0
                        var rawChanged = 0, rawRows = 0
                        // Preserve the triggering observation even if the live guard aborts
                        // before the Guest can flush its full-frame coverage receipts.
                        defer {
                            if sustained && source == nil {
                                g2emit("g2_motion_abort", ["sequence": seq, "center": hash,
                                    "preceding_raw_rgb": rawRGBSamples,
                                    "raw_changed": rawChanged, "raw_rows": rawRows.nonzeroBitCount,
                                    "changed": changed, "changed_rows": rows.nonzeroBitCount])
                            }
                        }
                        for i in 0..<count {
                            let rgb = row[i] & 0xffffff
                            hash = (hash ^ rgb) &* 16777619
                            let old = previousRow[i]
                            if rgb != old {
                                let bit = 1 << (i / width)
                                rawChanged += 1
                                rawRows |= bit
                                // v2 counts a pixel once if ANY channel moves by more
                                // than one code. Hash and raw samples stay unquantized.
                                if !sustained || abs(Int(rgb & 255) - Int(old & 255)) > 1 ||
                                    abs(Int((rgb >> 8) & 255) - Int((old >> 8) & 255)) > 1 ||
                                    abs(Int(rgb >> 16) - Int(old >> 16)) > 1 {
                                    changed += 1
                                    rows |= bit
                                }
                            }
                            previousRow[i] = rgb
                        }
                        guard hash == expected else { disconnect("Wayland pixel mismatch"); return }
                        if sustained && seq > 8 {
                            let motion = changed * 256 >= count && rows.nonzeroBitCount >= 4
                            if moving != motion {
                                guard waitingForMotion else { disconnect("unsolicited motion"); return }
                                moving = motion
                                waitingForMotion = false
                            }
                        }
                        g2emit("g2_wayland_metal", ["sequence": seq, "center": hash, "pixel_count": count,
                                                    "changed": changed, "changed_rows": rows.nonzeroBitCount,
                                                    "completed_s": callbackTime])
                        if sustained {
                            commandSamples += [encodeNS, UInt64(gpuTime * 1e9)]
                            rawRGBSamples += [rawChanged, rawRows.nonzeroBitCount]
                            if commandSamples.count >= 40 || seq == maximumFrames {
                                g2emit("g2_present_commands", ["end": seq, "encode_gpu_ns": commandSamples,
                                                               "raw_rgb": rawRGBSamples])
                                commandSamples.removeAll(keepingCapacity: true)
                                rawRGBSamples.removeAll(keepingCapacity: true)
                            }
                        }
                    }
                    if benchmark {
                        let times = gpu.takeSubmitTimes()
                        samples.append(FrameSample(ring0: times[0], ring1: times[1], drawableWait: wait,
                            composite: DispatchTime.now().uptimeNanoseconds - start,
                            gpu: UInt64(gpuTime * 1e9), mainTurn: mainTurn, input: stimulus))
                    }
                    lastFence = fence; next += 1
                    // ABBA or BAAB, indexed by the frame that will consume this ACK.
                    let middle = next > maximumFrames / 4 && next <= 3 * maximumFrames / 4
                    if wayland { responseReady = CACurrentMediaTime() }
                    if timedKeys && seq == 8 { scheduleKeys(marker: marker) }
                    // Same probe phase as the piggyback control, but the
                    // transport no longer depends on acquiring the next drawable.
                    if let keyChannel, testKey(seq),
                       !keyChannel.sendPair(seq, marker: marker, ready: responseReady) {
                        disconnect("key write or outstanding limit"); return
                    }
                    if next <= maximumFrames && (reserveBridge || (latency && middle != reverse)) {
                        acquire { [self] drawable, wait in
                            guard source != nil else { return }
                            guard let drawable, gpu.presentationEpoch == epoch else {
                                disconnect("reservation or generation"); return
                            }
                            reserved = drawable
                            acknowledge(fd: fd, seq: seq, preWait: wait)
                        }
                    } else {
                        acknowledge(fd: fd, seq: seq, preWait: 0)
                    }
                }
            }
        }
        command.present(drawable)
        command.commit()
    }

    private func testKey(_ seq: UInt32) -> Bool {
        wayland && !timedKeys && (9...120).contains(seq) && seq % 11 != 0
    }

    // A finite, off-refresh-rate trace. Deadlines, not time of dispatch, are
    // the latency origin. Neither the timer nor the private seat exists in the app.
    private func scheduleKeys(marker: UInt64) {
        let hz = max(60, window.screen?.maximumFramesPerSecond ?? 60)
        let period = sustained ? 0.1437 * (60 / Double(hz)) : min(0.0397, 2.65 / Double(hz))
        let keyCount: UInt32 = sustained ? 160 : 32
        let start = CACurrentMediaTime()
        let clock = DispatchTime.now()
        g2emit("g2_input_clock", ["interval_s": period, "start_s": start, "keys": keyCount])
        // asyncAfter's leeway grows with its delay and can batch opposite
        // transitions together. Arm only the next absolute deadline.
        let timer = DispatchSource.makeTimerSource(flags: .strict, queue: .main)
        keyTrace = timer
        var id: UInt32 = 1
        timer.setEventHandler { [weak self] in
            guard let self, self.source != nil, let trace = self.keyTrace,
                  self.leaseIdentity?.marker == marker else { return }
            let ready = start + period * Double(id)
            if CACurrentMediaTime() < ready {
                trace.schedule(deadline: clock + period * Double(id))
                return
            }
            if self.sustained {
                guard !self.waitingForMotion, CACurrentMediaTime() < ready + period else {
                    self.disconnect("overlapping timed stimuli"); return
                }
                self.waitingForMotion = true
            }
            if let stream = self.keyChannel {
                if !stream.sendPair(id, marker: marker, ready: ready) {
                    self.disconnect("timed input"); return
                }
            } else if self.pendingKeys.count < 4 {
                self.pendingKeys.append((id, ready))
            } else {
                self.disconnect("timed input backlog"); return
            }
            id += 1
            if id > keyCount {
                trace.cancel()
                self.keyTrace = nil
            } else {
                trace.schedule(deadline: clock + period * Double(id))
            }
        }
        timer.schedule(deadline: clock + period)
        timer.resume()
    }

    private func acknowledge(fd: Int32, seq: UInt32, preWait: UInt64) {
        let input = (view.click, view.drag)
        if seq == 1 || seq % 120 == 0 || input != lastInput {
            g2emit("g2_present_ack", ["sequence": seq, "vulkan_fence": lastFence, "zero_copy": !wayland,
                "clicks": input.0, "drags": input.1, "location": view.location])
        }
        lastInput = input
        var location = view.location
        if latency && seq < maximumFrames {
            // Virtual input follows an independent 27.5 ms timeline. Consume at
            // most one transition per frame, never drop an overdue transition.
            let sample = CACurrentMediaTime()
            if nextEvent == 0 { nextEvent = sample }
            location = stimulus.index
            var scheduled: CFTimeInterval = 0
            if nextEvent <= sample {
                scheduled = nextEvent
                nextEvent += 0.0275
                location = (location + UInt32.random(in: 1...3)) & 3
            }
            stimulus = Stimulus(index: location, sampled: sample, preWait: preWait, scheduled: scheduled)
        }
        let key = pendingKeys.isEmpty ? nil : pendingKeys.removeFirst()
        let sendTestKey = key != nil || (keyChannel == nil && testKey(seq))
        if wayland { location = sendTestKey ? (key?.id ?? seq) : 0 }
        var response = Data()
        for value in [Self.magic, seq, input.0, input.1, location] { GPUWire.append(value, to: &response) }
        let sent = sendTestKey ? CACurrentMediaTime() : 0
        guard response.withUnsafeBytes({ send(fd, $0.baseAddress, $0.count, MSG_NOSIGNAL) }) == response.count else {
            disconnect("frame acknowledgement"); return
        }
        if sendTestKey {
            g2emit("g2_wayland_key", ["sequence": location, "sent_s": sent, "ready_s": key?.ready ?? responseReady,
                                      "reserved": reserveBridge])
        }
        inFlight = false
    }
}
