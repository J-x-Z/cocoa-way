import Foundation
import Metal
import CryptoKit
import Darwin

private func require(_ value: Bool, _ reason: String) throws {
    if !value { throw MetalLabFault.completion(reason) }
}
private func emit(_ event: String, _ fields: [String: Any]) {
    var fields = fields; fields["event"] = event
    let data = try! JSONSerialization.data(withJSONObject: fields, options: [.sortedKeys])
    FileHandle.standardOutput.write(data + Data([10]))
}
private func waitUntil(_ reason: String, _ condition: () -> Bool) throws {
    let deadline = DispatchTime.now() + 3
    while !condition(), DispatchTime.now() < deadline { usleep(1000) }
    try require(condition(), reason)
}
private func wait(_ semaphore: DispatchSemaphore) throws {
    try require(semaphore.wait(timeout: .now() + 3) == .success, "callback deadline")
}
private func checkBytes(_ evidence: [String: Any]) throws {
    let logical = evidence["logical"] as! Int, seed = evidence["next_seed"] as! UInt32
    var bytes = [UInt8](repeating: 0, count: 16384)
    for index in 0..<logical {
        bytes[index] = UInt8(truncatingIfNeeded: (UInt64(index) * 13 + UInt64(seed) * 29) ^ (UInt64(index) >> 7))
    }
    let expected = SHA256.hash(data: Data(bytes)).map { String(format: "%02x", $0) }.joined()
    try require(evidence["status"] as? UInt == 4 && evidence["page_sha256"] as? String == expected,
                "real completed GPU output, independently reconstructed")
}

// The ledger, as in SharedLab, is serialized. Only the provider sees parallel producers.
private final class OwnedLab {
    let ledger = try! MappingLedger(maximumPending: 1)
    var pages: [UInt64: LabPage] = [:]
    func map(_ provider: MetalLabProvider, id: UInt32 = 62, seed: UInt32, existing: UInt64? = nil) throws -> UInt64 {
        let handle: UInt64
        if let existing { handle = existing } else { handle = try ledger.create(id: id, bytes: 4096) }
        pages[handle] = try LabPage(metal: provider)
        try LabPattern.initialize(pages[handle]!.bytes, logical: 4096, seed: seed)
        // No VZ API is invoked: only the production ledger's successful-map transition.
        _ = try ledger.settle(ledger.beginMap(handle, offset: 0), success: true)
        return handle
    }
    func reap() { pages = pages.filter { ledger.handles.contains($0.key) } }
}

private final class RejectCounts {
    private let lock = NSLock()
    private var rejected = 0, unexpected = 0
    func add(rejected: Bool) {
        lock.lock(); defer { lock.unlock() }
        if rejected { self.rejected += 1 } else { unexpected += 1 }
    }
    var valid: Bool {
        lock.lock(); defer { lock.unlock() }
        return rejected == 2 && unexpected == 0
    }
}
private func raceProducers(_ provider: MetalLabProvider, page: LabPage, delivery: DispatchQueue) throws {
    let counts = RejectCounts(), group = DispatchGroup()
    let workers = DispatchQueue(label: "g2.metal.two-producers", attributes: .concurrent)
    let before = provider.submissions
    for _ in 0..<2 {
        workers.async(group: group) {
            do {
                try provider.advance(page, logical: 4096, seed: 17, callbackQueue: delivery) { _ in }
                counts.add(rejected: false)
            } catch MetalLabFault.backpressure { counts.add(rejected: true) }
            catch { counts.add(rejected: false) }
        }
    }
    try require(group.wait(timeout: .now() + 2) == .success && counts.valid,
                "both concurrent producers reject, without callback/deadlock")
    try require(provider.activity["pending"] == 1 && provider.submissions == before, "one bounded provider slot")
}

