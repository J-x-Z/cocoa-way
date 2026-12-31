enum MapFault: Error { case bounds, quota, duplicate, missing, state, overlap, backpressure, stopped }

struct MapOperation: Equatable {
    enum Kind { case map, unmap }
    let serial: UInt64, handle: UInt64, generation: UInt64, offset: UInt64, bytes: UInt64
    let kind: Kind
}

struct MapSettlement {
    let replySuccess: Bool
    let cancelled: Bool
    let needsCleanup: Bool
}

struct GPUOperation: Equatable {
    let serial: UInt64, handle: UInt64, generation: UInt64
}

// Serial device-queue state machine. It owns reservations, never borrowed pointers.
// A retired or failed-unmap allocation remains pinned until successful unmap,
// or confirmed VM stop AND completion of all outstanding API calls.
final class MappingLedger {
    enum Phase: Equatable { case idle, mapping, mapped, unmapping, quarantine }
    private struct Resource {
        let id: UInt32, handle: UInt64, generation: UInt64, logical: UInt64, allocated: UInt64
        var phase = Phase.idle
        var offset: UInt64?
        var pending: MapOperation?
        var gpu: GPUOperation?
        var retired = false
    }
    let hostPage: UInt64, guestPage: UInt64, aperture: UInt64
    let maximumBytes: UInt64, maximumResources: Int, maximumPending: Int
    private var resources: [UInt64: Resource] = [:]
    private var active: [UInt32: UInt64] = [:]
    private var nextHandle: UInt64 = 0, serial: UInt64 = 0
    private(set) var generation: UInt64 = 0
    private(set) var stopped = false
    var pendingCount: Int { resources.values.filter { $0.pending != nil || $0.gpu != nil }.count }
    var gpuPendingCount: Int { resources.values.filter { $0.gpu != nil }.count }
    var allocatedBytes: UInt64 { resources.values.reduce(0) { $0 + $1.allocated } }
    var residentCount: Int { resources.count }
    var handles: Set<UInt64> { Set(resources.keys) }

    init(hostPage: UInt64 = 16384, guestPage: UInt64 = 4096, aperture: UInt64 = 65536,
         maximumBytes: UInt64 = 1024 * 1024, maximumResources: Int = 16, maximumPending: Int = 4) throws {
        guard hostPage > 0, hostPage.nonzeroBitCount == 1, guestPage > 0, guestPage.nonzeroBitCount == 1,
              hostPage >= guestPage, aperture > 0, aperture % hostPage == 0,
              maximumBytes > 0, maximumResources > 0, maximumPending > 0 else { throw MapFault.bounds }
        self.hostPage = hostPage; self.guestPage = guestPage; self.aperture = aperture
        self.maximumBytes = maximumBytes; self.maximumResources = maximumResources; self.maximumPending = maximumPending
    }

    func create(id: UInt32, bytes: UInt64) throws -> UInt64 {
        guard !stopped else { throw MapFault.stopped }
        guard id != 0, active[id] == nil else { throw MapFault.duplicate }
        let addition = bytes.addingReportingOverflow(hostPage - 1)
        guard bytes > 0, bytes % guestPage == 0, !addition.overflow else { throw MapFault.bounds }
        let allocated = addition.partialValue & ~(hostPage - 1)
        guard allocated <= maximumBytes, allocatedBytes <= maximumBytes - allocated,
              resources.count < maximumResources else { throw MapFault.quota }
        nextHandle += 1
        let resource = Resource(id: id, handle: nextHandle, generation: generation, logical: bytes, allocated: allocated)
        resources[nextHandle] = resource; active[id] = nextHandle
        return nextHandle
    }

