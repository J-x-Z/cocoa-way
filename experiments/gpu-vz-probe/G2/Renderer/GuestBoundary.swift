import Foundation
import Darwin

// The aperture is address space, not permission to back all of it. A real
// Wayland swapchain can retain four linear images, unlike the single-buffer lab.
enum VenusGraphicsProfile: UInt64 {
    case single = 16, singleHD = 18, wayland720 = 24, wayland1080 = 42
    // 320x180 two-pass ES: 13.17 MiB live + one 8 MiB command replacement.
    case zink = 22
    // FEX + Wine: three live contexts, readback, staging and a command
    // pool handover. Keep the 8 MiB per-blob cap for this workload.
    case peScene = 32
    // 1080p includes a bounded handover between two 8 MiB command pools.
    // The native allocator still limits ordinary images to the original 50 MiB.
    case bridge720 = 28, bridge1080 = 58
    // A focus configure can create a second four-image swapchain before
    // releasing the first. 82 MiB live including staging + 8 MiB pool turn.
    case app1080 = 90
    // vkQuake maps two 16 MiB staging buffers in a single device allocation.
    // Only the explicitly authorized game probe can request this profile.
    case game = 192

    static func select(_ namespace: String) -> Self {
        if namespace.range(of: #"^metal-vz-graphics-fex-(coast|wine|veneer|solid)-[0-9]{3}\z"#,
                           options: .regularExpression) != nil {
            return .peScene
        }
        if namespace.range(of: #"^metal-vz-graphics-app-play-(rx-|one-|two-)?[0-9]{3}\z"#, options: .regularExpression) != nil {
            return .game
        }
        if namespace.range(of: #"^metal-vz-graphics-app-(slot-)?(hd-|keys-hd-|trace-keys-hd-|pace-keys-hd-)?[0-9]{3}\z"#, options: .regularExpression) != nil {
            return namespace.contains("-hd-") ? .app1080 : .wayland720
        }
        if namespace.range(of: #"^metal-vz-graphics-zink-(?:ra(?:128|512)-)?[0-9]{3}\z"#, options: .regularExpression) != nil {
            return .zink
        }
        if namespace.hasPrefix("metal-vz-graphics-present-wl-") {
            if namespace.hasSuffix("-720") { return .bridge720 }
            if namespace.hasSuffix("-hd") { return .bridge1080 }
        }
        if namespace.hasPrefix("metal-vz-graphics-wayland-") {
            if namespace.hasSuffix("-720") { return .wayland720 }
            if namespace.hasSuffix("-hd") { return .wayland1080 }
        }
        if namespace.hasSuffix("-hd") &&
            (namespace.hasPrefix("metal-vz-graphics-present-bench-") ||
             namespace.hasPrefix("metal-vz-graphics-offscreen-bench-")) { return .singleHD }
        return .single
    }
    var budget: UInt64 { rawValue * 1024 * 1024 }
    var isBridge: Bool { self == .bridge720 || self == .bridge1080 }
    var aperture: UInt64 {
        switch self {
        case .single, .peScene: return budget
        case .singleHD, .wayland720, .bridge720, .zink: return 32 * 1024 * 1024
        case .wayland1080, .bridge1080: return 64 * 1024 * 1024
        case .app1080: return 128 * 1024 * 1024
        case .game: return 256 * 1024 * 1024
        }
    }
}

enum VenusLabConfiguration {
    static let features: UInt32 = 0x39
    static let alignment: UInt32 = 16384
    static var bytes: Data {
        var data = Data()
        for word: UInt32 in [0, 0, 0, 1, alignment] { GPUWire.append(word, to: &data) }
        return data
    }
    static func accepts(low: UInt32, high: UInt32) -> Bool {
        low & features == features && low & ~UInt32(0x30000039) == 0
            && high & 1 == 1 && high & ~UInt32(5) == 0
    }
}

