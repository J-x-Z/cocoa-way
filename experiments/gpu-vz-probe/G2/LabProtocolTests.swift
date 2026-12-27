import Foundation

@main struct LabProtocolTests {
    enum Failure: Error { case failed(String) }
    static var checks = 0
    static func check(_ value: @autoclosure () -> Bool, _ label: String) throws {
        guard value() else { throw Failure.failed(label) }; checks += 1
    }
    static func rejects(_ label: String, _ body: () throws -> Void) throws {
        do { try body() } catch is MapFault { checks += 1; return }
        throw Failure.failed(label)
    }
    static func put(_ value: UInt64, at offset: Int, bytes: Int = 4, in data: inout Data) {
        for index in 0..<bytes { data[offset + index] = UInt8(truncatingIfNeeded: value >> (index * 8)) }
    }
    static func packet(opcode: UInt32 = 1, logical: Int = 4096, offset: UInt64 = 0, seed: UInt32 = 17) -> Data {
        var data = Data(repeating: 0, count: 32)
        for (index, value): (Int, UInt64) in [(0, 0x324d5647), (4, UInt64(opcode)), (8, 1),
                                             (12, UInt64(logical)), (24, UInt64(seed))] {
            put(value, at: index, in: &data)
        }
        put(offset, at: 16, bytes: 8, in: &data)
        return data
    }
    // Independent low-byte arithmetic; do not reuse the implementation's helper.
    static func expected(_ index: Int, _ seed: UInt32) -> UInt8 {
        UInt8(((index * 13 + Int(seed % 256) * 29) % 256) ^ ((index / 128) % 256))
    }
    static func main() throws {
        let base = packet()
        for length in 0...64 where length != 32 {
            try rejects("wire length \(length)") { _ = try LabRequest(Data(repeating: 0, count: length), outputCapacity: 32) }
        }
        for capacity in [-1, 0, 1, 31] {
            try rejects("short reply") { _ = try LabRequest(base, outputCapacity: capacity) }
        }
        for capacity in [32, 33, Int.max] {
            let decoded = try LabRequest(base, outputCapacity: capacity)
            try check(decoded.id == 1 && decoded.logical == 4096 && decoded.seed == 17, "valid little-endian request")
        }
        // Reconstruct the existing Guest/g2_shared62.c workload, not a new VM run.
        for cycle in 0..<16 {
            let logical = (cycle % 4 + 1) * 4096, offset = UInt64(cycle % 4) * 16384
            for opcode: UInt32 in 1...4 {
                let decoded = try LabRequest(packet(opcode: opcode, logical: logical, offset: offset,
                                                   seed: UInt32(cycle * 7919 + 17)), outputCapacity: 32)
                try check(decoded.opcode.rawValue == opcode && decoded.logical == logical && decoded.offset == offset,
                          "legacy guest request preserved")
            }
        }
        for opcode: UInt32 in [1, 2] {
            for logical in [0, 1, 4095, 4097, 16385, Int(UInt32.max)] {
                try rejects("logical bounds") { _ = try LabRequest(packet(opcode: opcode, logical: logical), outputCapacity: 32) }
            }
        }
        for offset: UInt64 in [1, 4096, 65536, UInt64.max - 16383, UInt64.max] {
            try rejects("offset bounds/overflow") { _ = try LabRequest(packet(offset: offset), outputCapacity: 32) }
            try rejects("verify offset bounds/overflow") { _ = try LabRequest(packet(opcode: 2, offset: offset), outputCapacity: 32) }
        }
        // Unused unmap/retire metadata cannot become a guest-controlled pointer.
        for opcode: UInt32 in [3, 4] {
            _ = try LabRequest(packet(opcode: opcode, logical: Int(UInt32.max), offset: UInt64.max), outputCapacity: 32)
            checks += 1
        }
        var random: UInt64 = 0x123456789abcdef0
        for index in 0..<5000 {
            random = random &* 6364136223846793005 &+ 1
            var bad = base
            switch index % 6 {
            case 0: put(0, at: 0, in: &bad)
            case 1: put(5 + random % 100000, at: 4, in: &bad)
            case 2: put(0, at: 8, in: &bad)
            case 3: put((random & 0xffffffff) | 1, at: 12, in: &bad)
            case 4: put(random | 1, at: 16, bytes: 8, in: &bad)
            default: put(1 + random % 0xfffffffe, at: 28, in: &bad)
            }
            try rejects("malformed vector \(index)") { _ = try LabRequest(bad, outputCapacity: 32) }
        }
        let page = LabRequest.pageBytes
        for logical in [4096, 8192, 12288, 16384] {
            for seed: UInt32 in [0, 17, 255, 256, 0x7fffffff, 0xfffffffe, UInt32.max] {
                var storage = [UInt8](repeating: 0xa5, count: page + 32)
                try storage.withUnsafeMutableBytes { raw in
                    let buffer = UnsafeMutableRawBufferPointer(rebasing: raw[16..<(16 + page)])
                    try LabPattern.initialize(buffer, logical: logical, seed: seed)
                    try check(buffer.indices.allSatisfy { buffer[$0] == ($0 < logical ? expected($0, seed) : 0) }, "full initial page")
                    try LabPattern.verifyAndAdvance(buffer, logical: logical, seed: seed)
                    let next = UInt32(truncatingIfNeeded: UInt64(seed) + 1)
                    try check(buffer.indices.allSatisfy { buffer[$0] == ($0 < logical ? expected($0, next) : 0) }, "full advanced page including u32 wrap")
                    for position in Set([0, logical - 1, min(logical, page - 1), page - 1]) {
                        buffer[position] ^= 1
                        let before = Array(buffer)
                        try rejects("corrupt payload/padding") { try LabPattern.verifyAndAdvance(buffer, logical: logical, seed: next) }
                        try check(Array(buffer) == before, "failure does not partially rewrite page")
                        buffer[position] ^= 1
                    }
                }
                try check(storage.prefix(16).allSatisfy { $0 == 0xa5 } && storage.suffix(16).allSatisfy { $0 == 0xa5 }, "allocation guard bytes")
            }
        }
        for size in [0, 4096, 16383, 16384, 16385] {
            for logical in [0, 1, 4096, 16384, 16385, Int.max] where size != page || !LabRequest.validLogical(logical) {
                var bytes = [UInt8](repeating: 0xa5, count: size)
                try bytes.withUnsafeMutableBytes { buffer in
                    try rejects("invalid buffer initialization") { try LabPattern.initialize(buffer, logical: logical, seed: 0) }
                    try rejects("invalid buffer verification") { try LabPattern.verifyAndAdvance(buffer, logical: logical, seed: 0) }
                }
                try check(bytes.allSatisfy { $0 == 0xa5 }, "invalid geometry leaves buffer unchanged")
            }
        }
        try check(BlobContract.advertisedGPUFeatures == 0, "no GPU capability promotion")
        print("G2_LAB_PROTOCOL_TESTS_PASS checks=\(checks) malformed_vectors=5000 seed_max_wrap=true vm_boot=false gpu_dispatch=false gate2_go=false")
    }
}