    func handle(id: UInt32) throws -> UInt64 {
        guard !stopped, let value = active[id] else { throw MapFault.missing }; return value
    }
    func dimensions(_ handle: UInt64) throws -> (logical: UInt64, allocated: UInt64) {
        guard let resource = resources[handle] else { throw MapFault.missing }
        return (resource.logical, resource.allocated)
    }
    func canAccess(_ handle: UInt64, offset: UInt64, bytes: UInt64) -> Bool {
        guard !stopped, let resource = resources[handle], !resource.retired, resource.generation == generation,
              resource.phase == .mapped, bytes > 0, offset <= resource.logical,
              resource.gpu == nil,
              bytes <= resource.logical - offset else { return false }
        return true
    }
    func mappedOffset(_ handle: UInt64) throws -> UInt64 {
        guard canAccess(handle, offset: 0, bytes: 1), let offset = resources[handle]?.offset else { throw MapFault.state }
        return offset
    }

    func beginMap(_ handle: UInt64, offset: UInt64) throws -> MapOperation {
        guard !stopped else { throw MapFault.stopped }
        guard var resource = resources[handle], !resource.retired else { throw MapFault.missing }
        guard resource.phase == .idle else { throw MapFault.state }
        guard offset % hostPage == 0, offset <= aperture, resource.allocated <= aperture - offset else { throw MapFault.bounds }
        guard pendingCount < maximumPending else { throw MapFault.backpressure }
        for other in resources.values where other.offset != nil {
            let start = other.offset!
            guard offset >= start + other.allocated || start >= offset + resource.allocated else { throw MapFault.overlap }
        }
        serial += 1
        let operation = MapOperation(serial: serial, handle: handle, generation: generation,
                                     offset: offset, bytes: resource.allocated, kind: .map)
        resource.offset = offset; resource.phase = .mapping; resource.pending = operation
        resources[handle] = resource; return operation
    }

    func beginUnmap(_ handle: UInt64) throws -> MapOperation {
        guard !stopped else { throw MapFault.stopped }
        guard var resource = resources[handle], let offset = resource.offset else { throw MapFault.missing }
        guard resource.gpu == nil, resource.phase == .mapped || resource.phase == .quarantine else { throw MapFault.state }
        guard pendingCount < maximumPending else { throw MapFault.backpressure }
        serial += 1
        let operation = MapOperation(serial: serial, handle: handle, generation: generation,
                                     offset: offset, bytes: resource.allocated, kind: .unmap)
        resource.phase = .unmapping; resource.pending = operation; resources[handle] = resource
        return operation
    }

    func beginGPU(_ handle: UInt64) throws -> GPUOperation {
        guard canAccess(handle, offset: 0, bytes: 1) else { throw MapFault.state }
        guard pendingCount < maximumPending else { throw MapFault.backpressure }
        serial += 1
        let operation = GPUOperation(serial: serial, handle: handle, generation: generation)
        resources[handle]!.gpu = operation
        return operation
    }

    // Called on the device queue for both completed commands and pre-submit failures.
    // Identity, not the guest ID, prevents late/duplicate callbacks settling a reused ID.
    func settleGPU(_ operation: GPUOperation, success: Bool) throws -> MapSettlement {
        guard var resource = resources[operation.handle], resource.gpu == operation else { throw MapFault.state }
        resource.gpu = nil; resources[operation.handle] = resource
        let live = !stopped && !resource.retired && operation.generation == generation
        if stopped || resource.retired && resource.phase == .idle { release(operation.handle) }
        return MapSettlement(replySuccess: live && success, cancelled: !live,
                             needsCleanup: !stopped && resource.retired && resource.offset != nil)
    }

    func settle(_ operation: MapOperation, success: Bool) throws -> MapSettlement {
        guard var resource = resources[operation.handle], resource.pending == operation else { throw MapFault.state }
        resource.pending = nil
        let live = !stopped && !resource.retired && operation.generation == generation
        if operation.kind == .map {
            resource.phase = success ? .mapped : .idle
            if !success { resource.offset = nil }
        } else {
            resource.phase = success ? .idle : .quarantine
            if success { resource.offset = nil }
        }
        resources[operation.handle] = resource
        if stopped || resource.retired && resource.phase == .idle { release(operation.handle) }
        return MapSettlement(replySuccess: live && success, cancelled: !live,
                             needsCleanup: !stopped && resource.retired && resource.offset != nil)
    }

