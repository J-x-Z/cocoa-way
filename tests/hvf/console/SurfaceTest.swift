import CoreGraphics
import Darwin
import Foundation

@main
enum SurfaceTest {
    // Two XRGB pixels per row, four bytes of padding. X is deliberately not alpha.
    static let rows = Data([
        0, 0, 255, 0, 0, 255, 0, 1, 10, 11, 12, 13,
        255, 0, 0, 127, 255, 255, 255, 255, 20, 21, 22, 23,
    ])

    static func fixture(width: UInt32 = 2, height: UInt32 = 2, stride: UInt32 = 12,
                        sequence: UInt64 = 2, pixels: Data = rows) -> Data {
        var bytes = Data()
        for field in [0x4256_4642, 1, width, height, stride, 0x3432_5258] {
            withUnsafeBytes(of: field.littleEndian) { bytes.append(contentsOf: $0) }
        }
        withUnsafeBytes(of: sequence.littleEndian) { bytes.append(contentsOf: $0) }
        bytes.append(Data(repeating: 0xaa, count: 32))
        bytes.append(pixels)
        return bytes
    }

    static func reject(_ expected: BridgeSurface.Failure? = nil, _ action: () throws -> Void) throws {
        do {
            try action()
            fatalError("Accepted an invalid surface")
        } catch let error as BridgeSurface.Failure {
            if let expected { precondition(error == expected, "Unexpected error: \(error)") }
        }
    }

    static func checkImage(_ frame: BridgeSurface.Frame) {
        guard let image = frame.makeImage(), let space = CGColorSpace(name: CGColorSpace.sRGB) else {
            fatalError("No image")
        }
        precondition(image.bytesPerRow == 12 && image.width == 2 && image.height == 2)
        var rgba = Data(count: 16)
        rgba.withUnsafeMutableBytes { buffer in
            let format = CGBitmapInfo.byteOrder32Big.rawValue | CGImageAlphaInfo.premultipliedLast.rawValue
            let context = CGContext(data: buffer.baseAddress, width: 2, height: 2, bitsPerComponent: 8,
                                    bytesPerRow: 8, space: space, bitmapInfo: format)!
            context.draw(image, in: CGRect(x: 0, y: 0, width: 2, height: 2))
        }
        precondition(rgba == Data([255, 0, 0, 255, 0, 255, 0, 255,
                                   0, 0, 255, 255, 255, 255, 255, 255]))
    }

    static func checkCadence() {
        var cadence = ScanoutCadence()
        for t in [1.0, 1.5, 2.0] {
            cadence.received(at: t)
            precondition(!cadence.followsMotion(at: t))
        }
        for i in 1...24 {
            let now = 2.0 + Double(i) / 12
            cadence.received(at: now)
            precondition(cadence.followsMotion(at: now) && !cadence.demandsFrame(at: now))
        }
        precondition(!cadence.followsMotion(at: 4.21))
        cadence.input(at: 5)
        precondition(cadence.demandsFrame(at: 5.49) && cadence.followsMotion(at: 5.49))
        cadence.received(at: 5.4)
        cadence.received(at: 5.49)
        precondition(cadence.followsMotion(at: 5.51) && !cadence.demandsFrame(at: 5.51))
        precondition(!cadence.followsMotion(at: 5.7))
    }

