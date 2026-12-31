#if CW_AETHER_GRAPHICS
import AetherGraphics
import Foundation
import Metal

// The renderer owns the command, frame generation, damage history and guest
// mapping. This adapter never submits work, waits, or acknowledges a guest.
final class AetherFrame {
    enum Failure: Error {
        case unsupported
        case sdk(Int32)
        case busy
    }

    final class Ticket {
        private let handle: OpaquePointer
        private let pixels: UInt32

        fileprivate init(_ handle: OpaquePointer, pixels: UInt32) {
            self.handle = handle
            self.pixels = pixels
        }

        #if CW_AETHER_POINTWISE
        var pointwise: Bool { ag_present_pointwise(handle) == 1 }
        #endif

        // Call after the command completes, before releasing the source.
        func validated() -> Bool {
            var result = AGPresentResult()
            return ag_present_poll(handle, &result) == 0 && result.status == 0 &&
                result.fault == 0 && result.pixels == pixels &&
                result.format == AG_PRESENT_BGRA8
        }

        deinit { ag_present_release(UnsafeMutableRawPointer(handle)) }
    }

    private let pass: OpaquePointer
    private let plan: OpaquePointer
    private let desc: AGImageDesc
    private let words: UInt32
    private var warmed = false

    private static func borrowed(_ value: AnyObject) -> UnsafeMutableRawPointer {
        Unmanaged.passUnretained(value).toOpaque()
    }

    private static func check(_ code: Int32) throws {
        if code == AG_FULL { throw Failure.busy }
        if code != 0 { throw Failure.sdk(code) }
    }

    init(device: MTLDevice, msl: Data, width: Int, height: Int, stride: Int,
         destinationWidth: Int, destinationHeight: Int, gamma: Bool = false,
         capacity: UInt32 = 2) throws {
        guard ag_graphics_abi() == 1, ag_present_abi() == 1,
              !msl.isEmpty, (1...64).contains(capacity),
              [width, height, destinationWidth, destinationHeight].allSatisfy({ (1...16384).contains($0) }),
              (width...65536).contains(stride) else { throw Failure.unsupported }
        var d = AGImageDesc()
        try Self.check(ag_image_init(&d, UInt32(width), UInt32(height),
                                     UInt32(destinationWidth), UInt32(destinationHeight)))
        d.src_stride = UInt32(stride)
        d.ops |= UInt32(AG_READ_BGRA | AG_OPAQUE_INPUT)
        if gamma { d.ops |= UInt32(AG_GAMMA2) }
        var image: OpaquePointer?
        try Self.check(ag_image_compile(&d, UInt32(AG_FUSED), 0, &image))
        guard let image else { throw Failure.unsupported }
        do {
            guard ag_image_steps(image) == 1, ag_image_bytes(image) == 0 else {
                throw Failure.unsupported
            }
            var owner: OpaquePointer?
            try msl.withUnsafeBytes { raw in
                try Self.check(ag_present_new(Self.borrowed(device), raw.baseAddress,
                                             UInt64(raw.count), capacity, &owner))
            }
            guard let owner else { throw Failure.unsupported }
            pass = owner
        } catch {
            ag_image_drop(image)
            throw error
        }
        plan = image
        desc = d
        words = UInt32(stride * height)
    }

    func warm(target: MTLTexture) throws {
        guard matches(target) else { throw Failure.unsupported }
        var d = desc
        try Self.check(ag_present_warm(pass, plan, &d, Self.borrowed(target)))
        warmed = true
    }

    private func matches(_ target: MTLTexture) -> Bool {
        target.pixelFormat == .bgra8Unorm && target.width == desc.dw &&
            target.height == desc.dh && target.buffer == nil
    }

    // Single owner, between encoders. A dirty rectangle is legal only if
    // its destination still contains the immediately preceding valid frame.
    func encode(command: MTLCommandBuffer, target: MTLTexture, source: MTLBuffer,
                damage: MTLScissorRect? = nil, preserved: Bool = false) throws -> Ticket {
        guard warmed, matches(target), source.length >= Int(words) * 4,
              source.storageMode == .shared, command.status == .notEnqueued else {
            throw Failure.unsupported
        }
        var d = desc
        if let r = damage, preserved {
            guard r.x >= 0, r.y >= 0, r.width > 0, r.height > 0,
                  r.width <= target.width, r.height <= target.height,
                  r.x <= target.width - r.width, r.y <= target.height - r.height else {
                throw Failure.unsupported
            }
            d.x = UInt32(r.x)
            d.y = UInt32(r.y)
            d.width = UInt32(r.width)
            d.height = UInt32(r.height)
        }
        var ticket: OpaquePointer?
        let view = AGPresentView(buffer: Self.borrowed(source), offset: 0, count: words)
        let status = ag_present_encode(pass, Self.borrowed(command), Self.borrowed(target),
                                       plan, &d, view, AGPresentView(),
                                       UInt32(AG_PRESENT_BETWEEN_ENCODERS), &ticket)
        try Self.check(status)
        guard let ticket else { throw Failure.unsupported }
        return Ticket(ticket, pixels: d.width * d.height)
    }

    deinit {
        ag_image_drop(plan)
        ag_present_release(UnsafeMutableRawPointer(pass))
    }
}
#endif