    func retire(_ handle: UInt64) throws {
        guard var resource = resources[handle] else { throw MapFault.missing }
        if active[resource.id] == handle { active.removeValue(forKey: resource.id) }
        resource.retired = true; resources[handle] = resource
        if resource.phase == .idle { release(handle) }
    }
    func reset() {
        generation += 1; active.removeAll()
        for handle in Array(resources.keys) {
            resources[handle]!.retired = true
            if resources[handle]!.phase == .idle { release(handle) }
        }
    }
    func nextCleanup() throws -> MapOperation? {
        guard !stopped, pendingCount < maximumPending else { return nil }
        guard let resource = resources.values.sorted(by: { $0.handle < $1.handle }).first(where: {
            $0.retired && $0.gpu == nil && ($0.phase == .mapped || $0.phase == .quarantine)
        }) else { return nil }
        return try beginUnmap(resource.handle)
    }
    func confirmStopped() {
        stopped = true; generation += 1; active.removeAll()
        for handle in Array(resources.keys) {
            resources[handle]!.retired = true
            if resources[handle]!.pending == nil { release(handle) }
        }
    }
    private func release(_ handle: UInt64) {
        guard let resource = resources[handle], resource.pending == nil, resource.gpu == nil else { return }
        resources.removeValue(forKey: handle)
        if active[resource.id] == handle { active.removeValue(forKey: resource.id) }
    }
}

enum BlobContract {
    enum Decision: Equatable { case guestRAMOnly, requiresRenderer, invalid }
    // Contract classification only. No GPU blob/context capability is advertised.
    static func classify(memory: UInt32, flags: UInt32, blobID: UInt64, commandBytes: UInt32) -> Decision {
        guard flags & ~UInt32(7) == 0, flags & 6 == 0 else { return .invalid }
        switch memory {
        case 1: return blobID == 0 && commandBytes == 0 ? .guestRAMOnly : .invalid
        case 2, 3: return commandBytes % 4 == 0 ? .requiresRenderer : .invalid
        default: return .invalid
        }
    }
    static let advertisedGPUFeatures: UInt32 = 0
}

// FVPROV1 10558 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiNWMwZDEyNjQ1NDI4ZTIwYzA5NjA4YTc3MThmMDQ5ZjkxZDVhNDBiNWM4YzZmNmJhYTllNWJmMGU3YWFiNzIzZiIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2UvbmF0aXZlL2dyYXBoaWNzL3ZlbnVzL0xpZmV0aW1lLnN3aWZ0In0sInNpZ25hdHVyZXMiOlt7ImtleV9pZCI6Ijk5ZWE2M2VmY2NmZDBmZGJkNjhlMTZlZDhmMDNkMzM3ZjE1ZWMyZTRhNmEzZDY0ZTExZDcxNGVhMWU1NDI1MzMiLCJwdWJsaWNfa2V5X2hleCI6ImFkYjNlMTdjZDEyZjk1NmQwMDcwZTE2NjNmNTMxNTM3ZmNlZGY3MzA4ZDAxNjU4ZmVhNDU2ZmVlYThmN2ZiYzUiLCJzaWduYXR1cmVfaGV4IjoiYjNlMzhhNjBmMjE1M2NjYmFiMmIxNzY5NzBmYmJkOTkzOWE4NGQ2NTc5MWNjNzUyMDNlODY0NmFmODFhYzFmYTc1ODllM2RkYjY4NTMwOGQ0NWY5NDhlOWY0Y2VhMDRjMGUxOWVjNDgyZGNkOWQ4NTM2Nzk1ODM4ODFkYjJkMGMifV19XQ== FVPROV1-END
