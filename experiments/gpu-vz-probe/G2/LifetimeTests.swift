enum TestFault: Error { case failed(String) }

@main struct LifetimeTests {
    static var checks = 0
    static func check(_ value: @autoclosure () -> Bool, _ label: String) throws {
        guard value() else { throw TestFault.failed(label) }; checks += 1
    }
    static func rejects(_ body: () throws -> Void) -> Bool { do { try body(); return false } catch { return true } }
    static func main() throws {
        try check(BlobContract.advertisedGPUFeatures == 0, "no premature features")
        try check(BlobContract.classify(memory: 1, flags: 1, blobID: 0, commandBytes: 0) == .guestRAMOnly, "guest-only is not host visible")
        for memory: UInt32 in [2, 3] {
            try check(BlobContract.classify(memory: memory, flags: 1, blobID: 5, commandBytes: 0) == .requiresRenderer, "host memory requires rendering context")
        }
        for flags: UInt32 in [2, 4, 8, UInt32.max] {
            try check(BlobContract.classify(memory: 1, flags: flags, blobID: 0, commandBytes: 0) == .invalid, "no unimplemented sharing")
        }
        try check(BlobContract.classify(memory: 1, flags: 1, blobID: 1, commandBytes: 0) == .invalid, "guest blob ID must be zero")
        let ledger = try MappingLedger(maximumPending: 1)
        let first = try ledger.create(id: 1, bytes: 4096)
        let dimensions = try ledger.dimensions(first)
        try check(dimensions.logical == 4096 && dimensions.allocated == 16384, "4 KiB object owns isolated 16 KiB host page")
        try check(rejects { _ = try ledger.beginMap(first, offset: 4096) }, "do not silently round guest offset down")
        let map = try ledger.beginMap(first, offset: 0)
        try check(!ledger.canAccess(first, offset: 0, bytes: 1), "no access/reply before map callback")
        let second = try ledger.create(id: 2, bytes: 8192)
        try check(rejects { _ = try ledger.beginMap(second, offset: 16384) }, "pending backpressure")
        try check(trySettle(ledger, map, true), "map reply only after callback")
        try check(ledger.canAccess(first, offset: 0, bytes: 4096) && !ledger.canAccess(first, offset: 4096, bytes: 1), "padding never a logical object")
        try check(rejects { _ = try ledger.beginMap(second, offset: 0) }, "pending/live intervals cannot overlap")
        let unmap = try ledger.beginUnmap(first)
        try check(!ledger.canAccess(first, offset: 0, bytes: 1), "block access while unmapping")
        try check(!trySettle(ledger, unmap, false), "failed unmap is not a successful fence")
        try check(ledger.allocatedBytes == 32768, "failed unmap retains backing")
        try check(rejects { _ = try ledger.beginMap(second, offset: 0) }, "failed unmap retains aperture reservation")
        _ = try ledger.settle(ledger.beginUnmap(first), success: true)
        try ledger.retire(first)
        try check(ledger.allocatedBytes == 16384, "release only after unmap")
        let pending = try ledger.beginMap(second, offset: 0)
        ledger.reset()
        try check(ledger.allocatedBytes == 16384, "reset retains in-flight mapping allocation")
        let stale = try ledger.settle(pending, success: true)
        try check(stale.cancelled && !stale.replySuccess && stale.needsCleanup, "late map cannot reply in new generation")
        let cleanup = try ledger.nextCleanup()!
        _ = try ledger.settle(cleanup, success: true)
        try check(ledger.residentCount == 0, "reset cleanup settles all resources")
        try check(rejects { _ = try ledger.settle(cleanup, success: true) }, "duplicate callback rejected")
        let reuse = try MappingLedger()
        let old = try reuse.create(id: 7, bytes: 4096)
        let late = try reuse.beginMap(old, offset: 0)
        reuse.reset()
        let fresh = try reuse.create(id: 7, bytes: 4096)
        try reuse.retire(old)
        let lookup = try reuse.handle(id: 7)
        try check(lookup == fresh, "retired old handle cannot erase reused guest ID")
        _ = try reuse.settle(late, success: true)
        _ = try reuse.settle(reuse.nextCleanup()!, success: true)
        try reuse.retire(fresh)
        try check(reuse.residentCount == 0, "reused ID cleanup")
        let closing = try MappingLedger()
        let closingResource = try closing.create(id: 1, bytes: 4096)
        _ = try closing.settle(closing.beginMap(closingResource, offset: 0), success: true)
        let closingUnmap = try closing.beginUnmap(closingResource)
        closing.confirmStopped()
        try check(closing.allocatedBytes == 16384, "stop retains pending unmap backing until callback")
        let closed = try closing.settle(closingUnmap, success: false)
        try check(closed.cancelled && closing.residentCount == 0, "stopped VM plus settled failed callback permits release")
        for page: UInt64 in [4096, 16384] {
            let geometry = try MappingLedger(hostPage: page, guestPage: page, aperture: 65536)
            let resource = try geometry.create(id: 1, bytes: page)
            let shape = try geometry.dimensions(resource)
            try check(shape.allocated == page, "equal host/guest granules \(page)")
            try check(rejects { _ = try geometry.beginMap(resource, offset: UInt64.max & ~(page - 1)) }, "aperture offset overflow")
        }

        for index in 0..<2000 {
            let state = try MappingLedger(maximumBytes: 65536)
            let resource = try state.create(id: 1, bytes: UInt64(index % 4 + 1) * 4096)
            let operation = try state.beginMap(resource, offset: UInt64(index % 4) * 16384)
            if index % 2 == 0 { state.reset() } else { state.confirmStopped() }
            try check(state.allocatedBytes == 16384, "in-flight backing pinned \(index)")
            _ = try state.settle(operation, success: index % 3 != 0)
            while let action = try state.nextCleanup() { _ = try state.settle(action, success: true) }
            state.confirmStopped()
            try check(state.residentCount == 0 && state.pendingCount == 0, "injected reset/stop/map failures leak no allocation \(index)")
            try check(rejects { _ = try state.create(id: 2, bytes: 4096) }, "closed epoch rejects new allocation \(index)")
        }
        let quota = try MappingLedger(maximumBytes: 16384)
        _ = try quota.create(id: 1, bytes: 4096)
        try check(rejects { _ = try quota.create(id: 2, bytes: 4096) }, "physical padding counts in quota")
        try check(rejects { _ = try quota.create(id: 3, bytes: UInt64.max) }, "round-up overflow")
        try check(rejects { _ = try quota.create(id: 4, bytes: 1) }, "guest granularity")
        // Multiple in-flight slots, all callback orders and failure combinations.
        // These are serial callback schedules, not real VZ/GPU concurrency.
        var schedules = 0
        for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
            for failures in 0..<8 {
                for stopAfter in 0...3 {
                    let state = try MappingLedger(maximumPending: 3)
                    let handles = try (1...3).map { try state.create(id: UInt32($0), bytes: 4096) }
                    let pending = try handles.enumerated().map { try state.beginMap($0.element, offset: UInt64($0.offset) * 16384) }
                    state.reset()
                    let reused = try state.create(id: 1, bytes: 4096)
                    for (index, slot) in order.enumerated() {
                        if index == stopAfter { state.confirmStopped() }
                        let result = try state.settle(pending[slot], success: failures & (1 << slot) == 0)
                        try check(result.cancelled && !result.replySuccess, "no old-epoch reply")
                        try check(state.pendingCount == 2 - index, "only the settled callback releases its pending token")
                        for remaining in order.dropFirst(index + 1) {
                            try check(state.handles.contains(handles[remaining]), "other in-flight allocations stay pinned")
                        }
                        if !state.stopped {
                            let current = try state.handle(id: 1)
                            try check(current == reused, "late callbacks cannot erase reused ID")
                        }
                    }
                    if !state.stopped {
                        while let operation = try state.nextCleanup() {
                            _ = try state.settle(operation, success: false)
                            try check(state.handles.contains(operation.handle), "failed cleanup remains pinned")
                            let retry = try state.beginUnmap(operation.handle)
                            _ = try state.settle(retry, success: true)
                        }
                        try state.retire(reused)
                        state.confirmStopped()
                    }
                    try check(state.residentCount == 0 && state.allocatedBytes == 0 && state.pendingCount == 0, "schedule fully reclaimed")
                    for operation in pending {
                        try check(rejects { _ = try state.settle(operation, success: true) }, "duplicate callback rejected after cleanup")
                    }
                    schedules += 1
                }
            }
        }
        print("G2_LIFETIME_TESTS_PASS checks=\(checks) injected_interleavings=2000 multi_pending_schedules=\(schedules) gate2_go=false")
    }
    static func trySettle(_ ledger: MappingLedger, _ operation: MapOperation, _ success: Bool) -> Bool {
        (try? ledger.settle(operation, success: success).replySuccess) ?? false
    }
}
