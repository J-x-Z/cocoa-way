import Foundation

enum GPUCode: UInt32, Error {
    case ok = 0x1100, displayInfo = 0x1101, capsetInfo = 0x1102, capset = 0x1103, mapInfo = 0x1106
    case unspecified = 0x1200, outOfMemory = 0x1201, invalidScanout = 0x1202
    case invalidResource = 0x1203, invalidContext = 0x1204, invalidParameter = 0x1205
}

enum GPUFeatures {
    static func valid(low: UInt32, high: UInt32) -> Bool {
        // Only VZ-supplied INDIRECT_DESC/EVENT_IDX, VERSION_1 and RING_PACKED.
        // In particular, none of the GPU device feature bits are advertised.
        low & ~UInt32(0x30000000) == 0 && high & 1 == 1 && high & ~UInt32(5) == 0
    }
}

enum GPUWire {
    static let headerBytes = 24
    static let displayBytes = 24 + 16 * 24
    static let maximumEntries = 8192
    static let maximumRequest = 32 + maximumEntries * 16

    static func u32(_ data: Data, _ offset: Int) -> UInt32 {
        data.withUnsafeBytes { UInt32(littleEndian: $0.loadUnaligned(fromByteOffset: offset, as: UInt32.self)) }
    }
    static func u64(_ data: Data, _ offset: Int) -> UInt64 {
        data.withUnsafeBytes { UInt64(littleEndian: $0.loadUnaligned(fromByteOffset: offset, as: UInt64.self)) }
    }
    static func append<T: FixedWidthInteger>(_ value: T, to data: inout Data) {
        var little = value.littleEndian
        withUnsafeBytes(of: &little) { data.append(contentsOf: $0) }
    }
    static func header(_ code: UInt32, flags: UInt32 = 0, fence: UInt64 = 0) -> Data {
        var data = Data()
        append(code, to: &data); append(flags, to: &data); append(fence, to: &data)
        append(UInt32(0), to: &data); append(UInt32(0), to: &data)
        return data
    }
}

struct GPURect: Equatable {
    let x: UInt32, y: UInt32, width: UInt32, height: UInt32
    init(_ x: UInt32, _ y: UInt32, _ width: UInt32, _ height: UInt32) {
        self.x = x; self.y = y; self.width = width; self.height = height
    }
    init(_ data: Data, _ offset: Int) {
        self.init(GPUWire.u32(data, offset), GPUWire.u32(data, offset + 4),
                  GPUWire.u32(data, offset + 8), GPUWire.u32(data, offset + 12))
    }
    func fits(_ width: UInt32, _ height: UInt32, allowEmpty: Bool = false) -> Bool {
        (allowEmpty || (self.width > 0 && self.height > 0))
            && UInt64(x) + UInt64(self.width) <= UInt64(width)
            && UInt64(y) + UInt64(self.height) <= UInt64(height)
    }
}

struct GPULimits {
    var resources = 64
    var totalBytes = 128 * 1024 * 1024
    var resourceBytes = 32 * 1024 * 1024
    var maximumDimension: UInt32 = 4096
    var totalBacking: UInt64 = 256 * 1024 * 1024
    var resourceBacking: UInt64 = 64 * 1024 * 1024
}

struct GPUSnapshot {
    let resource: UInt32, format: UInt32
    let rect: GPURect
    let bytes: Data
}

struct GPUCompletion {
    let code: GPUCode
    let response: Data
    let command: UInt32
    let fenced: Bool
}

