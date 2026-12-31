import Foundation

enum BlobTestFault: Error { case failed(String) }

final class DirectedBlobAddressSpace: BlobAddressSpace {
    final class Call {
        let map: Bool, offset: UInt64, size: UInt64
        weak var backing: OwnedBlobBacking?
        let completion: (Bool) -> Void
        init(map: Bool, offset: UInt64, size: UInt64, backing: OwnedBlobBacking?, completion: @escaping (Bool) -> Void) {
            self.map = map; self.offset = offset; self.size = size; self.backing = backing; self.completion = completion
        }
    }
    let granule: UInt64 = 16384, aperture: UInt64 = 65536
    var cached = true
    var calls: [Call] = []
    func map(_ backing: OwnedBlobBacking, offset: UInt64, completion: @escaping (Bool) -> Void) {
        calls.append(Call(map: true, offset: offset, size: UInt64(backing.size), backing: backing, completion: completion))
    }
    func unmap(offset: UInt64, bytes: UInt64, completion: @escaping (Bool) -> Void) {
        calls.append(Call(map: false, offset: offset, size: bytes, backing: nil, completion: completion))
    }
    func take() throws -> Call {
        guard !calls.isEmpty else { throw BlobTestFault.failed("missing directed callback") }
        return calls.removeFirst()
    }
}