// Actual native renderer owner for the standard Guest control queue. It never
// creates a Vk allocation for an arbitrary nonzero blob ID.
final class VenusWireOwner {
    private var native: OpaquePointer?
    let caps: G2RendererCaps
    let capset: Data
    private var contexts: Set<UInt32> = []
    private var closing: [UInt32: () -> Void] = [:]
    private var resources: [UInt32: (context: UInt32, blob: UInt64)] = [:]
    private var stopping = false
    private let maximumBytes: UInt64
    var onQuiescent: (([String: Any]) -> Void)?
    private(set) var nativeOpens = 1, nativeCloses = 0
    private(set) var failures = 0
    private(set) var submissions = 0, gpuCompletions = 0
    private(set) var peakBytes: UInt64 = 0
    private var asyncPins: [UInt32] = []
    private(set) var asyncToken: UInt64 = 0
    var asyncContext: UInt32 = 0
    var counts: G2RendererCounts { native.map(g2_renderer_counts) ?? G2RendererCounts() }
    var closed: Bool { native == nil }
#if G2_VENUS_LAB
    private(set) var allocationEpoch: UInt64 = 0

    func ownsSlot(_ id: UInt32, epoch: UInt64) -> Bool {
        !stopping && epoch == allocationEpoch && resources.count == 1 &&
            resources[id]?.blob == 0 && closing.isEmpty && contexts.count == 1
    }

