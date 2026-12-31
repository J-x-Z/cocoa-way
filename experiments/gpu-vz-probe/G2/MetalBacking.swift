import Foundation
import Metal
import CryptoKit
import Darwin

enum MetalLabFault: Error { case device, allocation, alias, command, backpressure, completion(String) }

// Counts our owned resources, not driver-internal caches. Metal callbacks may release off-main.
final class LabAllocationCounts {
    static let shared = LabAllocationCounts()
    private let lock = NSLock()
    private var allocations = 0, buffers = 0, unmapFailures = 0
    private var created = 0, released = 0
    func change(allocations: Int, buffers: Int, unmapFailed: Bool = false) {
        lock.lock(); defer { lock.unlock() }
        self.allocations += allocations; self.buffers += buffers
        if allocations > 0 { created += allocations }
        if allocations < 0 { released -= allocations }
        if unmapFailed { unmapFailures += 1 }
    }
    var snapshot: [String: Int] {
        lock.lock(); defer { lock.unlock() }
        return ["allocations": allocations, "metal_buffers": buffers, "munmap_failures": unmapFailures]
    }
    var totals: [String: Int] {
        lock.lock(); defer { lock.unlock() }
        return ["created": created, "released": released]
    }
}

final class LabPage {
    let pointer: UnsafeMutableRawPointer
    let metalBuffer: MTLBuffer?
    var bytes: UnsafeMutableRawBufferPointer { UnsafeMutableRawBufferPointer(start: pointer, count: LabRequest.pageBytes) }

    init(metal: MetalLabProvider? = nil) throws {
        guard getpagesize() == LabRequest.pageBytes else { throw MapFault.bounds }
        guard let pointer = mmap(nil, LabRequest.pageBytes, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0),
              pointer != MAP_FAILED else { throw MetalLabFault.allocation }
        guard UInt(bitPattern: pointer) % UInt(LabRequest.pageBytes) == 0 else {
            munmap(pointer, LabRequest.pageBytes); throw MetalLabFault.alias
        }
        self.pointer = pointer
        if let metal {
            guard let buffer = metal.device.makeBuffer(bytesNoCopy: pointer, length: LabRequest.pageBytes,
                    options: [.storageModeShared, .hazardTrackingModeTracked], deallocator: { pointer, length in
                        let result = munmap(pointer, length)
                        LabAllocationCounts.shared.change(allocations: -1, buffers: -1, unmapFailed: result != 0)
                    }) else {
                munmap(pointer, LabRequest.pageBytes); throw MetalLabFault.allocation
            }
            LabAllocationCounts.shared.change(allocations: 1, buffers: 1)
            metalBuffer = buffer
            guard buffer.contents() == pointer, buffer.length == LabRequest.pageBytes,
                  buffer.storageMode == .shared else { throw MetalLabFault.alias }
        } else {
            metalBuffer = nil
            LabAllocationCounts.shared.change(allocations: 1, buffers: 0)
        }
    }
    deinit {
        // For GPU pages the last MTLBuffer owner, including an in-flight command, frees the mmap.
        if metalBuffer == nil {
            let result = munmap(pointer, LabRequest.pageBytes)
            LabAllocationCounts.shared.change(allocations: -1, buffers: 0, unmapFailed: result != 0)
        }
    }
}

final class MetalLabProvider {
    let device: MTLDevice
    private let queue: MTLCommandQueue
    private let pipeline: MTLComputePipelineState
    private let lock = NSLock()
    private var pending = false
    private var submitted = 0, completed = 0
    var submissions: Int { activity["submissions"]! }
    var activity: [String: Int] {
        lock.lock(); defer { lock.unlock() }
        return ["submissions": submitted, "gpu_completed": completed, "pending": pending ? 1 : 0]
    }
    static let shader = """
    #include <metal_stdlib>
    using namespace metal;
    kernel void g2_advance(device uchar *page [[buffer(0)]], constant uint &seed [[buffer(1)]],
                           uint i [[thread_position_in_grid]]) {
        uint next = seed + 1u;
        uchar old_value = uchar((i * 13u + seed * 29u) ^ (i >> 7));
        uchar new_value = uchar((i * 13u + next * 29u) ^ (i >> 7));
        page[i] = page[i] ^ old_value ^ new_value;
    }
    """