@main struct BlobBoundaryTests {
    static var checks = 0, nativeAllocations = 0
    static func check(_ value: @autoclosure () throws -> Bool, _ label: String) throws {
        guard try value() else { throw BlobTestFault.failed(label) }; checks += 1
    }
    static func rejects(_ body: () throws -> Void) -> Bool { do { try body(); return false } catch { return true } }
    static func header(_ command: UInt32, context: UInt32 = 0, flags: UInt32 = 0, fence: UInt64 = 0) -> Data {
        var data = GPUWire.header(command, flags: flags, fence: fence)
        data.replaceSubrange(16..<20, with: withUnsafeBytes(of: context.littleEndian) { Data($0) })
        return data
    }
    static func create(_ id: UInt32, context: UInt32 = 7, blob: UInt64 = 1, size: UInt64 = 16384,
                       memory: UInt32 = 2, flags: UInt32 = 1, entries: UInt32 = 0) -> Data {
        var data = header(0x10c, context: context)
        for word in [id, memory, flags, entries] { GPUWire.append(word, to: &data) }
        GPUWire.append(blob, to: &data); GPUWire.append(size, to: &data); return data
    }
    static func resource(_ command: UInt32, _ id: UInt32, offset: UInt64 = 0, flags: UInt32 = 0, fence: UInt64 = 0) -> Data {
        var data = header(command, flags: flags, fence: fence)
        GPUWire.append(id, to: &data); GPUWire.append(UInt32(0), to: &data)
        if command == 0x208 { GPUWire.append(offset, to: &data) }; return data
    }
    static func twoD(_ id: UInt32) -> Data {
        var data = header(0x101)
        for word: UInt32 in [id, 1, 2, 2] { GPUWire.append(word, to: &data) }; return data
    }
    static func sync(_ core: ID16Core, _ data: Data, queue: Int = 0, capacity: Int = 128) throws -> GPUCompletion {
        var results: [GPUCompletion?] = []
        core.process(data, queue: queue, outputCapacity: capacity, readMemory: { _, _ in throw BlobTestFault.failed("unexpected GPA read") }) { results.append($0) }
        guard results.count == 1, let result = results[0] else { throw BlobTestFault.failed("expected synchronous noncancelled reply") }
        return result
    }
    static func setup() throws -> (DirectedBlobAddressSpace, StandardBlobResources, ID16Core, OwnedBlobContext, BlobAllocationCounts) {
        let mapper = DirectedBlobAddressSpace(), counts = BlobAllocationCounts()
        let blobs = try StandardBlobResources(addressSpace: mapper)
        let context = try OwnedBlobContext(counts: counts)
        try context.publish(blobID: 1, size: 16384); nativeAllocations += 1
        try context.withBytes(blobID: 1) { bytes in for index in bytes.indices { bytes[index] = UInt8(truncatingIfNeeded: index * 17 + 3) } }
        try blobs.bind(context: context, id: 7)
        return (mapper, blobs, ID16Core(blobs: blobs), context, counts)
    }
    static func clean(_ core: ID16Core, _ counts: BlobAllocationCounts) throws {
        core.confirmStopped()
        try check(core.allocatedBytes == 0 && core.pendingCount == 0, "logical resource cleanup")
        let snapshot = counts.snapshot
        try check(snapshot["live"] == 0 && snapshot["bytes"] == 0 && snapshot["munmap_failures"] == 0
                  && snapshot["created"] == snapshot["released"], "exact actual mmap/munmap cleanup")
    }
    static func ordinary() throws {
        let (mapper, blobs, core, context, counts) = try setup()
        try check(try sync(core, create(11)).code == .ok, "provider export bound by standard CREATE_BLOB")
        try check(rejects { try context.withBytes(blobID: 1) { _ in } }, "provider cannot access claimed storage without a resource lease")
        var results: [GPUCompletion?] = []
        core.process(resource(0x208, 11, flags: 1, fence: 0x123456789abcdef0), queue: 0, outputCapacity: 32,
                     readMemory: { _, _ in Data() }) { results.append($0) }
        try check(results.isEmpty && core.pendingCount == 1, "no early map ACK/fence")
        let map = try mapper.take()
        try check(map.map && map.offset == 0 && map.size == 16384 && map.backing != nil, "exact owned allocation passed to mapper")
        if let bytes = map.backing?.bytes {
            for index in bytes.indices { try check(bytes[index] == UInt8(truncatingIfNeeded: index * 17 + 3), "actual provider bytes") }
        } else { throw BlobTestFault.failed("lost provider backing") }
        map.completion(true)
        guard let reply = results.first ?? nil else { throw BlobTestFault.failed("missing map response") }
        try check(reply.code == .mapInfo && reply.response.count == 32 && GPUWire.u32(reply.response, 0) == 0x1106
                  && GPUWire.u32(reply.response, 4) == 1 && GPUWire.u64(reply.response, 8) == 0x123456789abcdef0
                  && GPUWire.u32(reply.response, 24) == 1 && GPUWire.u32(reply.response, 28) == 0, "standard cached MAP_INFO and completion fence")
        map.completion(false)
        try check(results.count == 1 && core.pendingCount == 0, "duplicate map callback ignored")
        let use = try blobs.beginProviderUse(id: 11)
        try blobs.withProviderBytes(use) { bytes in bytes[0] ^= 0xff }
        try check(map.backing?.bytes[0] == (UInt8(3) ^ 0xff), "provider use operates on the exact mapped native allocation")
        try check(try sync(core, resource(0x209, 11)).code == .invalidParameter && mapper.calls.isEmpty, "provider-use pin prevents unmap")
        _ = try blobs.finishProviderUse(use, success: true)
        try check(rejects { try blobs.withProviderBytes(use) { _ in } }, "settled ticket cannot authorize provider access")
        try check(rejects { _ = try blobs.finishProviderUse(use, success: true) }, "duplicate provider-use completion rejected")
        results.removeAll()
        core.process(resource(0x209, 11, flags: 1, fence: 123), queue: 0, outputCapacity: 24,
                     readMemory: { _, _ in Data() }) { results.append($0) }
        try check(results.isEmpty, "no early unmap ACK")
        let unmap = try mapper.take(); unmap.completion(false)
        try check(results.count == 1 && results[0]?.code == .unspecified && counts.snapshot["live"] == 1, "failed unmap pins actual backing")
        try check(try sync(core, resource(0x102, 11)).code == .ok, "unref retires quarantine")
        let cleanup = try mapper.take(); cleanup.completion(true); cleanup.completion(false)
        try check(core.allocatedBytes == 0 && counts.snapshot["live"] == 1, "provider namespace still owns export after resource release")
        try check(try sync(core, create(11)).code == .ok, "successful cleanup returns provider lease and resource ID")
        try check(try sync(core, resource(0x102, 11)).code == .ok, "unmapped resource releases synchronously")
        try clean(core, counts)
    }
    static func rejectionAndNamespace() throws {
        let (mapper, blobs, core, _, counts) = try setup()
        for request in [create(0), create(1, context: 0), create(1, context: 8), create(1, blob: 99),
                        create(1, size: 4096), create(1, size: UInt64.max), create(1, memory: 1), create(1, memory: 3),
                        create(1, flags: 0), create(1, flags: 2), create(1, flags: 4), create(1, flags: 8), create(1, entries: 1),
                        Data(create(1).dropLast()), create(1) + Data([0])] {
            try check(try sync(core, request).code != .ok && core.allocatedBytes == 0 && mapper.calls.isEmpty, "unsupported/malformed CREATE has no side effects")
        }
        var badHeader = create(1); badHeader[4] = 2
        try check(try sync(core, badHeader).code == .invalidParameter, "ring timeline flag unsupported")
        badHeader = create(1); badHeader[20] = 1
        try check(try sync(core, badHeader).code == .invalidParameter, "header padding/ring index unsupported")
        let short = try sync(core, create(1), capacity: 0)
        try check(short.response.isEmpty && core.allocatedBytes == 0, "short writable chain does not leak a queue element or mutate resource state")
        try check(try sync(core, create(1), queue: 1).code != .ok, "cursor queue cannot create blob")
        try check(try sync(core, twoD(11)).code == .ok, "existing 2D resource path")
        try check(try sync(core, create(11)).code == .invalidResource, "blob cannot steal 2D ID")
        try check(try sync(core, resource(0x102, 11)).code == .ok, "2D unref preserved")
        try check(try sync(core, create(11)).code == .ok, "blob can reuse released 2D ID")
        try check(try sync(core, twoD(11)).code == .invalidResource, "2D cannot steal blob ID")
        try check(try sync(core, create(12)).code == .invalidResource, "same provider allocation cannot alias a second resource")
        for request in [resource(0x208, 11, offset: 4096), resource(0x208, 11, offset: UInt64.max), resource(0x209, 11), resource(0x208, 99)] {
            try check(try sync(core, request).code != .ok && mapper.calls.isEmpty, "map alignment/state/ID validation before callbacks")
        }
        try check(try sync(core, resource(0x208, 11), capacity: 24).code == .invalidParameter && mapper.calls.isEmpty, "MAP_INFO response space checked before map")
        for command: UInt32 in [0x200, 0x201, 0x202, 0x203, 0x204, 0x207, 0x108, 0x109, 0x10d] {
            try check(try sync(core, header(command, context: 7) + Data(count: 72)).code != .ok, "no fabricated rendering context/capset/stream success")
        }
        try check(blobs.resourceCount == 1, "rejections preserve live resource")
        let defaultCore = ID16Core()
        try check(try sync(defaultCore, create(1)).code == .invalidContext, "unconfigured production default still rejects host blob")
        try check(BlobContract.advertisedGPUFeatures == 0, "no capability advertisement")
        try clean(core, counts); try clean(defaultCore, BlobAllocationCounts())
        let uncached = DirectedBlobAddressSpace(); uncached.cached = false
        try check(rejects { _ = try StandardBlobResources(addressSpace: uncached) }, "uncached/WC not silently accepted")
    }
    static func cancellation(stop: Bool, success: Bool) throws {
        let (mapper, blobs, core, _, counts) = try setup()
        _ = try sync(core, create(1))
        var replies: [GPUCompletion?] = []
        core.process(resource(0x208, 1, flags: 1, fence: 50), queue: 0, outputCapacity: 32,
                     readMemory: { _, _ in Data() }) { replies.append($0) }
        let oldMap = try mapper.take()
        if stop { core.confirmStopped() } else { core.reset() }
        try check(oldMap.backing != nil && counts.snapshot["live"] == 1 && core.pendingCount == 1, "cancelled generation retains pending allocation")
        oldMap.completion(success)
        try check(replies.count == 1 && replies[0] == nil, "old map cannot ACK a new queue generation")
        oldMap.completion(!success)
        try check(replies.count == 1, "cancelled duplicate callback cannot ACK twice")
        if !stop && success {
            let cleanup = try mapper.take(); cleanup.completion(false)
            try check(oldMap.backing != nil && core.allocatedBytes == 16384, "reset failed cleanup quarantine retains page")
            blobs.retryCleanup(); try mapper.take().completion(true)
        }
        try check(oldMap.backing == nil && core.allocatedBytes == 0, "callback and successful cleanup release native allocation")
        try clean(core, counts)
    }
    static func reuseAndProviderPin() throws {
        let (mapper, blobs, core, _, counts) = try setup()
        _ = try sync(core, create(1))
        var old: [GPUCompletion?] = []
        core.process(resource(0x208, 1), queue: 0, outputCapacity: 32, readMemory: { _, _ in Data() }) { old.append($0) }
        let oldMap = try mapper.take()
        try blobs.retireContext(id: 7)
        let next = try OwnedBlobContext(counts: counts)
        try next.publish(blobID: 1, size: 16384); nativeAllocations += 1
        try blobs.bind(context: next, id: 7)
        _ = try sync(core, create(1))
        oldMap.completion(true)
        try check(old.count == 1 && old[0]?.code == .invalidResource, "same-queue retired resource cannot report map success")
        let oldCleanup = try mapper.take(); oldCleanup.completion(false)
        try check(try sync(core, resource(0x208, 1)).code == .invalidParameter, "quarantine reserves old aperture during ID reuse")
        var current: [GPUCompletion?] = []
        core.process(resource(0x208, 1, offset: 16384), queue: 0, outputCapacity: 32,
                     readMemory: { _, _ in Data() }) { current.append($0) }
        let newMap = try mapper.take(); newMap.completion(true)
        try check(oldMap.backing?.pointer != newMap.backing?.pointer, "reused context/blob/resource IDs never alias a still-pinned allocation")
        let oldRetry = try mapper.take()
        let use = try blobs.beginProviderUse(id: 1)
        oldMap.completion(true); oldCleanup.completion(true)
        oldRetry.completion(true)
        try check(core.pendingCount == 1 && current.count == 1 && current[0]?.code == .mapInfo, "old duplicates leave replacement provider ticket pending")
        core.confirmStopped()
        try check(core.pendingCount == 1 && newMap.backing != nil, "confirmed stop cannot free provider-owned page")
        let settled = try blobs.finishProviderUse(use, success: true)
        try check(settled.cancelled && !settled.replySuccess && newMap.backing == nil, "old provider use settles without success authority")
        try clean(core, counts)
    }
    static func quotasAndReorderedCallbacks() throws {
        let counts = BlobAllocationCounts(), mapper = DirectedBlobAddressSpace()
        let context = try OwnedBlobContext(counts: counts)
        for id in 1...5 { try context.publish(blobID: UInt64(id), size: 16384); nativeAllocations += 1 }
        let blobs = try StandardBlobResources(addressSpace: mapper, maximumBytes: 16384, maximumResources: 1)
        try blobs.bind(context: context, id: 7)
        let core = ID16Core(blobs: blobs)
        _ = try sync(core, create(1))
        try check(try sync(core, create(2, blob: 2)).code == .outOfMemory, "resource quota refuses second provider lease")
        _ = try sync(core, resource(0x102, 1))
        try check(try sync(core, create(2, blob: 2)).code == .ok, "quota rejection rolls back export claim")
        try clean(core, counts)

        let manyCounts = BlobAllocationCounts(), manyContext = try OwnedBlobContext(counts: manyCounts)
        for id in 1...5 { try manyContext.publish(blobID: UInt64(id), size: 16384); nativeAllocations += 1 }
        let manyMapper = DirectedBlobAddressSpace(), manyBlobs = try StandardBlobResources(addressSpace: manyMapper)
        try manyBlobs.bind(context: manyContext, id: 7)
        let many = ID16Core(blobs: manyBlobs)
        for id: UInt32 in 1...5 { _ = try sync(many, create(id, blob: UInt64(id))) }
        var replies: [GPUCompletion?] = []
        for id: UInt32 in 1...4 {
            many.process(resource(0x208, id, offset: UInt64(id - 1) * 16384), queue: 0, outputCapacity: 32,
                         readMemory: { _, _ in Data() }) { replies.append($0) }
        }
        try check(many.pendingCount == 4 && manyMapper.calls.count == 4 && replies.isEmpty, "four bounded pending map reservations")
        try check(try sync(many, resource(0x208, 5)).code == .invalidParameter && manyMapper.calls.count == 4, "pending quota has no fifth backend call")
        many.reset()
        try check(manyCounts.snapshot["live"] == 4, "reset frees only idle native resource, not four pending mappings")
        manyMapper.calls.reverse()
        while !manyMapper.calls.isEmpty {
            let call = try manyMapper.take()
            call.completion(!call.map || call.offset % 32768 == 0)
        }
        try check(replies.count == 4 && replies.allSatisfy { $0 == nil }, "reordered mixed outcomes cancel every old-generation ACK")
        try clean(many, manyCounts)

        let limited = try OwnedBlobContext(maximumBytes: 16384, maximumExports: 1, counts: counts)
        try limited.publish(blobID: 1, size: 16384); nativeAllocations += 1
        try check(rejects { try limited.publish(blobID: 2, size: 16384) }, "provider allocation/export quotas")
        try check(rejects { try limited.publish(blobID: 1, size: 16384) }, "provider blob ID uniqueness")
        limited.retire()
        try check(counts.snapshot["live"] == 0, "unclaimed provider export retirement releases mmap")
    }
    static func stoppedUnmap() throws {
        let (mapper, _, core, _, counts) = try setup()
        _ = try sync(core, create(1))
        core.process(resource(0x208, 1), queue: 0, outputCapacity: 32, readMemory: { _, _ in Data() }) { _ in }
        let map = try mapper.take(); map.completion(true)
        var replies: [GPUCompletion?] = []
        core.process(resource(0x209, 1), queue: 0, outputCapacity: 24, readMemory: { _, _ in Data() }) { replies.append($0) }
        let unmap = try mapper.take()
        core.confirmStopped()
        try check(map.backing != nil && core.pendingCount == 1, "stop retains pending unmap allocation")
        unmap.completion(false); unmap.completion(true)
        try check(replies.count == 1 && replies[0] == nil && map.backing == nil, "confirmed stop plus settled failed unmap releases without an ACK")
        try clean(core, counts)
    }
    static func callbackOwnership() throws {
        let (mapper, _, core, _, counts) = try setup()
        _ = try sync(core, create(1))
        weak var backing: OwnedBlobBacking?
        var observed = false
        core.process(resource(0x208, 1), queue: 0, outputCapacity: 32, readMemory: { _, _ in Data() }) { _ in
            observed = backing != nil
        }
        let map = try mapper.take(); backing = map.backing
        core.confirmStopped(); map.completion(true)
        try check(observed && backing == nil, "native page lives through entire consumer callback, even at stop")
        try clean(core, counts)
    }
    static func main() throws {
        try ordinary(); try rejectionAndNamespace()
        for stop in [false, true] { for success in [false, true] { try cancellation(stop: stop, success: success) } }
        try reuseAndProviderPin(); try callbackOwnership(); try quotasAndReorderedCallbacks(); try stoppedUnmap()
        print("G2_BLOB_BOUNDARY_PASS checks=\(checks) native_allocations=\(nativeAllocations) actual_mmap=true callbacks=directed vm_boot=false metal_workload=false gpu_features=0 rendering_context_stream=false")
    }
}