    // There must be exactly one boot-local staging blob, never an arbitrary
    // app allocation selected by an ID supplied by the guest.
    func exportAppSlot(expectedID: UInt32? = nil) throws -> FileHandle {
        let size: UInt64 = maximumBytes == VenusGraphicsProfile.app1080.budget ? 8 << 20 : 1 << 20
        guard !stopping, let native, resources.count == 1, let (id, entry) = resources.first,
              contexts.count == 1, contexts.contains(entry.context), entry.blob == 0,
              closing.isEmpty, counts.bytes == size, expectedID == nil || expectedID == id
        else { throw GPUCode.invalidResource }
        var type: UInt32 = 0
        var fd: Int32 = -1
        try require(g2_renderer_blob_export_fd(native, id, &type, &fd), "app staging export")
        guard fd >= 0 else { throw GPUCode.invalidResource }
        let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        var info = stat()
        guard type == 3, fstat(fd, &info) == 0, info.st_size == size,
              fcntl(fd, F_SETFD, FD_CLOEXEC) == 0 else { throw GPUCode.invalidResource }
        g2emit("g2_app_slot_bound", ["resource": id, "bytes": info.st_size, "type": type])
        return file
    }
#endif
    init(maximumBytes: UInt64 = 1024 * 1024) throws {
        self.maximumBytes = maximumBytes
        let opened = try Self.openNative(maximumBytes: maximumBytes)
        native = opened.0; caps = opened.1; capset = opened.2
    }
    private static func openNative(maximumBytes: UInt64) throws -> (OpaquePointer, G2RendererCaps, Data) {
        var handle: OpaquePointer?, metadata = G2RendererCaps()
        let result = g2_renderer_open(&handle, 1, &metadata)
        guard result == 0, let handle else { throw RendererNativeError(operation: "real Guest renderer", status: result) }
        let budgetStatus = g2_renderer_set_budget(handle, maximumBytes)
        guard budgetStatus == 0 else {
            _ = g2_renderer_close(handle)
            throw RendererNativeError(operation: "bounded Venus transport budget", status: budgetStatus)
        }
        var data = Data(count: Int(metadata.size)), size: UInt32 = 0
        let status = data.withUnsafeMutableBytes {
            g2_renderer_capset_bytes(handle, 4, 0, $0.baseAddress, $0.count, &size)
        }
        guard status == 0, size == metadata.size else {
            _ = g2_renderer_close(handle)
            throw RendererNativeError(operation: "actual capset bytes", status: status)
        }
        return (handle, metadata, data)
    }
    private func require(_ status: Int32, _ operation: String) throws {
        guard status == 0 else { throw RendererNativeError(operation: operation, status: status) }
    }
    func create(_ id: UInt32) throws {
        guard !stopping, !contexts.contains(id), !closing.keys.contains(id) else { throw GPUCode.invalidContext }
        if native == nil {
            let opened = try Self.openNative(maximumBytes: maximumBytes)
            guard opened.2 == capset else {
                _ = g2_renderer_close(opened.0)
                throw RendererNativeError(operation: "reopened capset changed", status: EIO)
            }
            native = opened.0; nativeOpens += 1
        }
        guard let native else { throw GPUCode.invalidContext }
        try require(g2_renderer_context_create(native, id, 4), "actual CTX_CREATE")
        contexts.insert(id)
    }
    func export(context: UInt32, blob: UInt64, size: UInt64, resource: UInt32,
                counts: BlobAllocationCounts) throws -> OwnedBlobBacking {
        guard contexts.contains(context), closing[context] == nil, resources[resource] == nil,
              let native else { throw GPUCode.invalidContext }
        try require(g2_renderer_blob_create(native, context, resource, blob, size, 1), "stream-backed CREATE_BLOB")
        peakBytes = max(peakBytes, g2_renderer_counts(native).bytes)
        var pointer: UnsafeMutableRawPointer?, bytes: UInt64 = 0, cache: UInt32 = 0
        let result = g2_renderer_blob_map(native, resource, &pointer, &bytes, &cache)
        guard result == 0, let pointer, bytes == size, cache == 1 else {
            if result == 0 { _ = g2_renderer_blob_unmap(native, resource) }
            if g2_renderer_blob_destroy(native, resource) != 0 { failures += 1 }
            throw RendererNativeError(operation: "real Guest blob backing", status: result == 0 ? EIO : result)
        }
        resources[resource] = (context, blob)
#if G2_VENUS_LAB
        allocationEpoch &+= 1
#endif
        do {
            let graphics = VenusGraphicsProfile(rawValue: maximumBytes >> 20)?.budget == maximumBytes
            let gameAllocation = maximumBytes == VenusGraphicsProfile.game.budget && blob != 0
            let maximumSize = (gameAllocation ? 64 : (graphics ? 8 : 1)) * 1024 * 1024
            return try OwnedBlobBacking(borrowing: pointer, size: Int(size), counts: counts, maximumSize: maximumSize) { [self] in
                guard let native = self.native, g2_renderer_blob_unmap(native, resource) == 0,
                      g2_renderer_blob_destroy(native, resource) == 0 else { failures += 1; return false }
                resources.removeValue(forKey: resource); finishClose(context)
                return true
            }
        } catch {
            _ = g2_renderer_blob_unmap(native, resource); _ = g2_renderer_blob_destroy(native, resource)
            resources.removeValue(forKey: resource); throw error
        }
    }
    func attach(context: UInt32, resource: UInt32, attach: Bool) throws {
        guard contexts.contains(context), let native else { throw GPUCode.invalidContext }
        try require(g2_renderer_attach(native, context, resource, attach ? 1 : 0), "real context resource attachment")
    }
    func submit(context: UInt32, stream: Data, ring: UInt32) throws {
        guard contexts.contains(context), closing[context] == nil, let native else { throw GPUCode.invalidContext }
        let pinned = resources.filter { $0.value.context == context }
        var holds: [UInt32] = []
        if ring == 1 {
            for (id, record) in pinned {
                let result = g2_renderer_blob_pin(native, id, context, record.blob)
                if result != 0 {
                    for hold in holds { _ = g2_renderer_blob_unpin(native, hold) }
                    throw RendererNativeError(operation: "Guest GPU page hold", status: result)
                }
                holds.append(id)
            }
        }
        var stream = stream
        let result = stream.withUnsafeMutableBytes {
            g2_renderer_submit_ring(native, context, $0.baseAddress, $0.count, ring)
        }
        // A timed-out ring-1 fence leaves every native page pinned. Reset/stop
        // cannot release it via the normal backing destructor and claim success.
        guard result == 0 else { failures += 1; throw RendererNativeError(operation: "Guest SUBMIT_3D/fence", status: result) }
        for hold in holds { if g2_renderer_blob_unpin(native, hold) != 0 { failures += 1 } }
        submissions += 1; if ring == 1 { gpuCompletions += 1 }
    }
    func resourceIDs(context: UInt32) -> [UInt32] { resources.keys.filter { resources[$0]?.context == context }.sorted() }
    func beginGPU(context: UInt32, stream: Data) throws {
        guard asyncToken == 0, asyncPins.isEmpty, !stopping, contexts.contains(context), let native else { throw GPUCode.invalidContext }
        for id in resourceIDs(context: context) {
            guard let resource = resources[id] else { throw GPUCode.invalidResource }
            try require(g2_renderer_blob_pin(native, id, context, resource.blob), "async native pin")
            asyncPins.append(id)
        }
        asyncContext = context
        var stream = stream
        let status = stream.withUnsafeMutableBytes { g2_renderer_gpu_begin(native, context, $0.baseAddress, $0.count, &asyncToken) }
        // Even a failed begin may have submitted GPU work. Keep all pins/debt.
        try require(status, "async real ring-1 submission")
    }
    func pollGPU() -> Int32 {
        guard let native, asyncToken != 0 else { return EIO }
        let result = g2_renderer_gpu_poll(native, asyncContext, asyncToken)
        guard result == 0 else { return result }
        for id in asyncPins { if g2_renderer_blob_unpin(native, id) != 0 { failures += 1 } }
        asyncPins.removeAll(); asyncToken = 0
        submissions += 1; gpuCompletions += 1
        return 0
    }
    func releaseTestGate() -> Int32 {
        guard let native, asyncToken != 0 else { return EINVAL }
        return g2_native_signal_gate(native, asyncContext)
    }
    var nativeFenceStatus: Int32 {
        guard let native else { return ENOENT }
        return g2_renderer_gpu_status(native, asyncContext, asyncToken)
    }
    func resumeAfterReset() throws {
        guard closed, contexts.isEmpty, resources.isEmpty, asyncPins.isEmpty, asyncToken == 0 else { throw GPUCode.invalidContext }
        stopping = false
    }
    func retire(_ context: UInt32, completion: @escaping () -> Void = {}) {
        guard contexts.contains(context), closing[context] == nil else { return }
        closing[context] = completion; finishClose(context)
    }
    private func finishClose(_ context: UInt32) {
        guard let callback = closing[context], !resources.values.contains(where: { $0.context == context }), let native else { return }
        guard g2_renderer_context_destroy(native, context) == 0 else { failures += 1; return }
        contexts.remove(context); closing.removeValue(forKey: context); closeIfIdle(); callback()
    }
    func stop() {
        stopping = true
        for id in Array(contexts) { retire(id) }
        closeIfIdle()
    }
    private func closeIfIdle() {
        guard contexts.isEmpty, resources.isEmpty, let native else { return }
        let actual = g2_renderer_counts(native)
        guard actual.contexts == 0, actual.resources == 0, actual.maps == 0, actual.pins == 0 else { failures += 1; return }
        let result = g2_renderer_close(native)
        if result == 0 {
            self.native = nil; nativeCloses += 1
            onQuiescent?(["renderer_closed": true, "close_result": result,
                "contexts": actual.contexts, "resources": actual.resources, "maps": actual.maps, "pins": actual.pins,
                "native_opens": nativeOpens, "native_closes": nativeCloses,
                "monotonic_ns": DispatchTime.now().uptimeNanoseconds])
        } else { failures += 1 }
    }
    deinit { stop() }
}

