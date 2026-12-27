import Foundation

enum AdapterFault: Error { case failed(String) }
final class AdapterAddressSpace: BlobAddressSpace {
    let granule: UInt64 = 16384, aperture: UInt64 = 65536, cached = true
    weak var backing: OwnedBlobBacking?
    private var pending: ((Bool) -> Void)?
    var maps = 0, unmaps = 0
    func map(_ backing: OwnedBlobBacking, offset: UInt64, completion: @escaping (Bool) -> Void) {
        precondition(pending == nil && offset == 0)
        self.backing = backing; pending = completion; maps += 1
    }
    func unmap(offset: UInt64, bytes: UInt64, completion: @escaping (Bool) -> Void) {
        precondition(pending == nil && offset == 0 && bytes == 16384)
        pending = completion; unmaps += 1
    }
    func finish(_ success: Bool) throws {
        guard let callback = pending else { throw AdapterFault.failed("missing callback") }
        pending = nil; callback(success)
    }
}

@main struct RendererAdapterTest {
    static var checks = 0
    static func check(_ value: @autoclosure () throws -> Bool, _ label: String) throws {
        guard try value() else { throw AdapterFault.failed(label) }; checks += 1
    }
    static func rejects(_ body: () throws -> Void) -> Bool { do { try body(); return false } catch { return true } }
    static func create(_ blob: UInt64, id: UInt32 = 11) -> Data {
        var data = GPUWire.header(0x10c)
        data.replaceSubrange(16..<20, with: withUnsafeBytes(of: UInt32(7).littleEndian) { Data($0) })
        for word: UInt32 in [id, 2, 1, 0] { GPUWire.append(word, to: &data) }
        GPUWire.append(blob, to: &data); GPUWire.append(UInt64(16384), to: &data); return data
    }
    static func map(_ id: UInt32) -> Data {
        var data = GPUWire.header(0x208, flags: 1, fence: 123)
        GPUWire.append(id, to: &data); GPUWire.append(UInt32(0), to: &data)
        GPUWire.append(UInt64(0), to: &data); return data
    }
    static func sync(_ core: ID16Core, _ data: Data) throws -> GPUCompletion {
        var replies: [GPUCompletion?] = []
        core.process(data, queue: 0, outputCapacity: 128, readMemory: { _, _ in Data() }) { replies.append($0) }
        guard replies.count == 1, let result = replies[0] else { throw AdapterFault.failed("missing synchronous reply") }
        return result
    }
    static func main() throws {
        let provider = try RendererBlobProvider(), mapper = AdapterAddressSpace()
        let owner = provider.owner, counts = provider.context.counts
        try check(owner.info.device_type == 1 && owner.info.memory_flags & 0xe == 0xe, "real physical device and visible/coherent/cached memory")
        try check(rejects { try provider.publish(blobID: 0, size: 16384) }, "no invented zero allocation")
        try provider.publish(blobID: 0x1000, size: 16384)
        try check(owner.info.allocations == 1 && owner.info.live_bytes == 16384, "actual VkAllocateMemory")
        try check(rejects { try provider.publish(blobID: 0x1000, size: 16384) }, "no duplicate native allocation")
        try provider.context.withBytes(blobID: 0x1000) { bytes in
            for i in bytes.indices { bytes[i] = UInt8(truncatingIfNeeded: i * 19 + 7) }
        }
        let blobs = try StandardBlobResources(addressSpace: mapper)
        try blobs.bind(context: provider.context, id: 7)
        let core = ID16Core(blobs: blobs)
        try check(try sync(ID16Core(), create(0x1000)).code != .ok, "default provider remains off")
        try check(try sync(core, create(0xbad)).code == .invalidResource, "unknown renderer memory cannot become ID16 storage")
        try check(try sync(core, create(0x1000)).code == .ok, "ID16 CREATE_BLOB claims real renderer export")
        try check(try sync(core, create(0x1000, id: 12)).code == .invalidResource, "exclusive renderer export lease")
        var replies: [GPUCompletion?] = []
        func startMap() {
            core.process(map(11), queue: 0, outputCapacity: 32, readMemory: { _, _ in Data() }) { replies.append($0) }
        }
        startMap()
        try check(replies.isEmpty && core.pendingCount == 1, "no early map/fence ACK")
        try check(mapper.backing.map { UInt(bitPattern: $0.pointer) } == provider.nativeAddress(blobID: 0x1000), "exact native renderer mapping passed to address-space adapter")
        try mapper.finish(false)
        try check(replies.count == 1 && replies[0]?.code == .unspecified && counts.snapshot["live"] == 1, "failed host map retains actual renderer backing")
        replies.removeAll(); startMap(); try mapper.finish(true)
        try check(replies.count == 1 && replies[0]?.code == .mapInfo && GPUWire.u64(replies[0]!.response, 8) == 123, "standard MAP_INFO after callback")
        let use = try blobs.beginProviderUse(id: 11)
        try blobs.withProviderBacking(use) { backing in
            try check(UInt(bitPattern: backing.pointer) == provider.nativeAddress(blobID: 0x1000), "ID16 provider-use lease aliases native allocation")
            for i in backing.bytes.indices {
                try check(backing.bytes[i] == UInt8(truncatingIfNeeded: i * 19 + 7), "full actual native provider byte pattern")
            }
            backing.bytes[0] ^= 0xff
        }
        try blobs.retireContext(id: 7); provider.retire()
        try check(!owner.closed && owner.exports == 1 && owner.info.frees == 0 && counts.snapshot["live"] == 1, "retired context cannot release in-use native VkDeviceMemory")
        try check(rejects { try provider.publish(blobID: 0x2000, size: 16384) }, "retired native provider rejects new work")
        try check(rejects { _ = try RendererBlobProvider() }, "process-global renderer cannot replace a leased native owner")
        try check(try blobs.finishProviderUse(use, success: true).cancelled, "retired-generation provider use cannot ACK")
        try mapper.finish(false)
        try check(counts.snapshot["live"] == 1 && owner.info.frees == 0, "failed cleanup retains real allocation")
        blobs.retryCleanup(); try mapper.finish(true)
        try check(core.pendingCount == 0 && core.allocatedBytes == 0, "ID16 ledger fully drained")
        try check(counts.snapshot["live"] == 0 && counts.snapshot["bytes"] == 0 && counts.snapshot["created"] == 1
                  && counts.snapshot["released"] == 1 && counts.snapshot["munmap_failures"] == 0, "borrowed mapping released once, no synthetic munmap")
        try check(owner.closed && owner.exports == 0 && owner.failures == 0 && owner.info.allocations == 1
                  && owner.info.frees == 1 && owner.info.live_bytes == 0, "real VkFreeMemory/device/instance/session cleanup after final callback")
        core.confirmStopped()
        print("PASS renderer_adapter checks=\(checks) native_allocations=\(owner.info.allocations) native_frees=\(owner.info.frees) exports=\(owner.exports) failures=\(owner.failures) closed=\(owner.closed) maps=\(mapper.maps) unmaps=\(mapper.unmaps) gpu_submissions=0 vz_callbacks=0 guest_execution=0")
    }
}
