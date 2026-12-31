import Foundation
import Darwin
#if CW_GAME_SESSION
import QuartzCore
#endif

struct RendererNativeError: Error { let operation: String; let status: Int32 }

enum VenusGraphicsProfile {
    // The smaller, incompatible scene profile is rejected by the provider.
    case peScene, game

    var budget: UInt64 { (self == .game ? UInt64(CW_VENUS_GAME_MIB) : 32) << 20 }
    var aperture: UInt64 { self == .game ? UInt64(CW_VENUS_APERTURE_MIB) << 20 : budget }
}

enum VenusConfiguration {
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

// Same host clock as the image receiver. Keep two spans, not a per-packet log.
// A submit includes the synchronous fences; a gap only means no submit here.
struct SubmitSpans {
    private var first: (UInt64, UInt64) = (0, 0), second: (UInt64, UInt64) = (0, 0)

    mutating func note(from: UInt64, to: UInt64) {
        guard from != 0, to > from, to - from > second.1 else { return }
        second = (from, to - from)
        if second.1 > first.1 { swap(&first, &second) }
    }

    var pairsNS: [UInt64] { [first.0, first.1, second.0, second.1] }
}

// Actual native renderer owner for the standard Guest control queue. It never
// creates a Vk allocation for an arbitrary nonzero blob ID.
final class VenusWireOwner {
    private var native: OpaquePointer?
    let caps: G2RendererCaps
    let capset: Data
    private var contexts: Set<UInt32> = []
    private var closing: [UInt32: () -> Void] = [:]
    private var ringIndex = VenusRingIndex()
    private var resources: VenusRingIndex.Table = [:] {
        didSet { ringIndex = VenusRingIndex() }
    }
    private var stopping = false
    private let maximumBytes: UInt64
    var onQuiescent: (([String: Any]) -> Void)?
    private(set) var nativeOpens = 1, nativeCloses = 0
    private(set) var failures = 0
    private(set) var submissions = 0, gpuCompletions = 0
    private(set) var peakBytes: UInt64 = 0
    private(set) var peakResources: UInt32 = 0
    private(set) var refusedSlots: UInt64 = 0, refusedBytes: UInt64 = 0, refusedSize: UInt64 = 0
    private(set) var wakeChecks: UInt64 = 0, wakeTimeouts: UInt64 = 0, sleepRetries: UInt64 = 0
    private(set) var syncHolds: UInt64 = 0
    private(set) var nativeSpans = SubmitSpans(), betweenSpans = SubmitSpans()
    private var lastSubmitEnd: UInt64 = 0
    private var asyncPins: [UInt32] = []
    private(set) var asyncToken: UInt64 = 0
    var asyncContext: UInt32 = 0
    var counts: G2RendererCounts { native.map(g2_renderer_counts) ?? G2RendererCounts() }
    var poisoned: Bool { native.map { g2_renderer_poisoned($0) != 0 } ?? false }
    var closed: Bool { native == nil }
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
#if CW_GAME_SLOT
        let gameSlot = blob == 0 && size == UInt64(OwnedBlobBacking.gameSlotBytes)
        if gameSlot {
            // A native renderer can be reopened after retirement. That is not a new boot.
            guard maximumBytes == VenusGraphicsProfile.game.budget, nativeOpens == 1, nativeCloses == 0,
                  !stopping, closing.isEmpty, contexts.count == 1, resources.isEmpty, peakBytes == 0,
                  failures == 0, submissions == 0, asyncToken == 0, asyncPins.isEmpty
            else { throw GPUCode.invalidResource }
        }
#endif
        let created = g2_renderer_blob_create(native, context, resource, blob, size, 1)
        if created == ENOSPC { throw GPUCode.outOfMemory }
        try require(created, "stream-backed CREATE_BLOB")
        let usage = g2_renderer_counts(native)
        peakResources = max(peakResources, usage.resources)
        peakBytes = max(peakBytes, usage.bytes)
        var pointer: UnsafeMutableRawPointer?, bytes: UInt64 = 0, cache: UInt32 = 0
        var hold = CWGPUHold()
        let result = g2_renderer_blob_map(native, resource, &pointer, &bytes, &cache, &hold)
        guard result == 0, let pointer, bytes == size, cache == 1 else {
            if result == 0 { _ = g2_renderer_blob_unmap(native, resource) }
            if g2_renderer_blob_destroy(native, resource) != 0 { failures += 1 }
            throw RendererNativeError(operation: "real Guest blob backing", status: result == 0 ? EIO : result)
        }
        resources[resource] = hold
        do {
            let graphics = maximumBytes == VenusGraphicsProfile.game.budget || maximumBytes == VenusGraphicsProfile.peScene.budget
            let gameAllocation = maximumBytes == VenusGraphicsProfile.game.budget && blob != 0
            let limit = (gameAllocation ? Int(CW_VENUS_DEVICE_MIB) : (graphics ? 8 : 1)) << 20
#if CW_GAME_SLOT
            let maximumSize = gameSlot ? OwnedBlobBacking.gameSlotBytes : limit
#else
            let maximumSize = limit
#endif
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
#if CW_GAME_SLOT
    fileprivate func exportGameSlot(context: UInt32, blobs: StandardBlobResources) throws -> (resource: UInt32, file: FileHandle) {
        guard maximumBytes == VenusGraphicsProfile.game.budget, let native, !stopping,
              nativeOpens == 1, nativeCloses == 0, failures == 0, submissions == 0,
              asyncToken == 0, asyncPins.isEmpty, closing.isEmpty,
              contexts.count == 1, contexts.contains(context),
              resources.count == 1, let (id, entry) = resources.first,
              entry.context == context, entry.blob == 0, blobs.owns(id),
              peakBytes == UInt64(OwnedBlobBacking.gameSlotBytes)
        else { throw GPUCode.invalidResource }
        // Only a live, settled DRM mapping can be borrowed. A failed UNMAP can
        // leave a quarantined VZ alias, so checking just the alias count is unsafe.
        let use = try blobs.beginProviderUse(id: id)
        let file: FileHandle
        do {
            file = try blobs.withProviderBacking(use) { backing in
                guard backing.size == OwnedBlobBacking.gameSlotBytes else { throw GPUCode.invalidResource }
                var type: UInt32 = 0, fd: Int32 = -1
                try require(g2_renderer_blob_export_fd(native, id, &type, &fd), "game slot export")
                guard fd >= 0 else { throw GPUCode.invalidResource }
                let copy = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
                guard type == 3 else { try? copy.close(); throw GPUCode.invalidResource }
                return copy
            }
        } catch {
            _ = try blobs.finishProviderUse(use, success: false)
            throw error
        }
        let settled = try blobs.finishProviderUse(use, success: true)
        guard settled.replySuccess, !settled.cancelled, !settled.needsCleanup else {
            try? file.close(); throw GPUCode.invalidResource
        }
        return (id, file)
    }
#endif
    func attach(context: UInt32, resource: UInt32, attach: Bool) throws {
        guard contexts.contains(context), let native else { throw GPUCode.invalidContext }
        try require(g2_renderer_attach(native, context, resource, attach ? 1 : 0), "real context resource attachment")
    }
    func submit(context: UInt32, stream: UnsafeMutableRawBufferPointer, ring: UInt32) throws {
        guard contexts.contains(context), closing[context] == nil, let native else { throw GPUCode.invalidContext }
#if CW_GAME_SESSION
        let startNS = UInt64(CACurrentMediaTime() * 1e9)
        betweenSpans.note(from: lastSubmitEnd, to: startNS)
        defer {
            lastSubmitEnd = UInt64(CACurrentMediaTime() * 1e9)
            nativeSpans.note(from: startNS, to: lastSubmitEnd)
        }
#endif
        let result: Int32
        if ring == 1 {
            var acquired: Int32 = 0
            result = ringIndex.pins(resources, context: context).withUnsafeBufferPointer { holds in
                g2_renderer_submit_pinned(native, context, stream.baseAddress, stream.count,
                                          holds.baseAddress, holds.count, &acquired)
            }
            guard acquired != 0 else {
                throw RendererNativeError(operation: "Guest GPU page hold", status: result)
            }
        } else {
            result = g2_renderer_submit_ring(native, context, stream.baseAddress, stream.count, ring)
        }
        guard result == 0 else { failures += 1; throw RendererNativeError(operation: "Guest SUBMIT_3D/fence", status: result) }
        submissions += 1; if ring == 1 { gpuCompletions += 1 }
    }
    func resourceIDs(context: UInt32) -> [UInt32] { ringIndex.resourceIDs(resources, context: context) }
    func beginGPU(context: UInt32, stream: UnsafeMutableRawBufferPointer) throws {
        guard asyncToken == 0, asyncPins.isEmpty, !stopping, contexts.contains(context), let native else { throw GPUCode.invalidContext }
        for id in resourceIDs(context: context) {
            guard let resource = resources[id] else { throw GPUCode.invalidResource }
            try require(g2_renderer_blob_pin(native, id, context, resource.blob), "async native pin")
            asyncPins.append(id)
        }
        asyncContext = context
        let status = g2_renderer_gpu_begin(native, context, stream.baseAddress, stream.count, &asyncToken)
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
            lastSubmitEnd = 0
            syncHolds += actual.sync_holds
            wakeChecks += actual.wake_checks
            wakeTimeouts += actual.wake_timeouts
            sleepRetries += actual.sleep_retries
            refusedSlots += actual.refused_slots
            refusedBytes += actual.refused_bytes
            refusedSize += actual.refused_size
            self.native = nil; nativeCloses += 1
            onQuiescent?(["renderer_closed": true, "close_result": result,
                "contexts": actual.contexts, "resources": actual.resources, "maps": actual.maps, "pins": actual.pins,
                "native_opens": nativeOpens, "native_closes": nativeCloses,
                "monotonic_ns": DispatchTime.now().uptimeNanoseconds])
        } else { failures += 1 }
    }
    deinit { stop() }
}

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
    private var reportedSubmitFailure = false
    var onSubmissionLost: (() -> Void)?
    private var resetting = false, terminalStop = false
    private var resetDeadline: UInt64 = 0
    private var flight: (uses: [GPUOperation], backings: [OwnedBlobBacking], reply: () -> Void)?
    var onFlightStarted: (() -> Void)?
    var onResetSettled: (() -> Void)?
    var onRetiredGPUReadback: (([OwnedBlobBacking]) -> Void)?
    var trace: (String, [String: Any]) -> Void = { _, _ in }
    var gpuPending: Bool { flight != nil }
    var acceptingWork: Bool { !stopped }
#if CW_GAME_SLOT
    func exportGameSlot() throws -> (resource: UInt32, file: FileHandle) {
        guard lifecycle == .active, !stopped, !resetting, !terminalStop, !gpuPending,
              generation == 0, blobs.generation == 0, !blobs.stopped,
              contexts.count == 1, let (context, bound) = contexts.first, bound.live,
              blobs.pendingCount == 0, blobs.resourceCount == 1,
              blobs.allocatedBytes == UInt64(OwnedBlobBacking.gameSlotBytes),
              core.allocatedBytes == blobs.allocatedBytes
        else { throw GPUCode.invalidResource }
        return try owner.exportGameSlot(context: context, blobs: blobs)
    }
#endif
    init(addressSpace: BlobAddressSpace, maximumBytes: UInt64 = 1024 * 1024, asynchronousGPU: Bool = false) throws {
        self.maximumBytes = maximumBytes
        self.asynchronousGPU = asynchronousGPU
        owner = try VenusWireOwner(maximumBytes: maximumBytes)
        blobs = try StandardBlobResources(addressSpace: addressSpace, maximumBytes: maximumBytes, maximumResources: hostBlobSlots(game: maximumBytes == VenusGraphicsProfile.game.budget))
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
            case 0x207: throw GPUCode.invalidParameter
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

func hostBlobSlots(game: Bool) -> Int { game ? Int(CW_VENUS_GAME_RESOURCES) : 16 }

// Per-owner value snapshot, invalidated by every write to resources. An
// insertion in another context can also change Dictionary traversal order.
private struct VenusRingIndex {
    typealias Pin = CWGPUHold
    typealias Table = [UInt32: Pin]
    private var grouped: [UInt32: [Pin]]?
    private var ascending: [UInt32: [UInt32]] = [:]

    mutating func pins(_ resources: Table, context: UInt32) -> [Pin] {
        if grouped == nil {
            var rows: [UInt32: [Pin]] = [:]
            for record in resources.values {
                rows[record.context, default: []].append(record)
            }
            grouped = rows
        }
        return grouped?[context] ?? []
    }

    // The provider and native async pin passes both require sorted IDs.
    // Do not retain empty contexts, provider uses, mappings or native pins.
    mutating func resourceIDs(_ resources: Table, context: UInt32) -> [UInt32] {
        if let ids = ascending[context] { return ids }
        var ids = pins(resources, context: context).map { $0.id }
        if !ids.isEmpty {
            ids.sort()
            ascending[context] = ids
        }
        return ids
    }
}

// The packet lives in a private host arena. Only the synchronous command
// decoder borrows its bytes. Flight ownership is by token and resource use.
extension VenusGuestBoundary {
    func submitPacket(_ packet: CWGPUPacket, bytes: UnsafeMutableRawPointer,
                      completion: @escaping (GPUCode?) -> Void) {
        guard !stopped else { completion(nil); return }
        let context = packet.context, ring = packet.ring, epoch = generation
        func reply(_ code: GPUCode) {
            guard epoch == self.generation, !self.stopped else { completion(nil); return }
            completion(code)
        }
        guard packet.kind >= 2 else { reply(.invalidParameter); return }
        guard contexts[context] != nil else { reply(.invalidContext); return }
        guard packet.kind == 3 else { reply(.invalidParameter); return }
        let stream = UnsafeMutableRawBufferPointer(start: bytes + 32, count: Int(packet.size))
        do {
            if asynchronousGPU && ring == 1 {
                guard flight == nil else { throw GPUCode.outOfMemory }
                var uses: [GPUOperation] = [], backings: [OwnedBlobBacking] = []
                do {
                    for id in owner.resourceIDs(context: context) {
                        let use = try blobs.beginProviderUse(id: id)
                        uses.append(use)
                        backings.append(try blobs.withProviderBacking(use) { $0 })
                    }
                } catch {
                    for use in uses { _ = try? blobs.finishProviderUse(use, success: false) }
                    throw error
                }
                flight = (uses, backings, { reply(.ok) })
                do { try owner.beginGPU(context: context, stream: stream) }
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
                try owner.submit(context: context, stream: stream, ring: ring)
                reply(.ok)
            }
        } catch let code as GPUCode { reply(code) }
        catch let error as RendererNativeError {
            // A poisoned context can reject many packets after one failed fence.
            // Keep the first cause, not the subsequent EIOs or any guest bytes.
            if !reportedSubmitFailure && owner.poisoned {
                reportedSubmitFailure = true
                trace("g2_venus_submit_failure", [
                    "status": error.status, "context": context, "ring": ring,
                    "phase": error.operation, "pins": owner.counts.pins,
                    "submissions": owner.submissions, "cw_submit_spans_ns": owner.nativeSpans.pairsNS,
                ])
                // Leave the VZ queue callback before initiating shutdown.
                if let close = onSubmissionLost { DispatchQueue.main.async(execute: close) }
            }
            reply(.unspecified)
        } catch { reply(.unspecified) }
    }
}

// FVPROV1 29897 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiNTBlYTI3MjZlZTUwNDYyZGJiNDI1OWQ3NTkyMjU1ODNkZWFhZDIwM2E3YjdkMjcyMzFjNzNlNTczMDA3NWY0YiIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2UvbmF0aXZlL2dyYXBoaWNzL3ZlbnVzL1N1Ym1pdC5zd2lmdCJ9LCJzaWduYXR1cmVzIjpbeyJrZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwicHVibGljX2tleV9oZXgiOiJhZGIzZTE3Y2QxMmY5NTZkMDA3MGUxNjYzZjUzMTUzN2ZjZWRmNzMwOGQwMTY1OGZlYTQ1NmZlZWE4ZjdmYmM1Iiwic2lnbmF0dXJlX2hleCI6IjViN2RkZjVkOWUxNjk3Mzg5ZTJhMTgxYzM3NDUwYjgyYTcyMzUxMzkyZDIzOWYyNTQyMjc2MDk3NTZiODlkY2Y4OTI2YzQ4NTBkNGIzZWFjMDJiN2VjZjQwMzhmNzE4MGViNjYwZDA3NmQ0YzM4NjQ3OTliODU0N2M0ZDIxYTAzIn1dfV0= FVPROV1-END
