import Foundation
import Metal
import CryptoKit
import Darwin

private func emit(_ event: String, _ values: [String: Any] = [:]) {
    var values = values; values["event"] = event
    let data = try! JSONSerialization.data(withJSONObject: values, options: [.sortedKeys])
    FileHandle.standardOutput.write(data + Data([10]))
}
private func require(_ value: Bool, _ reason: String) throws {
    if !value { throw MetalLabFault.completion(reason) }
}
private func independentPage(logical: Int, seed: UInt32, offset: Int) -> [UInt8] {
    var bytes = [UInt8](repeating: 0, count: 16384)
    for index in 0..<logical {
        bytes[offset + index] = UInt8(truncatingIfNeeded: (UInt64(index) * 13 + UInt64(seed) * 29) ^ (UInt64(index) >> 7))
    }
    return bytes
}
private func digest(_ bytes: [UInt8]) -> String {
    SHA256.hash(data: Data(bytes)).map { String(format: "%02x", $0) }.joined()
}
private func drained() throws {
    let deadline = Date().addingTimeInterval(2)
    while LabAllocationCounts.shared.snapshot["allocations"] != 0 && Date() < deadline { usleep(1000) }
    try require(LabAllocationCounts.shared.snapshot == ["allocations": 0, "metal_buffers": 0, "munmap_failures": 0], "owned mmap/buffer cleanup")
}

@main struct MetalTests {
    static func main() {
        do { try run() }
        catch { emit("g2_metal_test_failed", ["error": String(describing: error)]); exit(1) }
    }
    static func run() throws {
        let callbacks = DispatchQueue(label: "g2.metal.host-test-completion")
        let provider = try MetalLabProvider()
        emit("g2_metal_provider", provider.identity)
        var cases = 0, rejects = 0
        try autoreleasepool {
            let page = try LabPage()
            try require(page.metalBuffer == nil, "CPU mode remains default")
            try LabPattern.initialize(page.bytes, logical: 4096, seed: .max)
            try LabPattern.verifyAndAdvance(page.bytes, logical: 4096, seed: .max)
            try require(Array(page.bytes) == independentPage(logical: 4096, seed: 0, offset: 0), "CPU wrap baseline")
        }
        try drained()
        for logical in [4096, 8192, 12288, 16384] {
            for offset in stride(from: 0, through: 16384 - logical, by: 4096) {
                for seed: UInt32 in [0, 17, .max] {
                    try autoreleasepool {
                        let page = try LabPage(metal: provider)
                        try require(page.metalBuffer?.contents() == page.pointer, "no-copy identity")
                        try LabPattern.initialize(page.bytes, logical: logical, seed: seed, offset: offset)
                        let semaphore = DispatchSemaphore(value: 0)
                        var outcome: Result<[String: Any], Error>?
                        try provider.advance(page, logical: logical, seed: seed, offset: offset, callbackQueue: callbacks) {
                            outcome = $0; semaphore.signal()
                        }
                        guard semaphore.wait(timeout: .now() + 5) == .success else {
                            throw MetalLabFault.completion("5-second GPU deadline; backing remains command-owned")
                        }
                        guard let outcome else { throw MetalLabFault.command }
                        var evidence = try outcome.get()
                        let expected = independentPage(logical: logical, seed: seed &+ 1, offset: offset)
                        try require(Array(page.bytes) == expected, "independent every-byte/prefix/padding readback")
                        try require(evidence["page_sha256"] as? String == digest(expected), "independent hash")
                        evidence["case"] = cases; cases += 1
                        emit("g2_metal_host_case", evidence)
                    }
                    try drained()
                }
            }
        }
        try autoreleasepool {
            let page = try LabPage(metal: provider)
            for (logical, offset) in [(0, 0), (4097, 0), (4096, -4096), (4096, 1),
                                      (8192, 12288), (4096, Int.max), (Int.max, 0)] {
                try LabPattern.initialize(page.bytes, logical: 4096, seed: 17)
                let before = Array(page.bytes), submitted = provider.submissions
                do {
                    try provider.advance(page, logical: logical, seed: 17, offset: offset, callbackQueue: callbacks) { _ in }
                    throw MetalLabFault.completion("invalid range accepted")
                } catch MapFault.bounds { rejects += 1 }
                try require(provider.submissions == submitted && Array(page.bytes) == before, "range reject before mutation/submission")
            }
            // Prefix, payload and suffix corruption must reject without a partial GPU/CPU rewrite.
            for index in [0, 4096 + 19, 12288, 16383] {
                try LabPattern.initialize(page.bytes, logical: 8192, seed: 17, offset: 4096)
                page.bytes[index] ^= 1
                let before = Array(page.bytes), submitted = provider.submissions
                do {
                    try provider.advance(page, logical: 8192, seed: 17, offset: 4096, callbackQueue: callbacks) { _ in }
                    throw MetalLabFault.completion("corruption accepted")
                } catch MapFault.state { rejects += 1 }
                try require(provider.submissions == submitted && Array(page.bytes) == before, "corruption reject before mutation/submission")
            }
            emit("g2_metal_host_rejections", ["count": rejects, "submitted": provider.submissions, "unchanged": true])
        }
        try drained()
        // Gate a real GPU command, then drop the caller's page before allowing execution.
        try autoreleasepool {
            let delivery = DispatchQueue(label: "g2.metal.held-completion")
            delivery.suspend()
            var page: LabPage? = try LabPage(metal: provider)
            guard let gate = provider.device.makeSharedEvent() else { throw MetalLabFault.command }
            defer { gate.signaledValue = 1 }
            try LabPattern.initialize(page!.bytes, logical: 4096, seed: .max)
            let semaphore = DispatchSemaphore(value: 0)
            var outcome: Result<[String: Any], Error>?
            do {
                try provider.advance(page!, logical: 4096, seed: .max, waitFor: gate, callbackQueue: delivery) {
                    outcome = $0; semaphore.signal()
                }
                do {
                    try provider.advance(page!, logical: 4096, seed: .max, callbackQueue: delivery) { _ in }
                    throw MetalLabFault.completion("backpressure absent")
                } catch MetalLabFault.backpressure { rejects += 1 }
                page = nil
                try require(LabAllocationCounts.shared.snapshot["allocations"] == 1
                            && LabAllocationCounts.shared.snapshot["metal_buffers"] == 1, "in-flight backing pinned")
                emit("g2_metal_host_owner_drop", ["submitted": provider.submissions,
                    "gpu_waiting_on_event": gate.signaledValue == 0, "backing_pinned": true, "backpressure_rejected": true])
            } catch { gate.signaledValue = 1; delivery.resume(); throw error }
            gate.signaledValue = 1
            delivery.resume()
            guard semaphore.wait(timeout: .now() + 5) == .success, let outcome else {
                throw MetalLabFault.completion("ownership completion deadline")
            }
            var evidence = try outcome.get()
            try require(evidence["page_sha256"] as? String == digest(independentPage(logical: 4096, seed: 0, offset: 0)), "owner-drop result")
            evidence["owner_dropped"] = true
            emit("g2_metal_host_retained_completion", evidence)
        }
        try drained()
        emit("g2_metal_host_pass", ["cases": cases, "rejections": rejects, "submissions": provider.submissions,
            "cleanup": LabAllocationCounts.shared.snapshot, "g2_gate": "NOT_GO_PARTIAL", "guest_vulkan": false])
    }
}
