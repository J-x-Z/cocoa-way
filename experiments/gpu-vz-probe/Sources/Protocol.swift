import Foundation

enum ProbeError: Error { case malformed, unsupported, bounds }

enum LabFeatures {
    static func valid(low: UInt32, high: UInt32) -> Bool {
        // VZ handles INDIRECT_DESC/EVENT_IDX/PACKED_RING transport mechanics.
        let transportLow: UInt32 = (1 << 28) | (1 << 29)
        let allowedHigh: UInt32 = (1 << 0) | (1 << 2) // VERSION_1, RING_PACKED
        return (low & ~transportLow) == 5 && (high & 1) == 1 && (high & ~allowedHigh) == 0
    }
}

struct Request {
    static let maximumBytes = 4096
    let data: Data
    let opcode: UInt16
    let sequence: UInt32
    let address: UInt64
    let memoryLength: UInt32

    init(_ data: Data) throws {
        guard data.count >= 32, data.count <= Self.maximumBytes else { throw ProbeError.bounds }
        func integer<T: FixedWidthInteger>(_ offset: Int, _: T.Type) -> T {
            data[offset..<(offset + MemoryLayout<T>.size)].enumerated().reduce(T.zero) {
                $0 | (T($1.element) << ($1.offset * 8))
            }
        }
        guard integer(0, UInt32.self) == 0x5a563047, integer(4, UInt16.self) == 1,
              integer(12, UInt32.self) == data.count - 32,
              integer(28, UInt32.self) == 0 else { throw ProbeError.malformed }
        opcode = integer(6, UInt16.self)
        guard (1...5).contains(opcode) else { throw ProbeError.unsupported }
        sequence = integer(8, UInt32.self)
        address = integer(16, UInt64.self)
        memoryLength = integer(24, UInt32.self)
        if opcode == 2 {
            guard data.count == 32, address != 0, memoryLength == 16,
                  address <= UInt64.max - UInt64(memoryLength) else { throw ProbeError.bounds }
        } else {
            guard address == 0, memoryLength == 0 else { throw ProbeError.malformed }
        }
        if opcode == 3 || opcode == 4 {
            guard data.count == 32 else { throw ProbeError.malformed }
        }
        self.data = data
    }
}

enum SharedBounds {
    static func valid(offset: UInt64, size: UInt64, regionSize: UInt64, page: UInt64) -> Bool {
        page > 0 && size > 0 && offset % page == 0 && size % page == 0 &&
            size <= regionSize && offset <= regionSize - size
    }
}