@main struct MetalLifecycleTests {
    static func main() {
        do { try run() }
        catch { emit("g2_metal_lifecycle_failed", ["error": String(describing: error)]); exit(1) }
    }
    static func drained(_ provider: MetalLabProvider, created: Int) throws {
        try waitUntil("exactly-once owned allocation cleanup") {
            provider.activity["pending"] == 0 && LabAllocationCounts.shared.snapshot["allocations"] == 0
        }
        try require(LabAllocationCounts.shared.snapshot == ["allocations": 0, "metal_buffers": 0, "munmap_failures": 0],
                    "no unmap failure or leaked/double-released buffer")
        try require(LabAllocationCounts.shared.totals == ["created": created, "released": created], "allocation release totals")
    }
    static func run() throws {
        let provider = try MetalLabProvider()
        emit("g2_metal_provider", provider.identity)
        // This case has no ledger/page owner after submission. Delivery itself must pin the mmap.
        try autoreleasepool { try deliveryOwnership(provider) }
        var created = 2
        try drained(provider, created: created)
        for action in ["reset", "stop", "retire"] {
            for phase in ["gpu-waiting", "delivery-queued"] {
                try autoreleasepool { try cancelled(provider, action: action, phase: phase) }
                created += action == "stop" ? 1 : 2
                try drained(provider, created: created)
            }
        }
        emit("g2_metal_lifecycle_pass", ["scenarios": 6, "submissions": provider.submissions,
            "provider": provider.activity, "cleanup": LabAllocationCounts.shared.snapshot,
            "totals": LabAllocationCounts.shared.totals, "g2_gate": "NOT_GO_PARTIAL", "vm_boot": false,
            "guest_vulkan": false, "vz_callbacks_executed": false])
    }
    static func deliveryOwnership(_ provider: MetalLabProvider) throws {
        let delivery = DispatchQueue(label: "g2.metal.delivery-ownership")
        delivery.suspend()
        var suspended = true
        guard let gate = provider.device.makeSharedEvent() else { throw MetalLabFault.command }
        defer { gate.signaledValue = 1; if suspended { delivery.resume() } }
        var page: LabPage? = try LabPage(metal: provider)
        let pointer = page!.pointer
        let contenderLab = OwnedLab()
        let contenderHandle = try contenderLab.map(provider, seed: 17)
        let contender = contenderLab.pages[contenderHandle]!
        try LabPattern.initialize(page!.bytes, logical: 4096, seed: .max)
        try LabPattern.initialize(contender.bytes, logical: 4096, seed: 17)
        let done = DispatchSemaphore(value: 0)
        var outcome: Result<[String: Any], Error>?
        try provider.advance(page!, logical: 4096, seed: .max, waitFor: gate, callbackQueue: delivery) { result in
            do {
                var evidence = try result.get()
                try checkBytes(evidence)
                try require(LabAllocationCounts.shared.snapshot["allocations"] == 2, "page retained inside callback")
                try LabPattern.verify(UnsafeMutableRawBufferPointer(start: pointer, count: 16384), logical: 4096, seed: 0)
                try raceProducers(provider, page: contender, delivery: delivery)
                evidence["concurrent_rejects"] = 6; evidence["callback_readback"] = true
                outcome = .success(evidence)
            } catch { outcome = .failure(error) }
            done.signal()
        }
        page = nil
        try raceProducers(provider, page: contender, delivery: delivery)
        let rejectedOperation = try contenderLab.ledger.beginGPU(contenderHandle)
        do {
            try provider.advance(contender, logical: 4096, seed: 17, callbackQueue: delivery) { _ in }
            throw MetalLabFault.command
        } catch MetalLabFault.backpressure {
            let settlement = try contenderLab.ledger.settleGPU(rejectedOperation, success: false)
            try require(!settlement.replySuccess && !settlement.cancelled && contenderLab.ledger.gpuPendingCount == 0
                && contenderLab.ledger.canAccess(contenderHandle, offset: 0, bytes: 4096), "pre-submit ticket rollback")
        }
        try require(gate.signaledValue == 0 && LabAllocationCounts.shared.snapshot["allocations"] == 2,
                    "owned page pinned while real GPU is gated")
        gate.signaledValue = 1
        try waitUntil("real completion before delivery") { provider.activity["gpu_completed"] == 1 }
        try raceProducers(provider, page: contender, delivery: delivery)
        try require(LabAllocationCounts.shared.snapshot["allocations"] == 2, "mmap pinned with delivery queued")
        delivery.resume(); suspended = false
        try wait(done); delivery.sync {}
        guard let outcome else { throw MetalLabFault.command }
        var evidence = try outcome.get(); evidence["pre_submit_rollback"] = true
        emit("g2_metal_delivery_ownership", evidence)
        contenderLab.ledger.confirmStopped(); contenderLab.reap()
    }
    static func cancelled(_ provider: MetalLabProvider, action: String, phase: String) throws {
        let lab = OwnedLab(), delivery = DispatchQueue(label: "g2.metal.cancelled-" + action)
        delivery.suspend()
        var suspended = true
        guard let gate = provider.device.makeSharedEvent() else { throw MetalLabFault.command }
        defer { gate.signaledValue = 1; if suspended { delivery.resume() } }
        let handle = try lab.map(provider, seed: .max)
        let operation = try lab.ledger.beginGPU(handle)
        let completedBefore = provider.activity["gpu_completed"]!
        let done = DispatchSemaphore(value: 0)
        var outcome: Result<[String: Any], Error>?
        try provider.advance(lab.pages[handle]!, logical: 4096, seed: .max, waitFor: gate, callbackQueue: delivery) { result in
            do {
                var evidence = try result.get()
                try checkBytes(evidence)
                let settlement = try lab.ledger.settleGPU(operation, success: true)
                try require(settlement.cancelled && !settlement.replySuccess, "no stale ACK after cancellation")
                evidence["cancelled"] = settlement.cancelled; evidence["reply_success"] = settlement.replySuccess
                evidence["old_handle"] = handle; evidence["old_generation"] = operation.generation
                evidence["current_generation"] = lab.ledger.generation
                evidence["resident_at_delivery"] = lab.ledger.residentCount
                outcome = .success(evidence)
            } catch { outcome = .failure(error) }
            done.signal()
        }
        if phase == "delivery-queued" {
            gate.signaledValue = 1
            try waitUntil("GPU finished before cancellation") { provider.activity["gpu_completed"] == completedBefore + 1 }
        }
        if action == "retire" { try lab.ledger.retire(handle) }
        else {
            lab.ledger.reset(); lab.ledger.reset()
            if action == "stop" { lab.ledger.confirmStopped() }
        }
        lab.reap()
        try require(lab.ledger.gpuPendingCount == 1 && lab.ledger.residentCount == 1 && lab.pages.count == 1,
                    "reset/stop pins resource until delivery")
        try require(try lab.ledger.nextCleanup() == nil, "no unmap while GPU ticket is live")
        do { _ = try lab.ledger.beginUnmap(handle); throw MetalLabFault.command }
        catch MapFault.stopped { try require(action == "stop", "only confirmed stop rejects as stopped") }
        catch MapFault.state { try require(action != "stop", "live ledger rejects GPU pin as state") }
        do { _ = try lab.ledger.beginGPU(handle); throw MetalLabFault.command } catch MapFault.state {}
        try require(provider.activity["pending"] == 1, "reset must not reopen provider slot")
        let beforeDelivery: [String: Any] = ["action": action, "phase": phase, "gpu_pending": lab.ledger.gpuPendingCount,
            "provider_pending": provider.activity["pending"]!, "resident": lab.ledger.residentCount,
            "gpu_completed_before_cancel": phase == "delivery-queued", "unmap_blocked": true]
        var replacement: UInt64?
        if action != "stop" {
            replacement = try lab.ledger.create(id: 62, bytes: 4096)
            do { _ = try lab.ledger.beginMap(replacement!, offset: 0); throw MetalLabFault.command }
            catch MapFault.backpressure {}
        }
        gate.signaledValue = 1; delivery.resume(); suspended = false
        try wait(done); delivery.sync {}
        guard let outcome else { throw MetalLabFault.command }
        var evidence = try outcome.get()
        evidence["reused_before_delivery"] = replacement != nil
        lab.reap()
        if action != "stop" {
            try require(try lab.ledger.handle(id: 62) == replacement, "late delivery preserves replacement ID")
            guard let cleanup = try lab.ledger.nextCleanup() else { throw MetalLabFault.command }
            // A failed unmap must keep the old allocation quarantined, even after GPU completion.
            _ = try lab.ledger.settle(cleanup, success: false); lab.reap()
            try require(lab.pages.count == 1 && lab.ledger.residentCount == 2, "failed cleanup pins backing")
            guard let retry = try lab.ledger.nextCleanup() else { throw MetalLabFault.command }
            _ = try lab.ledger.settle(retry, success: true); lab.reap()
            evidence["cleanup_retry"] = true
            let current = try lab.map(provider, seed: 17, existing: replacement)
            let currentOperation = try lab.ledger.beginGPU(current)
            guard let currentGate = provider.device.makeSharedEvent() else { throw MetalLabFault.command }
            defer { currentGate.signaledValue = 1 }
            let currentDone = DispatchSemaphore(value: 0)
            var currentOutcome: Result<[String: Any], Error>?
            try provider.advance(lab.pages[current]!, logical: 4096, seed: 17, waitFor: currentGate, callbackQueue: delivery) { result in
                do {
                    var record = try result.get(); try checkBytes(record)
                    let settlement = try lab.ledger.settleGPU(currentOperation, success: true)
                    try require(settlement.replySuccess && !settlement.cancelled, "only current generation ACKs")
                    record["old_handle"] = handle; record["current_handle"] = current
                    record["generation"] = currentOperation.generation; record["reply_success"] = settlement.replySuccess
                    record["duplicate_rejected"] = true; record["action"] = action; record["phase"] = phase
                    currentOutcome = .success(record)
                } catch { currentOutcome = .failure(error) }
                currentDone.signal()
            }
            do { _ = try lab.ledger.settleGPU(operation, success: true); throw MetalLabFault.command } catch MapFault.state {}
            try require(lab.ledger.gpuPendingCount == 1 && (try lab.ledger.handle(id: 62)) == current && current != handle
                && provider.activity["pending"] == 1, "duplicate cannot consume current real-GPU ticket")
            currentGate.signaledValue = 1
            try wait(currentDone); delivery.sync {}
            guard let currentOutcome else { throw MetalLabFault.command }
            emit("g2_metal_current_completion", try currentOutcome.get())
            lab.ledger.confirmStopped(); lab.reap()
        }
        do { _ = try lab.ledger.settleGPU(operation, success: true); throw MetalLabFault.command } catch MapFault.state {}
        try require(lab.pages.isEmpty && lab.ledger.residentCount == 0 && lab.ledger.pendingCount == 0,
                    "all ledger/page ownership drained")
        evidence.merge(beforeDelivery) { _, new in new }
        evidence["duplicate_rejected"] = true; evidence["pending_after"] = lab.ledger.pendingCount
        evidence["resident_after"] = lab.ledger.residentCount
        emit("g2_metal_cancelled_completion", evidence)
    }
}