// This serial, synchronous core has no VZ, UI, 3D, blob or renderer dependency.
// A response (including a fence) exists only after the command or its failure has settled.
final class GPUCore {
    private struct Entry {
        let address: UInt64
        let length: UInt64
        let start: UInt64
    }
    private final class Resource {
        let width: UInt32, height: UInt32, format: UInt32
        var pixels: Data
        var backing: [Entry] = []
        var backingBytes: UInt64 = 0
        init(width: UInt32, height: UInt32, format: UInt32, bytes: Int) {
            self.width = width; self.height = height; self.format = format
            pixels = Data(count: bytes)
        }
    }
    struct Cursor: Equatable {
        let resource: UInt32, x: UInt32, y: UInt32, hotX: UInt32, hotY: UInt32
    }
    private let limits: GPULimits
    private var resources: [UInt32: Resource] = [:]
    private(set) var allocatedBytes = 0
    private(set) var backingBytes: UInt64 = 0
    private(set) var scanout: (resource: UInt32, rect: GPURect)?
    private(set) var cursor: Cursor?
    private(set) var generation: UInt64 = 0
    private(set) var transfers = 0
    private(set) var flushes = 0
    private(set) var rejected = 0
    var resourceCount: Int { resources.count }
    let preferred = GPURect(0, 0, 1024, 768)

    init(limits: GPULimits = GPULimits()) { self.limits = limits }

    func reset() {
        resources.removeAll(); allocatedBytes = 0; backingBytes = 0
        scanout = nil; cursor = nil; generation += 1
    }

    func process(_ request: Data, queue: Int, outputCapacity: Int,
                 readMemory: (UInt64, Int) throws -> Data,
                 flush: (GPUSnapshot) throws -> Void = { _ in }) -> GPUCompletion {
        var command: UInt32 = 0, flags: UInt32 = 0
        var fence: UInt64 = 0
        var code = GPUCode.invalidParameter
        var payload = Data()
        var mayRespond = false
        if request.count >= GPUWire.headerBytes && request.count <= GPUWire.maximumRequest {
            command = GPUWire.u32(request, 0); flags = GPUWire.u32(request, 4)
            fence = GPUWire.u64(request, 8)
            mayRespond = outputCapacity >= GPUWire.headerBytes
            do {
                guard (queue == 0 || queue == 1), flags & ~UInt32(1) == 0,
                      GPUWire.u32(request, 20) == 0 else { throw GPUCode.invalidParameter }
                guard GPUWire.u32(request, 16) == 0 else { throw GPUCode.invalidContext }
                guard queue == 1 || mayRespond else { throw GPUCode.invalidParameter }
                guard queue == 0 || flags == 0 || mayRespond else { throw GPUCode.invalidParameter }
                if queue == 1 {
                    try updateCursor(request, command: command)
                    code = .ok
                } else if command == 0x100 {
                    try exact(request, 24)
                    guard outputCapacity >= GPUWire.displayBytes else { throw GPUCode.invalidParameter }
                    payload = displayPayload(); code = .displayInfo
                } else {
                    try control(request, command: command, readMemory: readMemory, flush: flush)
                    code = .ok
                }
            } catch let error as GPUCode { code = error }
            catch { code = .unspecified }
        }
        if code.rawValue >= GPUCode.unspecified.rawValue { rejected += 1 }
        var response = Data()
        if mayRespond {
            response = GPUWire.header(code.rawValue, flags: flags & 1, fence: flags & 1 == 0 ? 0 : fence)
            response.append(payload)
        }
        return GPUCompletion(code: code, response: response, command: command,
                             fenced: mayRespond && flags & 1 != 0)
    }

    private func exact(_ data: Data, _ size: Int) throws {
        guard data.count == size else { throw GPUCode.invalidParameter }
    }
    private func resource(_ id: UInt32) throws -> Resource {
        guard let resource = resources[id] else { throw GPUCode.invalidResource }
        return resource
    }
    private func paddedResource(_ data: Data) throws -> (UInt32, Resource) {
        try exact(data, 32)
        guard GPUWire.u32(data, 28) == 0 else { throw GPUCode.invalidParameter }
        let id = GPUWire.u32(data, 24)
        return (id, try resource(id))
    }
    private func displayPayload() -> Data {
        var payload = Data()
        for index in 0..<16 {
            for value: UInt32 in [0, 0, index == 0 ? preferred.width : 0,
                                  index == 0 ? preferred.height : 0, index == 0 ? 1 : 0, 0] {
                GPUWire.append(value, to: &payload)
            }
        }
        return payload
    }

