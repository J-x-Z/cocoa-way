import CoreGraphics
import Darwin
import Foundation

/// Only input can request RAMFB work. New publications without input (e.g. a
/// VirtIO animation) can keep the display link reading, never writing BREQ.
struct ScanoutCadence {
    private var demandUntil = 0.0
    private var motionUntil = 0.0
    private var previousFrame: Double?

    mutating func input(at now: Double) {
        demandUntil = now + 0.5
    }

    // Called once per complete, changed sequence. One isolated update such as
    // a blinking caret must not start a display-rate polling loop.
    mutating func received(at now: Double) {
        if let last = previousFrame, now - last <= 0.2 {
            motionUntil = now + 0.2
        }
        previousFrame = now
    }

    func demandsFrame(at now: Double) -> Bool { now < demandUntil }
    func followsMotion(at now: Double) -> Bool { now < max(motionUntil, demandUntil) }
}

/// One BVFB scanout. Only an interactive console can negotiate the request word.
public final class BridgeSurface: Sendable {
    public enum Failure: Error, Equatable {
        case io(Int32)
        case unsafeFile
        case incomplete
        case tooLarge
        case unsupported
        case invalidGeometry
    }

    public struct Frame: Sendable {
        public let sequence: UInt64
        public let width: Int
        public let height: Int
        public let stride: Int
        /// Owned, top-to-bottom BGRX rows, including any padding up to stride bytes.
        public let pixels: Data
        /// Host CLOCK_UPTIME_RAW, not the guest clock. Zero means an older writer.
        public fileprivate(set) var publishedNs: UInt64 = 0

        public func makeImage() -> CGImage? {
            guard let provider = CGDataProvider(data: pixels as CFData),
                  let space = CGColorSpace(name: CGColorSpace.sRGB) else { return nil }
            let opaque = CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipFirst.rawValue)
            return CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
                           bytesPerRow: stride, space: space, bitmapInfo: [.byteOrder32Little, opaque],
                           provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
        }
    }

    private static let headerSize = 64
    private static let maxBytes = 64 << 20 // BridgeVM's RAMFB export limit.
    private let path: String
    private let file: FileHandle
    private let interactive: Bool

    /// Pass an absolute path without symlinks. The file must be owned by the
    /// effective user, with one link and no group or other write bits.
    public init(path: String, interactive: Bool = false) throws {
        guard path.hasPrefix("/"), !path.utf8.contains(0) else { throw Failure.unsafeFile }
        guard !interactive || path.hasSuffix("/display.fb") else { throw Failure.unsafeFile }
        let mode = interactive ? O_RDWR : O_RDONLY
        let fd = open(path, mode | O_CLOEXEC | O_NONBLOCK | O_NOCTTY | O_NOFOLLOW_ANY)
        guard fd >= 0 else { throw Failure.io(errno) }
        file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        self.path = path
        self.interactive = interactive
        _ = try checkedSize()
    }

    private func checkedSize() throws -> Int {
        var opened = stat()
        var named = stat()
        guard fstat(file.fileDescriptor, &opened) == 0 else { throw Failure.io(errno) }
        guard opened.st_mode & S_IFMT == S_IFREG, opened.st_nlink == 1,
              opened.st_uid == geteuid(), opened.st_mode & 0o022 == 0,
              !interactive || opened.st_mode & 0o7777 == 0o600,
              lstat(path, &named) == 0, named.st_dev == opened.st_dev,
              named.st_ino == opened.st_ino else { throw Failure.unsafeFile }
        guard opened.st_size >= Self.headerSize else { throw Failure.incomplete }
        guard opened.st_size <= Self.headerSize + Self.maxBytes else { throw Failure.tooLarge }
        return Int(opened.st_size)
    }

    // RAMFB arms BREQ only while its producer watches this inode. Never send
    // requests to a preview, an old engine or a virtio-gpu scanout.
    @discardableResult
    func requestFrame() throws -> Bool {
        guard interactive else { return false }
        _ = try checkedSize()
        let fd = file.fileDescriptor
        var header = [UInt32](repeating: 0, count: 11)
        guard pread(fd, &header, 44, 0) == 44, header[0] == 0x42564642, header[1] == 1,
              header[5] == 0x34325258, header[10] == 0x51455242 else { return false }
        var timestamp = clock_gettime_nsec_np(CLOCK_UPTIME_RAW).littleEndian
        return pwrite(fd, &timestamp, 8, 32) == 8
    }

    /// One attempt. Keep the last image on nil (unpublished, busy, raced, or unchanged).
    /// Use only a sequence displayed from this handle as the optional skip hint.
    public func readFrame(after shown: UInt64? = nil) throws -> Frame? {
        try snapshot(after: shown, pread: Darwin.pread)
    }

    // Inject the positioned read so tests can force publication and truncation mid-copy.
    func snapshot(after shown: UInt64?,
                  pread: (Int32, UnsafeMutableRawPointer, Int, off_t) -> Int) throws -> Frame? {
        func read(_ count: Int, at offset: Int) throws -> Data {
            var data = Data(count: count)
            try data.withUnsafeMutableBytes { bytes in
                let n = pread(file.fileDescriptor, bytes.baseAddress!, count, off_t(offset))
                guard n >= 0 else { throw Failure.io(errno) }
                guard n == count else { throw Failure.incomplete }
            }
            return data
        }

        let size = try checkedSize()
        let stamp = try read(8, at: 24)
        let sequence = stamp.withUnsafeBytes {
            UInt64(littleEndian: $0.loadUnaligned(as: UInt64.self))
        }
        guard sequence != 0, sequence & 1 == 0, sequence != shown else { return nil }

        // The first 32 bytes cover layout and seqlock. Request words at 32..<44
        // can change independently of a publish; damage is irrelevant to a full copy.
        let header = try read(56, at: 0)
        guard header[24..<32] == stamp else { return nil }
        func word(_ offset: Int) -> UInt32 {
            header.withUnsafeBytes {
                UInt32(littleEndian: $0.loadUnaligned(fromByteOffset: offset, as: UInt32.self))
            }
        }
        guard word(0) == 0x4256_4642, word(4) == 1, word(20) == 0x3432_5258 else {
            throw Failure.unsupported // BVFB v1, DRM_FORMAT_XRGB8888 ("XR24") only.
        }
        let width = Int(word(8)), height = Int(word(12)), stride = Int(word(16))
        guard (1...16384).contains(width), (1...16384).contains(height),
              stride >= width * 4, stride <= 65536 else { throw Failure.invalidGeometry }
        // The file can retain capacity after a smaller mode is published.
        guard height <= Self.maxBytes / stride else { throw Failure.tooLarge }
        let byteCount = height * stride
        guard byteCount <= size - Self.headerSize else { throw Failure.incomplete }

        let pixels = try read(byteCount, at: Self.headerSize)
        guard try read(32, at: 0) == header.prefix(32), try checkedSize() == size else { return nil }
        var frame = Frame(sequence: sequence, width: width, height: height, stride: stride, pixels: pixels)
        frame.publishedNs = header.withUnsafeBytes {
            UInt64(littleEndian: $0.loadUnaligned(fromByteOffset: 48, as: UInt64.self))
        }
        return frame
    }
}