    init() throws {
        guard let device = MTLCreateSystemDefaultDevice(), device.hasUnifiedMemory,
              let queue = device.makeCommandQueue(maxCommandBufferCount: 1) else { throw MetalLabFault.device }
        let library = try device.makeLibrary(source: Self.shader, options: nil)
        guard let function = library.makeFunction(name: "g2_advance") else { throw MetalLabFault.command }
        self.device = device; self.queue = queue
        pipeline = try device.makeComputePipelineState(function: function)
    }
    var identity: [String: Any] {
        ["device": device.name, "registry_id": String(device.registryID), "unified_memory": device.hasUnifiedMemory,
         "shader_sha256": SHA256.hash(data: Data(Self.shader.utf8)).map { String(format: "%02x", $0) }.joined(),
         "max_pending": 1, "gpu_feature_bits": 0, "g2_gate": "NOT_GO_PARTIAL"]
    }

    // Callback runs on callbackQueue only after the real Metal completion handler. No CPU rewrite.
    func advance(_ page: LabPage, logical: Int, seed: UInt32, offset: Int = 0, waitFor: MTLSharedEvent? = nil,
                 callbackQueue: DispatchQueue, completion: @escaping (Result<[String: Any], Error>) -> Void) throws {
        lock.lock(); defer { lock.unlock() }
        guard !pending else { throw MetalLabFault.backpressure }
        try LabPattern.verify(page.bytes, logical: logical, seed: seed, offset: offset)
        guard let buffer = page.metalBuffer, buffer.device.registryID == device.registryID,
              buffer.contents() == page.pointer else { throw MetalLabFault.alias }
        guard let command = queue.makeCommandBuffer() else { throw MetalLabFault.command }
        if let waitFor {
            // MTLEvent.h explicitly defines a nil device for cross-device MTLSharedEvent.
            if let owner = waitFor.device, owner.registryID != device.registryID { throw MetalLabFault.device }
            command.encodeWaitForEvent(waitFor, value: 1)
        }
        guard let encoder = command.makeComputeCommandEncoder() else { throw MetalLabFault.command }
        command.label = "G2 private ID62 shared-page prerequisite"
        encoder.setComputePipelineState(pipeline)
        encoder.setBuffer(buffer, offset: offset, index: 0)
        var littleSeed = seed
        encoder.setBytes(&littleSeed, length: MemoryLayout<UInt32>.size, index: 1)
        encoder.dispatchThreads(MTLSize(width: logical, height: 1, depth: 1),
            threadsPerThreadgroup: MTLSize(width: min(256, pipeline.maxTotalThreadsPerThreadgroup), height: 1, depth: 1))
        encoder.endEncoding()
        pending = true; submitted += 1
        let serial = submitted
        command.addCompletedHandler { [self, page] completedCommand in
            let result: Result<[String: Any], Error>
            do {
                guard completedCommand.status == .completed, completedCommand.error == nil else {
                    throw MetalLabFault.completion(String(describing: completedCommand.error))
                }
                try LabPattern.verify(page.bytes, logical: logical, seed: seed &+ 1, offset: offset)
                result = .success(["submission": serial, "status": completedCommand.status.rawValue,
                    "gpu_start": completedCommand.gpuStartTime, "gpu_end": completedCommand.gpuEndTime,
                    "logical": logical, "buffer_offset": offset, "seed": seed, "next_seed": seed &+ 1,
                    "host_pointer": String(UInt(bitPattern: page.pointer)), "same_allocation": buffer.contents() == page.pointer,
                    "page_sha256": SHA256.hash(data: Data(bytes: page.pointer, count: LabRequest.pageBytes))
                        .map { String(format: "%02x", $0) }.joined()])
            } catch { result = .failure(error) }
            self.lock.lock(); self.completed += 1; self.lock.unlock()
            // Delivery owns the page and the sole slot, even after the Metal handler returns.
            callbackQueue.async {
                withExtendedLifetime(page) { completion(result) }
                self.lock.lock(); self.pending = false; self.lock.unlock()
            }
        }
        command.commit()
    }
}