// Only an explicit lab provider supplies this dispatcher. The normal ID16 core
// and production Host still have no renderer or Guest GPU advertisement.
final class VenusGuestBoundary {
    enum Lifecycle: String { case active, retiring, draining, debt, stopped }
    private(set) var lifecycle = Lifecycle.active
    let owner: VenusWireOwner
    let blobs: StandardBlobResources
    private let core: ID16Core
    private var contexts: [UInt32: OwnedBlobContext] = [:]
    private let maximumBytes: UInt64
    private(set) var generation: UInt64 = 0
    private var stopped = false
    private let asynchronousGPU: Bool
    private var resetting = false, terminalStop = false
    private var resetDeadline: UInt64 = 0
    private var flight: (uses: [GPUOperation], backings: [OwnedBlobBacking], reply: () -> Void)?
    var onFlightStarted: (() -> Void)?
    var onResetSettled: (() -> Void)?
    var onRetiredGPUReadback: (([OwnedBlobBacking]) -> Void)?
    var trace: (String, [String: Any]) -> Void = { _, _ in }
    var gpuPending: Bool { flight != nil }
    var acceptingWork: Bool { !stopped }
    init(addressSpace: BlobAddressSpace, maximumBytes: UInt64 = 1024 * 1024, asynchronousGPU: Bool = false) throws {
        self.maximumBytes = maximumBytes
        self.asynchronousGPU = asynchronousGPU
        owner = try VenusWireOwner(maximumBytes: maximumBytes)
        blobs = try StandardBlobResources(addressSpace: addressSpace, maximumBytes: maximumBytes)
        core = ID16Core(blobs: blobs)
    }
    func process(_ request: Data, queue: Int, capacity: Int,
                 readMemory: (UInt64, Int) throws -> Data, completion: @escaping (GPUCompletion?) -> Void) {
        guard !stopped else { completion(nil); return }
        let epoch = generation
        let reply: (GPUCode, Data) -> Void = { code, payload in
            guard epoch == self.generation, !self.stopped else { completion(nil); return }
            var response = StandardBlobResources.response(request, code: code, payload: payload, capacity: capacity).response
            if response.count >= 24, request.count >= 24 {
                response.replaceSubrange(4..<8, with: request[4..<8])
                response[20] = request[20]
            }
            completion(GPUCompletion(code: code, response: response,
                                     command: request.count >= 4 ? GPUWire.u32(request, 0) : 0,
                                     fenced: request.count >= 8 && GPUWire.u32(request, 4) & 1 != 0))
        }
        func respond(_ code: GPUCode, _ payload: Data = Data()) { reply(code, payload) }
        do {
            guard request.count >= 24, request.count <= GPUWire.maximumRequest, capacity >= 24 else { throw GPUCode.invalidParameter }
            let command = GPUWire.u32(request, 0), flags = GPUWire.u32(request, 4), context = GPUWire.u32(request, 16)
            let ring = flags & 2 != 0 ? UInt32(request[20]) : 0
            guard flags & ~UInt32(3) == 0, ring <= 1,
                  (flags & 2 == 0 ? request[20] == 0 : flags & 1 != 0), request[21..<24].allSatisfy({ $0 == 0 })
            else { throw GPUCode.invalidParameter }
            guard ring == 0 || command == 0x207 else { throw GPUCode.invalidParameter }
            guard queue == 0 || ![UInt32(0x108), 0x109, 0x200, 0x201, 0x202, 0x203, 0x207].contains(command)
            else { throw GPUCode.invalidParameter }
            switch command {
            case 0x108:
                guard context == 0, request.count == 32, capacity >= 40,
                      GPUWire.u32(request, 24) == 0, GPUWire.u32(request, 28) == 0 else { throw GPUCode.invalidParameter }
                var data = Data()
                for word: UInt32 in [owner.caps.id, owner.caps.version, owner.caps.size, 0] { GPUWire.append(word, to: &data) }
                respond(.capsetInfo, data)
            case 0x109:
                guard context == 0, request.count == 32, GPUWire.u32(request, 24) == 4,
                      GPUWire.u32(request, 28) == 0, capacity >= 24 + owner.capset.count else { throw GPUCode.invalidParameter }
                respond(.capset, owner.capset)
            case 0x200:
                guard request.count == 96, context != 0, contexts[context] == nil,
                      GPUWire.u32(request, 24) <= 64, GPUWire.u32(request, 28) == 4 else { throw GPUCode.invalidContext }
                try owner.create(context)
                let counts = BlobAllocationCounts(), owner = owner
                let bound = try OwnedBlobContext(maximumBytes: Int(maximumBytes), counts: counts, resolver: { blob, bytes, resource in
                    try owner.export(context: context, blob: blob, size: bytes, resource: resource, counts: counts)
                })
                try blobs.bind(context: bound, id: context); contexts[context] = bound
                respond(.ok)
            case 0x201:
                guard request.count == 24, contexts.removeValue(forKey: context) != nil else { throw GPUCode.invalidContext }
                try blobs.retireContext(id: context, preserveResources: true)
                // Retire Guest access now; keep the native allocator alive until
                // device-global GEM UNMAP/UNREF releases its final real backing.
                owner.retire(context)
                respond(.ok)
            case 0x202, 0x203:
                guard request.count == 32, GPUWire.u32(request, 28) == 0, contexts[context] != nil else { throw GPUCode.invalidContext }
                try owner.attach(context: context, resource: GPUWire.u32(request, 24), attach: command == 0x202)
                respond(.ok)
            case 0x207:
                guard contexts[context] != nil else { throw GPUCode.invalidContext }
                guard request.count >= 32 else { throw GPUCode.invalidParameter }
                let bytes = Int(GPUWire.u32(request, 24))
                // Mesa can request a fence on the current GPU timeline with no
                // new command stream. It still needs a real completion and pins.
                guard GPUWire.u32(request, 28) == 0, bytes <= 65536,
                      bytes == request.count - 32, bytes % 4 == 0,
                      bytes > 0 || (flags == 3 && ring == 1) else { throw GPUCode.invalidParameter }
                if asynchronousGPU && ring == 1 {
                    guard flight == nil else { throw GPUCode.outOfMemory }
                    var uses: [GPUOperation] = [], backings: [OwnedBlobBacking] = []
                    do {
                        for id in owner.resourceIDs(context: context) {
                            let use = try blobs.beginProviderUse(id: id); uses.append(use)
                            backings.append(try blobs.withProviderBacking(use) { $0 })
                        }
                    } catch {
                        for use in uses { _ = try? blobs.finishProviderUse(use, success: false) }
                        throw error
                    }
                    flight = (uses, backings, { reply(.ok, Data()) })
                    do { try owner.beginGPU(context: context, stream: Data(request.dropFirst(32))) }
                    catch {
                        generation += 1; stopped = true; lifecycle = .debt
                        trace("g2_venus_gpu_debt", ["phase": "begin", "pins": owner.counts.pins])
                        completion(nil); return
                    }
                    trace("g2_venus_gpu_pending", ["generation": generation, "token": owner.asyncToken,
                        "pins": owner.counts.pins, "maps": owner.counts.maps])
                    onFlightStarted?()
                    pollFlight()
                } else {
                    try owner.submit(context: context, stream: Data(request.dropFirst(32)), ring: ring)
                    respond(.ok)
                }
            default:
                var normalized = request
                normalized.replaceSubrange(4..<8, with: withUnsafeBytes(of: (flags & 1).littleEndian) { Data($0) })
                normalized[20] = 0
                core.process(normalized, queue: queue, outputCapacity: capacity, readMemory: readMemory) { result in
                    guard epoch == self.generation, !self.stopped, let result else { completion(nil); return }
                    var data = result.response
                    if data.count >= 24 { data.replaceSubrange(4..<8, with: request[4..<8]); data[20] = request[20] }
                    completion(GPUCompletion(code: result.code, response: data, command: result.command, fenced: result.fenced))
                }
            }
        } catch let code as GPUCode { respond(code) }
        catch { respond(.unspecified) }
    }
    private func pollFlight() {
        guard let pending = flight else { return }
        let status = owner.pollGPU()
        guard status == 0 else {
            if status == EAGAIN {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.001) { self.pollFlight() }
            } else {
                stopped = true; lifecycle = .debt
                trace("g2_venus_gpu_debt", ["status": status, "pins": owner.counts.pins])
            }
            return
        }
        if resetting { onRetiredGPUReadback?(pending.backings) }
        for use in pending.uses { _ = try? blobs.finishProviderUse(use, success: true) }
        flight = nil
        if resetting { lifecycle = .draining }
        trace("g2_venus_gpu_settled", ["generation": generation, "pins": owner.counts.pins])
        pending.reply()
        if resetting { checkResetSettlement() }
    }
    private func checkResetSettlement() {
        guard resetting, flight == nil else { return }
        guard blobs.resourceCount == 0, blobs.pendingCount == 0, owner.closed else {
            if DispatchTime.now().uptimeNanoseconds >= resetDeadline {
                lifecycle = .debt; trace("g2_venus_reset_debt", ["resources": blobs.resourceCount, "pending": blobs.pendingCount]); return
            }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.005) { self.checkResetSettlement() }; return
        }
        do { try owner.resumeAfterReset() }
        catch { trace("g2_venus_reset_debt", [:]); return }
        resetting = false
        if !terminalStop { stopped = false }
        lifecycle = terminalStop ? .stopped : .active
        trace("g2_venus_reset_settled", ["generation": generation, "resources": blobs.resourceCount,
            "maps": owner.counts.maps, "pins": owner.counts.pins])
        onResetSettled?()
    }
    func reset() {
        guard !resetting, !terminalStop else { return }
        generation += 1; stopped = true; resetting = asynchronousGPU
        lifecycle = flight == nil ? .draining : .retiring
        resetDeadline = DispatchTime.now().uptimeNanoseconds + 3_000_000_000
        contexts.removeAll(); core.reset(); owner.stop()
        if resetting { checkResetSettlement() }
    }
    func waitForGPUAfterStop(_ done: @escaping () -> Void) {
        terminalStop = true; stopped = true
        lifecycle = flight == nil ? .draining : .retiring
        if flight == nil { done() }
        else { DispatchQueue.main.asyncAfter(deadline: .now() + 0.005) { self.waitForGPUAfterStop(done) } }
    }
    func confirmStopped() { generation += 1; stopped = true; lifecycle = .stopped; contexts.removeAll(); core.confirmStopped(); owner.stop() }
}
