import Foundation
import Metal
import Darwin

// A resource provider, not a Virgl/Venus command-stream implementation.
final class BlobAllocationCounts {
    private let lock = NSLock()
    private var live = 0, bytes = 0, buffers = 0, created = 0, released = 0, failures = 0
    func allocated(_ size: Int, metal: Bool = false) {
        lock.lock(); defer { lock.unlock() }
        live += 1; bytes += size; created += 1; if metal { buffers += 1 }
    }
    func freed(_ size: Int, success: Bool, metal: Bool = false) {
        lock.lock(); defer { lock.unlock() }
        if success { live -= 1; bytes -= size; released += 1; if metal { buffers -= 1 } } else { failures += 1 }
    }
    var snapshot: [String: Int] {
        lock.lock(); defer { lock.unlock() }
        return ["live": live, "bytes": bytes, "metal_buffers": buffers, "created": created, "released": released, "munmap_failures": failures]
    }
}

final class OwnedBlobBacking {
#if CW_GAME_SLOT
    static let gameSlotBytes = 9 << 20
#endif
    let pointer: UnsafeMutableRawPointer
    let size: Int
    let metalBuffer: MTLBuffer?
    fileprivate let counts: BlobAllocationCounts
    private let releaseExternal: (() -> Bool)?
    init(size: Int, counts: BlobAllocationCounts, device: MTLDevice? = nil) throws {
        releaseExternal = nil
        guard size > 0, size <= 1024 * 1024, size % Int(getpagesize()) == 0 else { throw GPUCode.invalidParameter }
        if let device { guard device.hasUnifiedMemory else { throw GPUCode.unspecified } }
        guard let pointer = mmap(nil, size, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0),
              pointer != MAP_FAILED else { throw GPUCode.outOfMemory }
        self.pointer = pointer; self.size = size; self.counts = counts
        if let device {
            guard let buffer = device.makeBuffer(bytesNoCopy: pointer, length: size,
                    options: [.storageModeShared, .hazardTrackingModeTracked], deallocator: { pointer, length in
                        counts.freed(length, success: munmap(pointer, length) == 0, metal: true)
                    }) else { munmap(pointer, size); throw GPUCode.outOfMemory }
            counts.allocated(size, metal: true); metalBuffer = buffer
            guard buffer.contents() == pointer, buffer.length == size, buffer.storageMode == .shared else { throw GPUCode.unspecified }
        } else { metalBuffer = nil; counts.allocated(size) }
    }
    // The native renderer remains the allocator and final owner. This wrapper
    // must not munmap its storage or synthesize another Metal allocation.
    init(borrowing pointer: UnsafeMutableRawPointer, size: Int, counts: BlobAllocationCounts, maximumSize: Int = 1024 * 1024,
         release: @escaping () -> Bool) throws {
        let standard = maximumSize == 1024 * 1024 || maximumSize == 8 * 1024 * 1024
            || maximumSize == Int(CW_VENUS_DEVICE_MIB) << 20
#if CW_GAME_SLOT
        let allowed = standard || (maximumSize == Self.gameSlotBytes && size == Self.gameSlotBytes)
#else
        let allowed = standard
#endif
        guard allowed,
              size > 0, size <= maximumSize, size % Int(getpagesize()) == 0,
              UInt(bitPattern: pointer) % UInt(getpagesize()) == 0 else { throw GPUCode.invalidParameter }
        self.pointer = pointer; self.size = size; self.counts = counts
        metalBuffer = nil; releaseExternal = release; counts.allocated(size)
    }
    deinit {
        if let releaseExternal { counts.freed(size, success: releaseExternal()) }
        else if metalBuffer == nil { counts.freed(size, success: munmap(pointer, size) == 0) }
    }
    var bytes: UnsafeMutableRawBufferPointer { UnsafeMutableRawBufferPointer(start: pointer, count: size) }
}

fileprivate final class BlobExport {
    let backing: OwnedBlobBacking
    var claimed = false
    init(_ backing: OwnedBlobBacking) { self.backing = backing }
}

final class BlobExportLease {
    private let export: BlobExport
    fileprivate init(_ export: BlobExport) { self.export = export; export.claimed = true }
    var backing: OwnedBlobBacking { export.backing }
    deinit { export.claimed = false }
}

