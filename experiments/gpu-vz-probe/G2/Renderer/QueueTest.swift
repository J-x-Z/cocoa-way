import Foundation
import CryptoKit
import Darwin

enum QueueTestFault: Error { case failed(String) }
final class QueueAddressSpace: BlobAddressSpace {
    let granule: UInt64 = 16384, aperture: UInt64 = 65536, cached = true
    func map(_ backing: OwnedBlobBacking, offset: UInt64, completion: @escaping (Bool) -> Void) {
        completion(offset == 0 && backing.size == 16384)
    }
    func unmap(offset: UInt64, bytes: UInt64, completion: @escaping (Bool) -> Void) {
        completion(offset == 0 && bytes == 16384)
    }
}
@main struct RendererQueueTest {
    static var checks = 0
    static func check(_ value: @autoclosure () throws -> Bool, _ label: String) throws {
        guard try value() else { throw QueueTestFault.failed(label) }; checks += 1
    }
    static func create() -> Data {
        var data = GPUWire.header(0x10c)
        data.replaceSubrange(16..<20, with: withUnsafeBytes(of: UInt32(7).littleEndian) { Data($0) })
        for word: UInt32 in [11, 2, 1, 0] { GPUWire.append(word, to: &data) }
        GPUWire.append(UInt64(0x1000), to: &data); GPUWire.append(UInt64(16384), to: &data)
        return data
    }
    static func resource(_ command: UInt32) -> Data {
        var data = GPUWire.header(command)
        GPUWire.append(UInt32(11), to: &data); GPUWire.append(UInt32(0), to: &data)
        if command == 0x208 { GPUWire.append(UInt64(0), to: &data) }
        return data
    }
    static func request(_ core: ID16Core, _ data: Data) throws -> GPUCompletion {
        var replies: [GPUCompletion?] = []
        core.process(data, queue: 0, outputCapacity: 128, readMemory: { _, _ in Data() }) { replies.append($0) }
        guard replies.count == 1, let reply = replies[0] else { throw QueueTestFault.failed("missing ID16 reply") }
        return reply
    }
    static func run() throws {
        let provider = try RendererBlobProvider(), owner = provider.owner
        let counts = provider.context.counts
        try provider.publish(blobID: 0x1000, size: 16384)
        let blobs = try StandardBlobResources(addressSpace: QueueAddressSpace())
        try blobs.bind(context: provider.context, id: 7)
        let core = ID16Core(blobs: blobs)
        var use: GPUOperation?
        do {
            try check(try request(core, create()).code == .ok, "ID16 actual renderer CREATE")
            try check(try request(core, resource(0x208)).code == .mapInfo, "ID16 host map callback")
            let ticket = try blobs.beginProviderUse(id: 11); use = ticket
            _ = try blobs.withProviderBytes(ticket) { $0.initializeMemory(as: UInt8.self, repeating: 0xa5) }
            try provider.prepareFill(blobID: 0x1000, bytes: 8192)
            var info = owner.fillInfo
            print("requirements size=\(info.requirement_size) alignment=\(info.requirement_alignment) memory_bits=\(info.memory_bits) external_features=\(info.external_features) compatible_handles=\(info.compatible_handles)")
            try owner.submitFill(pattern: 0x6c37a195)
            try check(owner.waitFill(milliseconds: 0) == ETIMEDOUT, "zero-poll deadline fails closed")
            try check(owner.fillInfo.retained == 1 && owner.fillInfo.cleanup_debt == 1
                      && owner.rendererCounts.pins == 1 && owner.info.frees == 0, "unobserved fence retains actual pages and debt")
            try check(owner.probeRetainedFill() == 0, "raw unmap/unref/free/close all blocked before fence observation")
            try check(try request(core, resource(0x209)).code == .invalidParameter, "G2 provider-use pin blocks unmap")
            print("unobserved_fence zero_poll_timeout=true native_pins=\(owner.rendererCounts.pins) cleanup_debt=\(owner.fillInfo.cleanup_debt) actual_gpu_stall_claimed=false")
            fflush(stdout)
            try check(owner.waitFill(milliseconds: 3000) == 0, "actual native GPU fence completes")
            info = owner.fillInfo
            try check(info.submissions == 1 && info.fence_complete == 1 && info.last_vk_result == 0,
                      "real vkQueueSubmit and native GetFenceStatus success")
            let data = try blobs.withProviderBacking(ticket) { backing -> Data in
                try check(UInt(bitPattern: backing.pointer) == provider.nativeAddress(blobID: 0x1000), "no copy/replacement allocation")
                let pattern: [UInt8] = [0x95, 0xa1, 0x37, 0x6c]
                for i in backing.bytes.indices {
                    try check(backing.bytes[i] == (i < 8192 ? pattern[i % 4] : 0xa5), "GPU fill plus untouched tail")
                }
                return Data(backing.bytes)
            }
            let sha = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
            print("gpu_readback bytes=\(data.count) filled=8192 tail=8192 sha256=\(sha) fence_complete=\(info.fence_complete) vk_result=\(info.last_vk_result)")
            try owner.cleanupFill()
            try check(owner.fillInfo.retained == 0 && owner.fillInfo.cleanup_debt == 0 && owner.rendererCounts.pins == 0,
                      "fence/pool/buffer retired before native page unpin")
            try check(try !blobs.finishProviderUse(ticket, success: true).cancelled, "G2 ticket settles only after GPU completion")
            use = nil
            try check(try request(core, resource(0x209)).code == .ok, "post-fence unmap")
            try check(try request(core, resource(0x102)).code == .ok, "post-fence unref")
            try blobs.retireContext(id: 7); provider.retire(); core.confirmStopped()
            try check(owner.closed && owner.info.allocations == 1 && owner.info.frees == 1
                      && owner.exports == 0 && owner.failures == 0 && counts.snapshot["live"] == 0
                      && counts.snapshot["munmap_failures"] == 0 && core.allocatedBytes == 0 && core.pendingCount == 0,
                      "all real/native/ID16 resources drained normally")
            print("PASS queue checks=\(checks) submissions=1 gpu_fences=1 native_allocations=1 native_frees=1 pins=0 cleanup_debt=0 owner_closed=true guest_execution=0 vz_callbacks=0")
        } catch {
            let info = owner.fillInfo
            fputs("FAIL queue \(error) stage=\(info.stage) live_objects=\(info.live_objects) submitted=\(info.submissions) fence_complete=\(info.fence_complete) retained=\(info.retained) cleanup_debt=\(info.cleanup_debt)\n", stderr)
            fflush(stdout); fflush(stderr)
            if info.retained != 0 {
                // Never unwind the backing/ticket before completion. The owned
                // supervisor ends this failed process; that is not clean shutdown.
                _ = withExtendedLifetime((provider, blobs, core, use)) { sleep(60) }
                exit(1)
            }
            try? owner.cleanupFill()
            if let use { _ = try? blobs.finishProviderUse(use, success: false) }
            core.confirmStopped(); provider.retire()
            throw error
        }
    }
    static func main() {
        do { try run() }
        catch { fputs("FAIL queue setup/cleanup: \(error)\n", stderr); exit(1) }
    }
}
