import Foundation
import Metal
import CryptoKit

enum BlobMetalTestFault: Error { case failed(String) }
final class ImmediateBlobAddressSpace: BlobAddressSpace {
    let granule: UInt64 = 16384, aperture: UInt64 = 65536, cached = true
    var pointer: UInt = 0
    func map(_ backing: OwnedBlobBacking, offset: UInt64, completion: @escaping (Bool) -> Void) {
        pointer = UInt(bitPattern: backing.pointer); completion(true)
    }
    func unmap(offset: UInt64, bytes: UInt64, completion: @escaping (Bool) -> Void) { completion(true) }
}
final class BlobMetalResult {
    private let lock = NSLock()
    private var result: Result<[String: Any], Error>?
    func store(_ value: Result<[String: Any], Error>) { lock.lock(); result = value; lock.unlock() }
    func take() throws -> [String: Any] {
        lock.lock(); defer { lock.unlock() }
        guard let result else { throw BlobMetalTestFault.failed("missing real GPU result") }; return try result.get()
    }
}

@main struct BlobMetalTests {
    static func require(_ value: @autoclosure () -> Bool, _ label: String) throws {
        guard value() else { throw BlobMetalTestFault.failed(label) }
    }
    static func send(_ core: ID16Core, _ request: Data, expected: GPUCode) throws {
        var reply: GPUCompletion?
        core.process(request, queue: 0, outputCapacity: 32, readMemory: { _, _ in Data() }) { reply = $0 }
        try require(reply?.code == expected, "standard resource response")
    }
    static func run(_ counts: BlobAllocationCounts) throws -> [String: Any] {
        guard let device = MTLCreateSystemDefaultDevice(), device.hasUnifiedMemory,
              let queue = device.makeCommandQueue(maxCommandBufferCount: 1), let event = device.makeSharedEvent(),
              let command = queue.makeCommandBuffer() else { throw BlobMetalTestFault.failed("native Metal provider") }
        event.signaledValue = 0
        defer { event.signaledValue = 1 }
        let source = """
        #include <metal_stdlib>
        using namespace metal;
        kernel void blob_flip(device uint *words [[buffer(0)]], uint i [[thread_position_in_grid]]) {
            words[i] ^= 0xa5c39e71u;
        }
        """
        let library = try device.makeLibrary(source: source, options: nil)
        guard let function = library.makeFunction(name: "blob_flip") else { throw BlobMetalTestFault.failed("shader") }
        let pipeline = try device.makeComputePipelineState(function: function)
        let context = try OwnedBlobContext(counts: counts, device: device)
        try context.publish(blobID: 9, size: 16384)
        try context.withBytes(blobID: 9) { bytes in
            for index in 0..<4096 { bytes.storeBytes(of: (UInt32(index) &* 7919 &+ 117).littleEndian, toByteOffset: index * 4, as: UInt32.self) }
        }
        let mapper = ImmediateBlobAddressSpace(), blobs = try StandardBlobResources(addressSpace: mapper)
        try blobs.bind(context: context, id: 4)
        let core = ID16Core(blobs: blobs)
        var create = GPUWire.header(0x10c)
        create.replaceSubrange(16..<20, with: withUnsafeBytes(of: UInt32(4).littleEndian) { Data($0) })
        for word: UInt32 in [1, 2, 1, 0] { GPUWire.append(word, to: &create) }
        GPUWire.append(UInt64(9), to: &create); GPUWire.append(UInt64(16384), to: &create)
        try send(core, create, expected: .ok)
        var map = GPUWire.header(0x208)
        GPUWire.append(UInt32(1), to: &map); GPUWire.append(UInt32(0), to: &map); GPUWire.append(UInt64(0), to: &map)
        try send(core, map, expected: .mapInfo)
        let operation = try blobs.beginProviderUse(id: 1)
        let done = DispatchSemaphore(value: 0), result = BlobMetalResult()
        try blobs.withProviderBacking(operation) { backing in
            guard let buffer = backing.metalBuffer else { throw BlobMetalTestFault.failed("provider buffer") }
            command.encodeWaitForEvent(event, value: 1)
            guard let compute = command.makeComputeCommandEncoder() else { throw BlobMetalTestFault.failed("compute encoder") }
            compute.setComputePipelineState(pipeline); compute.setBuffer(buffer, offset: 0, index: 0)
            compute.dispatchThreads(MTLSize(width: 4096, height: 1, depth: 1),
                                    threadsPerThreadgroup: MTLSize(width: min(256, pipeline.maxTotalThreadsPerThreadgroup), height: 1, depth: 1))
            compute.endEncoding()
            try require(buffer.contents() == backing.pointer && mapper.pointer == UInt(bitPattern: backing.pointer), "same provider/mapper/Metal allocation")
            command.addCompletedHandler { [backing] completed in
                do {
                    try require(completed.status == .completed && completed.error == nil
                                && completed.gpuStartTime > 0 && completed.gpuEndTime > completed.gpuStartTime, "real successful GPU completion")
                    var expected = Data()
                    for index in 0..<4096 { GPUWire.append((UInt32(index) &* 7919 &+ 117) ^ 0xa5c39e71, to: &expected) }
                    let actual = Data(bytes: backing.pointer, count: backing.size)
                    try require(actual == expected, "independent full allocation reconstruction")
                    result.store(.success(["status": completed.status.rawValue, "gpu_start": completed.gpuStartTime,
                        "gpu_end": completed.gpuEndTime, "bytes": backing.size, "same_allocation": true,
                        "page_sha256": SHA256.hash(data: actual).map { String(format: "%02x", $0) }.joined()]))
                } catch { result.store(.failure(error)) }
                done.signal()
            }
        }
        command.commit()
        try require(done.wait(timeout: .now() + 0.01) == .timedOut, "event keeps the real command pending")
        core.reset() // Production host ledger transition, NOT a VZ or physical GPU reset.
        try require(core.pendingCount == 1 && counts.snapshot["live"] == 1, "event-gated provider page retained through retirement")
        event.signaledValue = 1
        guard done.wait(timeout: .now() + 3) == .success else { throw BlobMetalTestFault.failed("three-second GPU deadline") }
        let evidence = try result.take()
        let settlement = try blobs.finishProviderUse(operation, success: true)
        try require(settlement.cancelled && !settlement.replySuccess && core.pendingCount == 0 && core.allocatedBytes == 0, "stale provider result cannot authorize a new-generation ACK")
        core.confirmStopped()
        return evidence
    }
    static func main() throws {
        let counts = BlobAllocationCounts()
        let evidence = try autoreleasepool { try run(counts) }
        let deadline = DispatchTime.now() + 3
        while counts.snapshot["live"] != 0 && DispatchTime.now() < deadline { Thread.sleep(forTimeInterval: 0.005) }
        let cleanup = counts.snapshot
        try require(cleanup["live"] == 0 && cleanup["metal_buffers"] == 0 && cleanup["bytes"] == 0
                    && cleanup["created"] == 1 && cleanup["released"] == 1 && cleanup["munmap_failures"] == 0, "exact native allocation/buffer cleanup")
        let record: [String: Any] = ["event": "g2_blob_metal_pass", "gpu_completions": 1, "result": evidence,
            "cleanup": cleanup, "mapping_callbacks": "directed, not VZ", "vm_boot": false,
            "inflight_vz_reset": false, "guest_vulkan": false, "gpu_features": 0]
        print(String(data: try JSONSerialization.data(withJSONObject: record, options: [.sortedKeys]), encoding: .utf8)!)
    }
}