    private func control(_ data: Data, command: UInt32,
                         readMemory: (UInt64, Int) throws -> Data,
                         flush: (GPUSnapshot) throws -> Void) throws {
        switch command {
        case 0x101:
            try exact(data, 40)
            let id = GPUWire.u32(data, 24), format = GPUWire.u32(data, 28)
            let width = GPUWire.u32(data, 32), height = GPUWire.u32(data, 36)
            guard id != 0, resources[id] == nil else { throw GPUCode.invalidResource }
            guard [UInt32(1), 2, 3, 4, 67, 68, 121, 134].contains(format),
                  width > 0, height > 0, width <= limits.maximumDimension,
                  height <= limits.maximumDimension else { throw GPUCode.invalidParameter }
            let count = UInt64(width) * UInt64(height) * 4
            guard resources.count < limits.resources, count <= UInt64(limits.resourceBytes),
                  count <= UInt64(limits.totalBytes - allocatedBytes) else { throw GPUCode.outOfMemory }
            resources[id] = Resource(width: width, height: height, format: format, bytes: Int(count))
            allocatedBytes += Int(count)
        case 0x102:
            let (id, resource) = try paddedResource(data)
            allocatedBytes -= resource.pixels.count; backingBytes -= resource.backingBytes
            resources.removeValue(forKey: id)
            if scanout?.resource == id { scanout = nil }
            if cursor?.resource == id { cursor = nil }
        case 0x103:
            try exact(data, 48)
            guard GPUWire.u32(data, 40) == 0 else { throw GPUCode.invalidScanout }
            let id = GPUWire.u32(data, 44)
            if id == 0 { scanout = nil; return }
            let resource = try resource(id), rect = GPURect(data, 24)
            guard rect.fits(resource.width, resource.height) else { throw GPUCode.invalidParameter }
            scanout = (id, rect)
        case 0x104:
            try exact(data, 48)
            guard GPUWire.u32(data, 44) == 0 else { throw GPUCode.invalidParameter }
            let id = GPUWire.u32(data, 40), resource = try resource(id), rect = GPURect(data, 24)
            guard rect.fits(resource.width, resource.height, allowEmpty: true) else { throw GPUCode.invalidParameter }
            if rect.width > 0, rect.height > 0, let scanout, scanout.resource == id {
                let bytes = snapshot(resource, rect: scanout.rect)
                try flush(GPUSnapshot(resource: id, format: resource.format, rect: scanout.rect, bytes: bytes))
            }
            flushes += 1
        case 0x105:
            try exact(data, 56)
            guard GPUWire.u32(data, 52) == 0 else { throw GPUCode.invalidParameter }
            let resource = try resource(GPUWire.u32(data, 48)), rect = GPURect(data, 24)
            guard rect.fits(resource.width, resource.height, allowEmpty: true) else { throw GPUCode.invalidParameter }
            if rect.width == 0 || rect.height == 0 { return }
            let offset = GPUWire.u64(data, 40), stride = UInt64(resource.width) * 4
            let length = UInt64(rect.width) * 4
            let end = offset.addingReportingOverflow((UInt64(rect.height) - 1) * stride + length)
            guard !end.overflow, end.partialValue <= resource.backingBytes else { throw GPUCode.invalidParameter }
            // Stage all guest reads first. A failed later GPA must not partially modify the resource.
            var staged = Data(); staged.reserveCapacity(Int(length) * Int(rect.height))
            var entryIndex = 0
            for row in 0..<Int(rect.height) {
                try readBacking(resource, offset: offset + UInt64(row) * stride, count: Int(length),
                                index: &entryIndex, output: &staged, readMemory: readMemory)
            }
            staged.withUnsafeBytes { source in
                resource.pixels.withUnsafeMutableBytes { destination in
                    for row in 0..<Int(rect.height) {
                        let target = (Int(rect.y) + row) * Int(stride) + Int(rect.x) * 4
                        destination.baseAddress!.advanced(by: target).copyMemory(
                            from: source.baseAddress!.advanced(by: row * Int(length)), byteCount: Int(length))
                    }
                }
            }
            transfers += 1
        case 0x106:
            guard data.count >= 32 else { throw GPUCode.invalidParameter }
            let resource = try resource(GPUWire.u32(data, 24)), count = Int(GPUWire.u32(data, 28))
            guard count > 0, count <= GPUWire.maximumEntries,
                  data.count == 32 + count * 16, resource.backing.isEmpty else { throw GPUCode.invalidParameter }
            var entries: [Entry] = [], total: UInt64 = 0
            for index in 0..<count {
                let offset = 32 + index * 16, address = GPUWire.u64(data, offset)
                let length = UInt64(GPUWire.u32(data, offset + 8))
                guard length > 0, GPUWire.u32(data, offset + 12) == 0,
                      !address.addingReportingOverflow(length).overflow,
                      length <= limits.resourceBacking - total else { throw GPUCode.invalidParameter }
                entries.append(Entry(address: address, length: length, start: total)); total += length
            }
            guard total >= UInt64(resource.pixels.count),
                  total <= limits.totalBacking - backingBytes else { throw GPUCode.outOfMemory }
            let ordered = entries.sorted { $0.address < $1.address }
            for index in 1..<ordered.count {
                guard ordered[index - 1].address + ordered[index - 1].length <= ordered[index].address
                else { throw GPUCode.invalidParameter }
            }
            resource.backing = entries; resource.backingBytes = total; backingBytes += total
        case 0x107:
            let (_, resource) = try paddedResource(data)
            backingBytes -= resource.backingBytes; resource.backing = []; resource.backingBytes = 0
        default: throw GPUCode.unspecified
        }
    }

