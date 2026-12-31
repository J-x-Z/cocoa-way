import Foundation
import Darwin

struct RendererNativeError: Error { let operation: String; let status: Int32 }

// Native FFI is compiled into the explicit lab harness only, not G2Provider.
// One serial device owner; a backing retains this owner until the G2 ledger
// releases its final map/callback/provider-use pin.
final class RendererMemoryOwner {
    private var native: OpaquePointer?
    private var retiring = false
    private(set) var exports = 0
    private(set) var failures = 0
    private(set) var info = G2NativeMemoryInfo()
    var closed: Bool { native == nil }
    var rendererCounts: G2RendererCounts {
        guard let native else { return G2RendererCounts() }
        return g2_renderer_counts(g2_native_memory_renderer(native))
    }
    var fillInfo: G2NativeFillInfo {
        guard let native else { return G2NativeFillInfo() }
        return g2_native_fill_info(native)
    }
    func prepareFill(blobID: UInt64, resourceID: UInt32, bytes: UInt64) throws {
        guard let native, !retiring else { throw GPUCode.invalidContext }
        try require(g2_native_fill_prepare(native, blobID, resourceID, bytes), "VkBuffer requirements/bind/commands")
    }
    func submitFill(pattern: UInt32) throws {
        guard let native, !retiring else { throw GPUCode.invalidContext }
        try require(g2_native_fill_submit(native, pattern), "vkQueueSubmit")
    }
    func waitFill(milliseconds: UInt32) -> Int32 {
        guard let native else { return EINVAL }
        return g2_native_fill_wait(native, milliseconds)
    }
    func probeRetainedFill() -> Int32 {
        guard let native else { return EINVAL }
        return g2_native_fill_release_probe(native)
    }
    func cleanupFill() throws {
        guard let native else { throw GPUCode.invalidContext }
        try require(g2_native_fill_cleanup(native), "completed GPU object cleanup")
    }
    init() throws {
        var handle: OpaquePointer?
        let result = g2_native_memory_open(&handle, &info)
        guard result == 0, let handle else { throw RendererNativeError(operation: "standard instance/device", status: result) }
        native = handle
    }
    private func require(_ result: Int32, _ operation: String) throws {
        guard result == 0 else { throw RendererNativeError(operation: operation, status: result) }
    }
    func export(blobID: UInt64, size: Int, resourceID: UInt32, counts: BlobAllocationCounts) throws -> OwnedBlobBacking {
        guard !retiring, let native else { throw GPUCode.invalidContext }
        guard blobID >= 0x1000, resourceID > 1, size > 0, size <= 1024 * 1024,
              size % Int(getpagesize()) == 0 else { throw GPUCode.invalidParameter }
        try require(g2_native_memory_allocate(native, blobID, UInt64(size)), "vkAllocateMemory")
        let renderer = g2_native_memory_renderer(native), context = g2_native_memory_context(native)
        let created = g2_renderer_blob_create(renderer, context, resourceID, blobID, UInt64(size), 1)
        guard created == 0 else {
            if g2_native_memory_free(native, blobID) != 0 { failures += 1 }
            throw RendererNativeError(operation: "nonzero renderer blob", status: created)
        }
        var pointer: UnsafeMutableRawPointer?
        var bytes: UInt64 = 0
        var cache: UInt32 = 0
        let mapped = g2_renderer_blob_map(renderer, resourceID, &pointer, &bytes, &cache)
        guard mapped == 0, let pointer, bytes == UInt64(size), cache == 1 else {
            if mapped == 0, g2_renderer_blob_unmap(renderer, resourceID) != 0 { failures += 1 }
            if g2_renderer_blob_destroy(renderer, resourceID) != 0 || g2_native_memory_free(native, blobID) != 0 { failures += 1 }
            throw RendererNativeError(operation: "renderer map", status: mapped == 0 ? EIO : mapped)
        }
        exports += 1
        info = g2_native_memory_info(native)
        do {
            return try OwnedBlobBacking(borrowing: pointer, size: size, counts: counts) { [self] in
                release(blobID: blobID, resourceID: resourceID)
            }
        } catch {
            _ = release(blobID: blobID, resourceID: resourceID)
            throw error
        }
    }
    private func release(blobID: UInt64, resourceID: UInt32) -> Bool {
        guard let native else { failures += 1; return false }
        let renderer = g2_native_memory_renderer(native)
        guard g2_renderer_blob_unmap(renderer, resourceID) == 0,
              g2_renderer_blob_destroy(renderer, resourceID) == 0,
              g2_native_memory_free(native, blobID) == 0 else { failures += 1; return false }
        exports -= 1
        info = g2_native_memory_info(native)
        closeIfRetired()
        return true
    }
    func retire() { retiring = true; closeIfRetired() }
    private func closeIfRetired() {
        guard retiring, exports == 0, failures == 0, let native else { return }
        if g2_native_memory_close(native) == 0 { self.native = nil }
        else { failures += 1 }
    }
    deinit {
        // A failed native cleanup remains allocated, never freed underneath a
        // surviving native map. Exposed failure/debt counters forbid acceptance.
        retire()
    }
}

final class RendererBlobProvider {
    let context: OwnedBlobContext
    let owner: RendererMemoryOwner
    private var nextResource: UInt32 = 2
    private var addresses: [UInt64: UInt] = [:]
    private var resourceIDs: [UInt64: UInt32] = [:]
    init() throws {
        owner = try RendererMemoryOwner()
        context = try OwnedBlobContext()
    }
    func publish(blobID: UInt64, size: Int) throws {
        guard context.live else { throw GPUCode.invalidContext }
        guard addresses[blobID] == nil, nextResource < UInt32.max else { throw GPUCode.invalidResource }
        let backing = try owner.export(blobID: blobID, size: size, resourceID: nextResource, counts: context.counts)
        try context.publish(blobID: blobID, borrowing: backing)
        addresses[blobID] = UInt(bitPattern: backing.pointer)
        resourceIDs[blobID] = nextResource
        nextResource += 1
    }
    func nativeAddress(blobID: UInt64) -> UInt? { context.live ? addresses[blobID] : nil }
    func prepareFill(blobID: UInt64, bytes: UInt64) throws {
        guard context.live, let resource = resourceIDs[blobID] else { throw GPUCode.invalidResource }
        try owner.prepareFill(blobID: blobID, resourceID: resource, bytes: bytes)
    }
    func retire() { context.retire(); addresses.removeAll(); resourceIDs.removeAll(); owner.retire() }
    deinit { retire() }
}
