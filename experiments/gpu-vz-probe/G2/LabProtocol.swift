import Foundation

// Private ID62 protocol, not standard GPU commands or feature negotiation.
struct LabRequest {
    enum Opcode: UInt32 { case map = 1, verify = 2, unmap = 3, retire = 4 }
    static let wireBytes = 32
    static let pageBytes = 16384
    static let apertureBytes: UInt64 = 65536
    let opcode: Opcode
    let id: UInt32
    let logical: Int
    let offset: UInt64
    let seed: UInt32

    init(_ data: Data, outputCapacity: Int) throws {
        guard data.count == Self.wireBytes, outputCapacity >= Self.wireBytes else { throw MapFault.bounds }
        let bytes = Array(data)
        func word(_ offset: Int) -> UInt32 {
            (0..<4).reduce(0) { $0 | UInt32(bytes[offset + $1]) << (8 * $1) }
        }
        guard word(0) == 0x324d5647, word(28) == 0,
              let opcode = Opcode(rawValue: word(4)), word(8) != 0 else { throw MapFault.bounds }
        self.opcode = opcode; id = word(8); logical = Int(word(12))
        offset = UInt64(word(16)) | UInt64(word(20)) << 32; seed = word(24)
        if opcode == .map || opcode == .verify {
            guard Self.validLogical(logical) else { throw MapFault.bounds }
        }
        if opcode == .map || opcode == .verify {
            guard offset % UInt64(Self.pageBytes) == 0,
                  offset <= Self.apertureBytes - UInt64(Self.pageBytes) else { throw MapFault.bounds }
        }
        // Unmap/retire address and size fields are unused; the ledger owns them.
    }

    static func validLogical(_ logical: Int) -> Bool {
        logical > 0 && logical <= pageBytes && logical % 4096 == 0
    }
}

enum LabPattern {
    private static func byte(_ index: Int, _ seed: UInt32) -> UInt8 {
        UInt8(truncatingIfNeeded: (UInt64(index) * 13 + UInt64(seed) * 29) ^ (UInt64(index) >> 7))
    }
    private static func validate(_ buffer: UnsafeMutableRawBufferPointer, _ logical: Int, _ offset: Int) throws {
        guard buffer.count == LabRequest.pageBytes, LabRequest.validLogical(logical),
              offset >= 0, offset % 4096 == 0, offset <= buffer.count - logical else { throw MapFault.bounds }
    }
    static func initialize(_ buffer: UnsafeMutableRawBufferPointer, logical: Int, seed: UInt32, offset: Int = 0) throws {
        try validate(buffer, logical, offset)
        for index in buffer.indices {
            buffer[index] = index >= offset && index - offset < logical ? byte(index - offset, seed) : 0
        }
    }
    static func verify(_ buffer: UnsafeMutableRawBufferPointer, logical: Int, seed: UInt32, offset: Int = 0) throws {
        try validate(buffer, logical, offset)
        // Validate the entire page before changing it, including isolated padding.
        for index in buffer.indices {
            let expected = index >= offset && index - offset < logical ? byte(index - offset, seed) : 0
            guard buffer[index] == expected else { throw MapFault.state }
        }
    }
    static func verifyAndAdvance(_ buffer: UnsafeMutableRawBufferPointer, logical: Int, seed: UInt32) throws {
        try verify(buffer, logical: logical, seed: seed)
        // Match the guest's unsigned u32 arithmetic, including UINT32_MAX.
        let nextSeed = seed &+ 1
        for index in 0..<logical { buffer[index] = byte(index, nextSeed) }
    }
}