// Trusted provider-side context. Wire CTX_CREATE/SUBMIT_3D must not fabricate one.
// All context/resource operations are serialized on the owning device queue.
final class OwnedBlobContext {
    let granule: Int
    let counts: BlobAllocationCounts
    private var exports: [UInt64: BlobExport] = [:]
    private let maximumBytes: Int, maximumExports: Int
    private let device: MTLDevice?
    private let resolver: ((UInt64, UInt64, UInt32) throws -> OwnedBlobBacking)?
    private(set) var live = true
    init(granule: Int = 16384, maximumBytes: Int = 1024 * 1024, maximumExports: Int = 16,
         counts: BlobAllocationCounts = BlobAllocationCounts(), device: MTLDevice? = nil,
         resolver: ((UInt64, UInt64, UInt32) throws -> OwnedBlobBacking)? = nil) throws {
        guard granule == Int(getpagesize()), maximumBytes > 0, maximumExports > 0 else { throw GPUCode.invalidParameter }
        self.granule = granule; self.maximumBytes = maximumBytes; self.maximumExports = maximumExports; self.counts = counts
        self.device = device
        self.resolver = resolver
    }
    func publish(blobID: UInt64, size: Int) throws {
        guard live else { throw GPUCode.invalidContext }
        guard blobID != 0, exports[blobID] == nil else { throw GPUCode.invalidResource }
        guard size > 0, size % granule == 0 else { throw GPUCode.invalidParameter }
        // Retired-but-leased objects still consume the provider quota.
        let used = counts.snapshot["bytes"]!
        guard exports.count < maximumExports, size <= maximumBytes, used <= maximumBytes - size else { throw GPUCode.outOfMemory }
        exports[blobID] = BlobExport(try OwnedBlobBacking(size: size, counts: counts, device: device))
    }
    func publish(blobID: UInt64, borrowing backing: OwnedBlobBacking) throws {
        guard live else { throw GPUCode.invalidContext }
        guard blobID != 0, exports[blobID] == nil else { throw GPUCode.invalidResource }
        guard backing.counts === counts, backing.size % granule == 0 else { throw GPUCode.invalidParameter }
        // The borrowed backing already accounts for its bytes, including leases
        // retained after namespace retirement.
        guard exports.count < maximumExports, backing.size <= maximumBytes,
              counts.snapshot["bytes"]! <= maximumBytes else { throw GPUCode.outOfMemory }
        exports[blobID] = BlobExport(backing)
    }
    func withBytes<T>(blobID: UInt64, _ body: (UnsafeMutableRawBufferPointer) throws -> T) throws -> T {
        guard live else { throw GPUCode.invalidContext }
        guard let export = exports[blobID], !export.claimed else { throw GPUCode.invalidResource }
        return try body(export.backing.bytes)
    }
    func claim(blobID: UInt64, size: UInt64, resourceID: UInt32 = 0) throws -> BlobExportLease {
        guard live else { throw GPUCode.invalidContext }
        if let resolver, exports[blobID] == nil {
            guard resourceID != 0, size > 0, size % UInt64(granule) == 0 else { throw GPUCode.invalidParameter }
            guard size <= UInt64(maximumBytes), counts.snapshot["bytes"]! <= maximumBytes - Int(size)
            else { throw GPUCode.outOfMemory }
            // An ephemeral export is owned only by its resource lease. Native
            // renderer validation, not a host-created fake allocation, resolves ID 0
            // (standard transport SHM) or an actual stream-created VkDeviceMemory.
            let backing = try resolver(blobID, size, resourceID)
            guard backing.counts === counts, UInt64(backing.size) == size else { throw GPUCode.invalidParameter }
            return BlobExportLease(BlobExport(backing))
        }
        guard let export = exports[blobID], !export.claimed else { throw GPUCode.invalidResource }
        guard size == UInt64(export.backing.size) else { throw GPUCode.invalidParameter }
        return BlobExportLease(export)
    }
    func retire() { live = false; exports.removeAll() }
    deinit { retire() }
}

protocol BlobAddressSpace: AnyObject {
    var granule: UInt64 { get }
    var aperture: UInt64 { get }
    var cached: Bool { get }
    // Completion must run on the same serial device queue, at most once.
    func map(_ backing: OwnedBlobBacking, offset: UInt64, completion: @escaping (Bool) -> Void)
    func unmap(offset: UInt64, bytes: UInt64, completion: @escaping (Bool) -> Void)
}
