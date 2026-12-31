import Foundation

// Standard wire resource operations for already-bound provider contexts only.
// No capset/CTX_CREATE/stream parser or feature advertisement is supplied here.
final class StandardBlobResources {
    private struct Resource {
        let context: OwnedBlobContext
        let lease: BlobExportLease
    }
    private let ledger: MappingLedger
    private let addressSpace: BlobAddressSpace
    private var contexts: [UInt32: OwnedBlobContext] = [:]
    private var resources: [UInt64: Resource] = [:]
    private var providerUses: [UInt64: GPUOperation] = [:]
    var allocatedBytes: UInt64 { ledger.allocatedBytes }
    var resourceCount: Int { ledger.residentCount }
    var pendingCount: Int { ledger.pendingCount }
    var generation: UInt64 { ledger.generation }
    var stopped: Bool { ledger.stopped }

    init(addressSpace: BlobAddressSpace, maximumBytes: UInt64 = 1024 * 1024, maximumResources: Int = 16) throws {
        guard addressSpace.cached else { throw GPUCode.invalidParameter }
        self.addressSpace = addressSpace
        ledger = try MappingLedger(hostPage: addressSpace.granule, guestPage: addressSpace.granule,
                                   aperture: addressSpace.aperture, maximumBytes: maximumBytes,
                                   maximumResources: maximumResources, maximumPending: 4)
    }
    func bind(context: OwnedBlobContext, id: UInt32) throws {
        guard !stopped, context.live else { throw GPUCode.invalidContext }
        guard id != 0, contexts[id] == nil, contexts.count < 8,
              context.granule == Int(addressSpace.granule),
              !contexts.values.contains(where: { $0 === context }) else { throw GPUCode.invalidParameter }
        contexts[id] = context
    }
    func retireContext(id: UInt32, preserveResources: Bool = false) throws {
        guard let context = contexts.removeValue(forKey: id) else { throw GPUCode.invalidContext }
        context.retire()
        // Standard DRM GEM resources outlive their creating file/context. Only
        // the explicit Venus path preserves their global UNMAP/UNREF namespace.
        if !preserveResources {
            for (handle, resource) in resources where resource.context === context { try ledger.retire(handle) }
        }
        reap(); cleanup()
    }
    func owns(_ id: UInt32) -> Bool { (try? ledger.handle(id: id)) != nil }
    func reset() {
        for context in contexts.values { context.retire() }
        contexts.removeAll(); ledger.reset(); reap(); cleanup()
    }
    func confirmStopped() {
        for context in contexts.values { context.retire() }
        contexts.removeAll(); ledger.confirmStopped(); reap()
    }
    func beginProviderUse(id: UInt32) throws -> GPUOperation {
        let operation = try ledger.beginGPU(ledger.handle(id: id))
        providerUses[operation.serial] = operation; return operation
    }
    func withProviderBytes<T>(_ operation: GPUOperation, _ body: (UnsafeMutableRawBufferPointer) throws -> T) throws -> T {
        try withProviderBacking(operation) { try body($0.bytes) }
    }
    func withProviderBacking<T>(_ operation: GPUOperation, _ body: (OwnedBlobBacking) throws -> T) throws -> T {
        guard !stopped, operation.generation == generation, providerUses[operation.serial] == operation,
              let resource = resources[operation.handle], resource.context.live else { throw MapFault.state }
        return try body(resource.lease.backing)
    }
    func finishProviderUse(_ operation: GPUOperation, success: Bool) throws -> MapSettlement {
        let result = try ledger.settleGPU(operation, success: success)
        providerUses.removeValue(forKey: operation.serial)
        reap(); cleanup(); return result
    }
    private func reap() {
        for handle in Array(resources.keys) where !ledger.handles.contains(handle) { resources.removeValue(forKey: handle) }
    }
    func retryCleanup() { cleanup() }
    private func cleanup() {
        do {
            guard let operation = try ledger.nextCleanup() else { return }
            var retained = resources[operation.handle]?.lease
            var delivered = false
            addressSpace.unmap(offset: operation.offset, bytes: operation.bytes) { [self] success in
                guard !delivered else { return }; delivered = true
                let lease = retained; defer { retained = nil }
                withExtendedLifetime(lease) {
                    guard (try? ledger.settle(operation, success: success)) != nil else { return }
                    reap()
                    if success { cleanup() }
                }
            }
        } catch { return }
    }
    static func response(_ request: Data, code: GPUCode, payload: Data = Data(), capacity: Int = Int.max) -> GPUCompletion {
        let command = request.count >= 4 ? GPUWire.u32(request, 0) : 0
        guard capacity >= 24 + payload.count else {
            return GPUCompletion(code: code, response: Data(), command: command, fenced: false)
        }
        let flags = request.count >= 24 ? GPUWire.u32(request, 4) & 1 : 0
        let fence = flags != 0 ? GPUWire.u64(request, 8) : 0
        var response = GPUWire.header(code.rawValue, flags: flags, fence: fence)
        if request.count >= 24 { response.replaceSubrange(16..<20, with: request[16..<20]) }
        response.append(payload)
        return GPUCompletion(code: code, response: response, command: command, fenced: flags != 0)
    }
    // nil cancels delivery to an old queue generation. It is never a success ACK.
    func process(_ request: Data, outputCapacity: Int, resourceIDAvailable: (UInt32) -> Bool,
                 completion: @escaping (GPUCompletion?) -> Void) {
        func finish(_ code: GPUCode, payload: Data = Data()) {
            completion(Self.response(request, code: code, payload: payload, capacity: outputCapacity))
        }
        do {
            guard !stopped else { throw GPUCode.invalidContext }
            guard request.count >= 24, request.count <= GPUWire.maximumRequest,
                  outputCapacity >= 24, GPUWire.u32(request, 4) & ~UInt32(1) == 0,
                  GPUWire.u32(request, 20) == 0 else { throw GPUCode.invalidParameter }
            let command = GPUWire.u32(request, 0), contextID = GPUWire.u32(request, 16)
            switch command {
            case 0x10c: // RESOURCE_CREATE_BLOB: reference an existing context-local provider export.
                guard request.count == 56 else { throw GPUCode.invalidParameter }
                guard let context = contexts[contextID], context.live else { throw GPUCode.invalidContext }
                let id = GPUWire.u32(request, 24), bytes = GPUWire.u64(request, 48)
                guard id != 0, !owns(id), resourceIDAvailable(id) else { throw GPUCode.invalidResource }
                guard GPUWire.u32(request, 28) == 2, GPUWire.u32(request, 32) == 1,
                      GPUWire.u32(request, 36) == 0, bytes > 0, bytes % addressSpace.granule == 0
                else { throw GPUCode.invalidParameter }
                let lease = try context.claim(blobID: GPUWire.u64(request, 40), size: bytes, resourceID: id)
                let handle = try ledger.create(id: id, bytes: bytes)
                resources[handle] = Resource(context: context, lease: lease)
                finish(.ok)
            case 0x208, 0x209, 0x102: // MAP_BLOB, UNMAP_BLOB, RESOURCE_UNREF use device-global resource IDs.
                guard contextID == 0 else { throw GPUCode.invalidContext }
                guard request.count == (command == 0x208 ? 40 : 32), GPUWire.u32(request, 28) == 0
                else { throw GPUCode.invalidParameter }
                let handle: UInt64
                do { handle = try ledger.handle(id: GPUWire.u32(request, 24)) }
                catch { throw GPUCode.invalidResource }
                if command == 0x102 { try ledger.retire(handle); reap(); cleanup(); finish(.ok); return }
                guard outputCapacity >= (command == 0x208 ? 32 : 24) else { throw GPUCode.invalidParameter }
                var retained = resources[handle]?.lease
                guard retained != nil else { throw GPUCode.invalidResource }
                let operation = try command == 0x208
                    ? ledger.beginMap(handle, offset: GPUWire.u64(request, 32)) : ledger.beginUnmap(handle)
                var delivered = false
                let callback: (Bool) -> Void = { [self] success in
                    guard !delivered else { return }; delivered = true
                    let lease = retained; defer { retained = nil }
                    withExtendedLifetime(lease) {
                        guard let result = try? ledger.settle(operation, success: success) else { return }
                        reap()
                        if result.cancelled {
                            if stopped || operation.generation != ledger.generation { completion(nil) }
                            else { finish(.invalidResource) }
                        } else if !result.replySuccess { finish(.unspecified) }
                        else if operation.kind == .map {
                            var payload = Data(); GPUWire.append(UInt32(1), to: &payload); GPUWire.append(UInt32(0), to: &payload)
                            finish(.mapInfo, payload: payload)
                        } else { finish(.ok) }
                        cleanup()
                    }
                }
                if command == 0x208 {
                    guard let backing = resources[handle]?.lease.backing else { throw GPUCode.invalidResource }
                    addressSpace.map(backing, offset: operation.offset, completion: callback)
                } else { addressSpace.unmap(offset: operation.offset, bytes: operation.bytes, completion: callback) }
            default: throw GPUCode.unspecified
            }
        } catch let error as GPUCode { finish(error) }
        catch let error as MapFault {
            switch error { case .quota: finish(.outOfMemory); case .missing: finish(.invalidResource)
            default: finish(.invalidParameter) }
        } catch { finish(.unspecified) }
    }
}