    static func main() throws {
        checkCadence()
        let fm = FileManager.default
        let folder = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent()
            .appendingPathComponent("fixtures-\(UUID().uuidString)", isDirectory: true)
        try fm.createDirectory(at: folder, withIntermediateDirectories: false)
        defer { try? fm.removeItem(at: folder) }
        let url = folder.appendingPathComponent("desktop.fb")
        let valid = fixture()
        try valid.write(to: url)
        let writer = try FileHandle(forWritingTo: url)
        defer { try? writer.close() }
        func replaceContents(_ bytes: Data) throws {
            try writer.seek(toOffset: 0)
            try writer.write(contentsOf: bytes)
            try writer.truncate(atOffset: UInt64(bytes.count))
        }

        let surface = try BridgeSurface(path: url.path)
        do {
            let display = folder.appendingPathComponent("display.fb")
            var negotiated = valid
            negotiated.replaceSubrange(40..<44, with: [0x42, 0x52, 0x45, 0x51])
            try negotiated.write(to: display)
            precondition(chmod(display.path, 0o600) == 0)
            let preview = try BridgeSurface(path: display.path)
            let noRequest = try preview.requestFrame()
            let pristine = try Data(contentsOf: display)
            precondition(!noRequest && pristine == negotiated)
            try reject(.unsafeFile) { _ = try BridgeSurface(path: url.path, interactive: true) }
            let live = try BridgeSurface(path: display.path, interactive: true)
            let posted = try live.requestFrame()
            let result = try Data(contentsOf: display)
            precondition(posted && result[32..<40] != negotiated[32..<40])
            precondition(result.prefix(32) == negotiated.prefix(32) &&
                         result.dropFirst(40) == negotiated.dropFirst(40))
            let out = try FileHandle(forWritingTo: display)
            try out.seek(toOffset: 40)
            try out.write(contentsOf: Data(repeating: 0, count: 4))
            try out.close()
            let before = try Data(contentsOf: display)
            let disabled = try live.requestFrame()
            let after = try Data(contentsOf: display)
            precondition(!disabled && before == after)
            try fm.removeItem(at: display)
            try negotiated.write(to: display)
            try reject(.unsafeFile) { _ = try live.requestFrame() }
        }
        let first = try surface.readFrame()!
        precondition(first.sequence == 2 && first.width == 2 && first.height == 2)
        precondition(first.stride == 12 && first.pixels == rows)
        let same = try surface.snapshot(after: first.sequence) { fd, buffer, count, offset in
            precondition(offset == 24 && count == 8)
            return pread(fd, buffer, count, offset)
        }
        precondition(same == nil)
        for sequence: UInt64 in [0, 1, 3, .max] {
            try replaceContents(fixture(sequence: sequence))
            let frame = try surface.readFrame()
            precondition(frame == nil)
        }

        let next: UInt64 = 0x1_0000_0002
        try replaceContents(fixture(width: 1, height: 1, stride: 4, sequence: next))
        let smaller = try surface.readFrame(after: first.sequence)!
        precondition(smaller.sequence == next && smaller.width == 1 && smaller.height == 1)
        precondition(smaller.stride == 4 && smaller.pixels == rows.prefix(4))

        for offset in [0, 4, 20] {
            var bad = valid
            bad[offset] ^= 1
            try replaceContents(bad)
            try reject(.unsupported) { _ = try surface.readFrame() }
        }
        for bad in [fixture(width: 0), fixture(height: 0), fixture(stride: 0), fixture(stride: 7),
                    fixture(width: .max), fixture(height: .max, stride: .max), fixture(stride: .max)] {
            try replaceContents(bad)
            try reject(.invalidGeometry) { _ = try surface.readFrame() }
        }
        try replaceContents(fixture(height: 1025, stride: 65536))
        try reject(.tooLarge) { _ = try surface.readFrame() }
        for count in [0, 24, 32, 63, 64, valid.count - 1] {
            try replaceContents(valid.prefix(count))
            try reject(.incomplete) { _ = try surface.readFrame() }
        }
        try replaceContents(valid)
        try writer.truncate(atOffset: (64 << 20) + 65)
        try reject(.tooLarge) { _ = try surface.readFrame() }

        // Interleave actual file changes with the positioned reads, without sleeps.
        let out = writer.fileDescriptor
        var publication: UInt64 = 0x1_0123_4567
        try replaceContents(valid)
        precondition(pwrite(out, &publication, 8, 48) == 8)
        let stamped = try surface.readFrame()
        precondition(stamped?.publishedNs == publication)
        try replaceContents(valid)
        let resizing = try surface.snapshot(after: nil) { fd, buffer, count, offset in
            precondition(offset != 64)
            let n = pread(fd, buffer, count, offset)
            if offset == 24 {
                var odd: UInt8 = 3
                var zero: UInt8 = 0
                precondition(pwrite(out, &odd, 1, 24) == 1)
                precondition(pwrite(out, &zero, 1, 8) == 1)
            }
            return n
        }
        precondition(resizing == nil)
        for offset: off_t in [28, 24, 8, 16] {
            try replaceContents(valid)
            let raced = try surface.snapshot(after: nil) { fd, buffer, count, position in
                let n = pread(fd, buffer, count, position)
                if position == 64 {
                    var byte: UInt8 = 1
                    precondition(pwrite(out, &byte, 1, offset) == 1)
                }
                return n
            }
            precondition(raced == nil)
        }
        try replaceContents(valid)
        let grown = try surface.snapshot(after: nil) { fd, buffer, count, offset in
            let n = pread(fd, buffer, count, offset)
            if offset == 64 { precondition(ftruncate(out, 128) == 0) }
            return n
        }
        precondition(grown == nil)
        try reject(.incomplete) {
            _ = try surface.snapshot(after: nil) { fd, buffer, count, offset in
                if offset == 64 { precondition(ftruncate(out, 65) == 0) }
                return pread(fd, buffer, count, offset)
            }
        }
        try writer.truncate(atOffset: 0)
        checkImage(first) // The UI's frame must not borrow the truncated file.

        try replaceContents(valid)
        try reject(.unsafeFile) { _ = try BridgeSurface(path: folder.path) }
        try reject(.unsafeFile) { _ = try BridgeSurface(path: url.path + "\0other") }
        let link = folder.appendingPathComponent("alias")
        try fm.createSymbolicLink(at: link, withDestinationURL: url)
        try reject { _ = try BridgeSurface(path: link.path) }
        try fm.removeItem(at: link)
        try fm.linkItem(at: url, to: link)
        try reject(.unsafeFile) { _ = try surface.readFrame() }
        try fm.removeItem(at: link)
        precondition(fchmod(out, 0o666) == 0)
        try reject(.unsafeFile) { _ = try surface.readFrame() }
        precondition(fchmod(out, 0o600) == 0)
        try fm.moveItem(at: url, to: link)
        try valid.write(to: url)
        try reject(.unsafeFile) { _ = try surface.readFrame() }
        print("BridgeSurface: BGRX image, stride, resize, seqlock, bounds and file checks passed")
    }
}