    private func readBacking(_ resource: Resource, offset: UInt64, count: Int, index: inout Int,
                             output: inout Data, readMemory: (UInt64, Int) throws -> Data) throws {
        var offset = offset, remaining = count
        while remaining > 0 {
            while index < resource.backing.count,
                  resource.backing[index].start + resource.backing[index].length <= offset { index += 1 }
            guard index < resource.backing.count else { throw GPUCode.invalidParameter }
            let entry = resource.backing[index], within = offset - entry.start
            let length = min(remaining, Int(entry.length - within))
            let bytes = try readMemory(entry.address + within, length)
            guard bytes.count == length else { throw GPUCode.invalidParameter }
            output.append(bytes); offset += UInt64(length); remaining -= length
        }
    }

    private func snapshot(_ resource: Resource, rect: GPURect) -> Data {
        var result = Data(); result.reserveCapacity(Int(rect.width) * Int(rect.height) * 4)
        for row in 0..<Int(rect.height) {
            let offset = ((Int(rect.y) + row) * Int(resource.width) + Int(rect.x)) * 4
            result.append(resource.pixels.subdata(in: offset..<(offset + Int(rect.width) * 4)))
        }
        return result
    }

    private func updateCursor(_ data: Data, command: UInt32) throws {
        try exact(data, 56)
        guard command == 0x300 || command == 0x301 else { throw GPUCode.unspecified }
        guard GPUWire.u32(data, 24) == 0 else { throw GPUCode.invalidScanout }
        guard GPUWire.u32(data, 36) == 0, GPUWire.u32(data, 52) == 0 else { throw GPUCode.invalidParameter }
        let x = GPUWire.u32(data, 28), y = GPUWire.u32(data, 32)
        if command == 0x301 {
            if let cursor { self.cursor = Cursor(resource: cursor.resource, x: x, y: y, hotX: cursor.hotX, hotY: cursor.hotY) }
            return
        }
        let id = GPUWire.u32(data, 40)
        if id == 0 { cursor = nil; return }
        let resource = try resource(id), hotX = GPUWire.u32(data, 44), hotY = GPUWire.u32(data, 48)
        guard resource.width == 64, resource.height == 64, hotX < 64, hotY < 64 else { throw GPUCode.invalidParameter }
        cursor = Cursor(resource: id, x: x, y: y, hotX: hotX, hotY: hotY)
    }
}