// G2 ID16 dispatch: existing 2D behavior by default; an explicitly supplied
// provider boundary can consume standard resource commands, never private ID62.
final class ID16Core {
    private let baseline = GPUCore()
    private let blobs: StandardBlobResources?
    private var twoDIDs: Set<UInt32> = []
    private var stopped = false
    init(blobs: StandardBlobResources? = nil) { self.blobs = blobs }
    var asynchronousResources: Bool { blobs != nil }
    var allocatedBytes: UInt64 { UInt64(baseline.allocatedBytes) + (blobs?.allocatedBytes ?? 0) }
    var pendingCount: Int { blobs?.pendingCount ?? 0 }
    func reset() { baseline.reset(); twoDIDs.removeAll(); blobs?.reset() }
    func confirmStopped() { stopped = true; baseline.reset(); twoDIDs.removeAll(); blobs?.confirmStopped() }
    func process(_ request: Data, queue: Int, outputCapacity: Int,
                 readMemory: (UInt64, Int) throws -> Data, completion: @escaping (GPUCompletion?) -> Void) {
        guard !stopped else { completion(nil); return }
        let command = request.count >= 4 ? GPUWire.u32(request, 0) : 0
        if let blobs, queue == 0 {
            let id = request.count >= 28 ? GPUWire.u32(request, 24) : 0
            if [UInt32(0x10c), 0x208, 0x209].contains(command) || command == 0x102 && blobs.owns(id) {
                blobs.process(request, outputCapacity: outputCapacity, resourceIDAvailable: { !self.twoDIDs.contains($0) }, completion: completion)
                return
            }
            if command == 0x101, blobs.owns(id) {
                completion(StandardBlobResources.response(request, code: .invalidResource, capacity: outputCapacity)); return
            }
        }
        let result = baseline.process(request, queue: queue, outputCapacity: outputCapacity, readMemory: readMemory)
        if result.code == .ok, request.count >= 28 {
            if command == 0x101 { twoDIDs.insert(GPUWire.u32(request, 24)) }
            if command == 0x102 { twoDIDs.remove(GPUWire.u32(request, 24)) }
        }
        completion(result)
    }
}
