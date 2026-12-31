import Foundation

enum TestFailure: Error { case check(String) }

@main struct CoreTests {
    static var checks = 0
    static func check(_ value: @autoclosure () -> Bool, _ label: String) throws {
        guard value() else { throw TestFailure.check(label) }
        checks += 1
    }
    static func rejects(_ action: () throws -> Void) -> Bool {
        do { try action(); return false } catch { return true }
    }
    static func command(_ type: UInt32, _ words: [UInt32] = [], fence: UInt64 = 0) -> Data {
        var data = GPUWire.header(type, flags: fence == 0 ? 0 : 1, fence: fence)
        for word in words { GPUWire.append(word, to: &data) }
        return data
    }
    static func send(_ core: GPUCore, _ request: Data, queue: Int = 0, capacity: Int = 408,
                     memory: (UInt64, Int) throws -> Data = { _, _ in throw GPUCode.invalidParameter },
                     flush: (GPUSnapshot) throws -> Void = { _ in }) -> GPUCompletion {
        core.process(request, queue: queue, outputCapacity: capacity, readMemory: memory, flush: flush)
    }
    static func attach(_ id: UInt32, _ entries: [(UInt64, UInt32)]) -> Data {
        var data = command(0x106, [id, UInt32(entries.count)])
        for (address, count) in entries {
            GPUWire.append(address, to: &data); GPUWire.append(count, to: &data)
            GPUWire.append(UInt32(0), to: &data)
        }
        return data
    }
    static func transfer(_ id: UInt32, rect: [UInt32], offset: UInt64, fence: UInt64 = 0) -> Data {
        var data = command(0x105, rect, fence: fence)
        GPUWire.append(offset, to: &data); GPUWire.append(id, to: &data)
        GPUWire.append(UInt32(0), to: &data)
        return data
    }
    static func main() throws {
        let root = G1Paths.root
        let build = root.appendingPathComponent(".build")
        let evidence = root.appendingPathComponent("evidence")
        for (path, base, expected) in [
            (build.appendingPathComponent("root.ext4"), build, true),
            (root.appendingPathComponent(".build-evil/root.ext4"), build, false),
            (evidence.appendingPathComponent("run1/scanout.raw"), evidence, true),
            (root.appendingPathComponent("evidence-evil/run1"), evidence, false),
            (evidence, evidence, false),
            (root.appendingPathComponent("evidence/../.build/root.ext4"), evidence, false),
            (root.deletingLastPathComponent().appendingPathComponent("G1-evil/evidence/run1"), evidence, false)
        ] { try check(G1Paths.contains(path, in: base) == expected, "component containment \(path.path)") }
        let scratch = build.appendingPathComponent("path-tests-\(UUID().uuidString)", isDirectory: true)
        let files = FileManager.default
        try files.createDirectory(at: scratch, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
        defer { try? files.removeItem(at: scratch) }
        let output = scratch.appendingPathComponent("output")
        try G1Paths.write(Data([1]), to: output, in: scratch)
        try G1Paths.existing(output, directory: false, privateMode: true)
        let saved = try Data(contentsOf: output)
        try check(saved == Data([1]), "safe private output")
        try files.setAttributes([.posixPermissions: 0o666], ofItemAtPath: output.path)
        try check(rejects { try G1Paths.write(Data([2]), to: output, in: scratch) }, "reject writable output")
        try files.setAttributes([.posixPermissions: 0o600], ofItemAtPath: output.path)
        let link = scratch.appendingPathComponent("link")
        try files.createSymbolicLink(at: link, withDestinationURL: output)
        try check(rejects { _ = try G1Paths.canonical(link) }, "reject symlink output")
        try check(rejects { try G1Paths.write(Data([2]), to: link, in: scratch) }, "never follow output symlink")
        try files.removeItem(at: link)
        try files.linkItem(at: output, to: link)
        try check(rejects { try G1Paths.existing(output, directory: false) }, "reject hard-linked output/lock")
        try check(rejects { try G1Paths.existing(scratch, directory: false) }, "reject directory as lock/output")
        try check(GPUFeatures.valid(low: 0x30000000, high: 5), "public VZ transport features")
        try check(GPUFeatures.valid(low: 0, high: 1), "minimal VERSION_1")
        for bit in 0..<28 {
            try check(!GPUFeatures.valid(low: 1 << bit, high: 1), "no GPU/unknown feature \(bit)")
        }
        try check(!GPUFeatures.valid(low: 0, high: 0), "VERSION_1 required")
        try check(!GPUFeatures.valid(low: 0, high: 3), "unoffered high feature")
        let core = GPUCore()
        let display = send(core, command(0x100, fence: 0x1122334455667788))
        try check(display.code == .displayInfo && display.response.count == 408, "display layout")
        try check(GPUWire.u32(display.response, 4) == 1 && GPUWire.u64(display.response, 8) == 0x1122334455667788, "64-bit fence echo")
        try check(GPUWire.u32(display.response, 32) == 1024 && GPUWire.u32(display.response, 36) == 768, "preferred mode")
        try check(GPUWire.u32(display.response, 40) == 1 && display.response.suffix(15 * 24).allSatisfy { $0 == 0 }, "single scanout")
        try check(send(core, command(0x100), capacity: 24).code == .invalidParameter, "short display output")
        try check(send(core, command(0x101, [1, 2, 2, 2]), capacity: 0).response.isEmpty && core.resourceCount == 0, "no mutation without response space")
        try check(send(core, command(0x101, [1, 2, 2, 2])).code == .ok, "create")
        try check(core.allocatedBytes == 16 && core.resourceCount == 1, "resource accounting")
        try check(send(core, command(0x101, [1, 2, 2, 2])).code == .invalidResource, "duplicate resource")
        try check(send(core, attach(1, [(0x1000, 5), (0x2000, 11)])).code == .ok, "scatter backing")
        try check(core.backingBytes == 16, "backing accounting")
        let pixels = Data((0..<16).map(UInt8.init))
        let memory: (UInt64, Int) throws -> Data = { address, count in
            let offset: Int
            if address >= 0x1000 && address < 0x1005 { offset = Int(address - 0x1000) }
            else if address >= 0x2000 && address < 0x200b { offset = 5 + Int(address - 0x2000) }
            else { throw GPUCode.invalidParameter }
            guard offset + count <= pixels.count else { throw GPUCode.invalidParameter }
            return pixels.subdata(in: offset..<(offset + count))
        }
        var readCalls = 0
        let complete = send(core, transfer(1, rect: [0, 0, 2, 2], offset: 0, fence: 42), memory: {
            readCalls += 1; return try memory($0, $1)
        })
        try check(complete.code == .ok && complete.fenced && readCalls == 3, "scatter copy settles before fence")
        try check(send(core, command(0x103, [0, 0, 2, 2, 0, 1])).code == .ok, "scanout")
        var snapshot = Data()
        let flushed = send(core, command(0x104, [0, 0, 2, 2, 1, 0], fence: 43), flush: { snapshot = $0.bytes })
        try check(flushed.code == .ok && snapshot == pixels && GPUWire.u64(flushed.response, 8) == 43, "flush committed before fenced response")
        let failedFlush = send(core, command(0x104, [0, 0, 2, 2, 1, 0], fence: 45), flush: { _ in throw GPUCode.outOfMemory })
        try check(failedFlush.code == .outOfMemory && failedFlush.fenced && GPUWire.u64(failedFlush.response, 8) == 45,
                  "failed sink is completed error, not successful fence")
        let failedRead = send(core, transfer(1, rect: [0, 0, 2, 2], offset: 0, fence: 44), memory: { address, count in
            if address >= 0x2000 { throw GPUCode.invalidParameter }
            return Data(repeating: 255, count: count)
        })
        try check(failedRead.code == .invalidParameter && failedRead.fenced, "failed DMA is an error fence, never success")
        _ = send(core, command(0x104, [0, 0, 2, 2, 1, 0]), flush: { snapshot = $0.bytes })
        try check(snapshot == pixels, "failed multi-entry DMA is atomic")
        try check(send(core, transfer(1, rect: [1, 1, 1, 1], offset: 12), memory: memory).code == .ok, "partial rect and source offset")
        try check(send(core, transfer(1, rect: [0, 0, 2, 2], offset: UInt64.max), memory: memory).code == .invalidParameter, "offset overflow")
        try check(send(core, command(0x103, [UInt32.max, 0, 2, 2, 0, 1])).code == .invalidParameter, "rectangle overflow")
        try check(send(core, command(0x103, [0, 0, 2, 2, 1, 1])).code == .invalidScanout, "invalid scanout")
        var called = false
        try check(send(core, command(0x104, [0, 0, 0, 0, 1, 0]), flush: { _ in called = true }).code == .ok && !called, "empty flush")
        try check(send(core, command(0x107, [1, 0])).code == .ok && core.backingBytes == 0, "detach releases quota")
        try check(send(core, transfer(1, rect: [0, 0, 2, 2], offset: 0), memory: memory).code == .invalidParameter, "detached transfer refused")
        try check(send(core, command(0x102, [1, 0])).code == .ok && core.scanout == nil && core.allocatedBytes == 0, "unref clears scanout and quota")
        try check(send(core, command(0x102, [1, 0])).code == .invalidResource, "unref stale resource")

        var limits = GPULimits(); limits.resources = 1; limits.totalBytes = 16; limits.resourceBytes = 16
        let small = GPUCore(limits: limits)
        try check(send(small, command(0x101, [1, 2, 2, 2])).code == .ok, "quota boundary")
        try check(send(small, command(0x101, [2, 2, 1, 1])).code == .outOfMemory, "resource quota")
        try check(send(small, attach(1, [(UInt64.max - 3, 16)])).code == .invalidParameter, "GPA overflow")
        try check(send(small, attach(1, [(4096, 0)])).code == .invalidParameter, "zero segment")
        try check(send(small, attach(1, [(4096, 12), (4100, 12)])).code == .invalidParameter, "overlapping backing")
        try check(send(small, command(0x106, [1, UInt32.max])).code == .invalidParameter, "entry count overflow")
        try check(send(small, command(0x101, [2, 2, UInt32.max, UInt32.max])).code == .invalidParameter, "dimensions overflow")
        small.reset()
        try check(small.resourceCount == 0 && small.backingBytes == 0 && small.generation == 1, "reset clears state")
        try check(send(small, command(0x101, [1, 2, 2, 2])).code == .ok, "reinitialize after reset")

        try check(send(core, command(0x101, [3, 1, 64, 64])).code == .ok, "cursor resource")
        try check(send(core, command(0x300, [0, 10, 20, 0, 3, 1, 2, 0]), queue: 1, capacity: 0).code == .ok, "Linux cursor zero-response descriptors")
        try check(core.cursor == GPUCore.Cursor(resource: 3, x: 10, y: 20, hotX: 1, hotY: 2), "cursor state")
        try check(send(core, command(0x301, [0, 30, 40, 0, 0, 0, 0, 0]), queue: 1).code == .ok && core.cursor?.x == 30, "cursor move")
        try check(send(core, command(0x300, [0, 0, 0, 0, 3, 64, 0, 0]), queue: 1).code == .invalidParameter, "cursor hotspot bound")
        try check(send(core, command(0x300, [0, 0, 0, 0, 0, 0, 0, 0]), queue: 1).code == .ok && core.cursor == nil, "cursor hide")
        try check(send(core, command(0x101, [4, 2, 2, 2]), queue: 1).code != .ok && core.resourceCount == 1, "queue separation")
        for type: UInt32 in [0x108, 0x109, 0x10a, 0x10c, 0x200, 0x205, 0x207, 0xffff] {
            try check(send(core, command(type)).code == .unspecified, "no unadvertised 3D/blob/capset \(type)")
        }
        var badHeader = command(0x100); badHeader[4] = 2
        try check(send(core, badHeader).code == .invalidParameter, "unnegotiated ring timeline rejected")
        badHeader = command(0x100); badHeader[16] = 1
        try check(send(core, badHeader).code == .invalidContext, "nonzero context rejected")
        badHeader = command(0x100); badHeader[23] = 1
        try check(send(core, badHeader).code == .invalidParameter, "header padding")
        try check(send(core, Data(count: GPUWire.maximumRequest + 1)).response.isEmpty, "oversized request")
        var random: UInt64 = 0x8f326ac91
        for index in 0..<5000 {
            random = random &* 6364136223846793005 &+ 1
            let size = Int(random % 192)
            let request = Data((0..<size).map { _ -> UInt8 in
                random = random &* 6364136223846793005 &+ 1; return UInt8(truncatingIfNeeded: random >> 32)
            })
            let result = send(small, request, queue: index % 3, capacity: index % 420)
            try check(result.response.count <= GPUWire.displayBytes && small.allocatedBytes <= 16, "malformed vector \(index)")
        }
        core.reset()
        try check(core.resourceCount == 0 && core.cursor == nil && core.scanout == nil && core.allocatedBytes == 0, "final reset")
        print("G1_CORE_TESTS_PASS checks=\(checks) malformed_vectors=5000 hardware_vulkan=false")
    }
}
