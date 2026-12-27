import Darwin
import Foundation
import IOSurface
import Metal

private struct Check: Error, CustomStringConvertible {
    let description: String
    init(_ description: String) { self.description = description }
}

private func require<T>(_ value: T?, _ why: String) throws -> T {
    guard let value else { throw Check(why) }
    return value
}

private func now() -> UInt64 { clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW) }

private final class Trial {
    let name: String
    let width = 1920, height = 1080
    let stride: Int
    let scale: Int
    let gamma: Bool
    let damage: MTLScissorRect
    let queue: MTLCommandQueue
    let surface: IOSurface
    let target: MTLTexture
    let source: MTLBuffer
    let native: MTLRenderPipelineState
    let adapter: AetherFrame
    let marker: Int

    init(device: MTLDevice, msl: Data, name: String, scale: Int, padding: Int,
         gamma: Bool, dirty: Bool) throws {
        self.name = name
        self.scale = scale
        self.gamma = gamma
        let sw = width / scale, sh = height / scale
        stride = sw + padding
        damage = dirty ? MTLScissorRect(x: 0, y: 389, width: width, height: 64)
                       : MTLScissorRect(x: 0, y: 0, width: width, height: height)
        queue = try require(device.makeCommandQueue(), "queue")
        let row = IOSurfaceAlignProperty(kIOSurfaceBytesPerRow, width * 4)
        surface = try require(IOSurface(properties: [
            .width: width, .height: height, .bytesPerElement: 4,
            .bytesPerRow: row, .pixelFormat: 0x42475241
        ]), "surface")
        let desc = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm,
            width: width, height: height, mipmapped: false)
        desc.storageMode = .shared
        desc.usage = .renderTarget
        target = try require(device.makeTexture(descriptor: desc, iosurface: surface, plane: 0), "target")
        // Mirror the G2 blob: import a page-aligned pointer, padded rows and
        // trailing generation marker. Never include the marker as image data.
        marker = stride * sh
        let page = Int(getpagesize())
        let size = (marker * 4 + 16 + page - 1) / page * page
        var address: UnsafeMutableRawPointer?
        guard posix_memalign(&address, page, size) == 0, let address else { throw Check("allocation") }
        guard let buffer = device.makeBuffer(bytesNoCopy: address, length: size, options: .storageModeShared,
                                            deallocator: { p, _ in free(p) }) else {
            free(address)
            throw Check("buffer import")
        }
        guard buffer.contents() == address else { throw Check("copy on import") }
        source = buffer
        let pixels = address.bindMemory(to: UInt32.self, capacity: size / 4)
        for i in 0..<marker {
            pixels[i] = i % stride >= sw ? 0x7fcabbaa :
                UInt32(truncatingIfNeeded: UInt64(i) &* 0x778279b1 &+ 0x92105039)
        }
        pixels[marker] = 0x63774d31
        let shader = try device.makeLibrary(source: """
            #include <metal_stdlib>
            using namespace metal;
            vertex float4 triangle(uint id [[vertex_id]]) {
                return float4(id == 1 ? 3 : -1, id == 2 ? -3 : 1, 0, 1);
            }
            fragment float4 xrgb(float4 pos [[position]], device const uchar4 *src [[buffer(0)]]) {
                uint2 p = uint2(pos.xy) / \(scale)u;
                uint3 rgb = uint3(src[p.y * \(stride)u + p.x].bgr);
                \(gamma ? "rgb = (rgb * rgb + 127u) / 255u;" : "")
                return float4(float3(rgb) / 255.0f, 1.0f);
            }
            """, options: nil)
        let pipeline = MTLRenderPipelineDescriptor()
        pipeline.vertexFunction = shader.makeFunction(name: "triangle")
        pipeline.fragmentFunction = shader.makeFunction(name: "xrgb")
        pipeline.colorAttachments[0].pixelFormat = .bgra8Unorm
        native = try device.makeRenderPipelineState(descriptor: pipeline)
        adapter = try AetherFrame(device: device, msl: msl, width: sw, height: sh, stride: stride,
                                  destinationWidth: width, destinationHeight: height, gamma: gamma,
                                  capacity: 1)
        try adapter.warm(target: target)
    }

    private func fill() throws {
        guard surface.lock(options: [], seed: nil) == 0 else { throw Check("lock for clear") }
        memset(surface.baseAddress, 0x55, surface.bytesPerRow * height)
        guard surface.unlock(options: [], seed: nil) == 0 else { throw Check("unlock after clear") }
    }

    private func verify(full: Bool = false) throws {
        let pixels = source.contents().assumingMemoryBound(to: UInt32.self)
        guard pixels[marker] == 0x63774d31 else { throw Check("source overrun") }
        guard surface.lock(options: .readOnly, seed: nil) == 0 else { throw Check("lock for readback") }
        defer { surface.unlock(options: .readOnly, seed: nil) }
        func transfer(_ channel: UInt32) -> UInt32 {
            let byte = channel & 255
            return gamma ? (byte * byte + 127) / 255 : byte
        }
        for y in 0..<height {
            let row = (surface.baseAddress + surface.bytesPerRow * y).assumingMemoryBound(to: UInt32.self)
            let covered = full || (y >= damage.y && y < damage.y + damage.height)
            for x in 0..<width {
                let value = pixels[(y / scale) * stride + x / scale]
                let expected: UInt32 = covered ? 0xff000000 | transfer(value) |
                    (transfer(value >> 8) << 8) | (transfer(value >> 16) << 16) : 0x55555555
                if row[x] != expected {
                    throw Check("\(name): \(x),\(y) expected \(String(expected, radix: 16)) got \(String(row[x], radix: 16))")
                }
            }
        }
    }

    func checkBounds(_ device: MTLDevice) throws {
        let cb = try require(queue.makeCommandBuffer(), "bound check")
        let short = try require(device.makeBuffer(length: 64, options: .storageModeShared), "short")
        do {
            _ = try adapter.encode(command: cb, target: target, source: short)
            throw Check("short import accepted")
        } catch AetherFrame.Failure.unsupported {}
        do {
            let bad = MTLScissorRect(x: Int.max, y: 0, width: 1, height: 1)
            _ = try adapter.encode(command: cb, target: target, source: source, damage: bad, preserved: true)
            throw Check("invalid clip accepted")
        } catch AetherFrame.Failure.unsupported {}
        try fill()
        let outstanding = try adapter.encode(command: cb, target: target, source: source, damage: damage)
        let other = try require(queue.makeCommandBuffer(), "capacity check")
        do {
            _ = try adapter.encode(command: other, target: target, source: source)
            throw Check("overwrote pending draw")
        } catch AetherFrame.Failure.busy {}
        guard !outstanding.validated(), cb.status == .notEnqueued else { throw Check("early completion") }
        cb.commit()
        cb.waitUntilCompleted()
        guard cb.status == .completed, outstanding.validated() else { throw Check("full refresh failed") }
        try verify(full: true)
    }

    // Serial offscreen test only. Keep synchronization and validation out of the renderer.
    func draw(_ accelerated: Bool, verifyOutput: Bool = false) throws -> [UInt64] {
        try autoreleasepool {
            if verifyOutput { try fill() }
            let start = now()
            let cb = try require(queue.makeCommandBuffer(), "command buffer")
            let ticket: AetherFrame.Ticket?
            if accelerated {
                ticket = try adapter.encode(command: cb, target: target, source: source,
                                             damage: damage, preserved: true)
            } else {
                ticket = nil
                let pass = MTLRenderPassDescriptor()
                pass.colorAttachments[0].texture = target
                pass.colorAttachments[0].loadAction = damage.height == height ? .dontCare : .load
                pass.colorAttachments[0].storeAction = .store
                let encoder = try require(cb.makeRenderCommandEncoder(descriptor: pass), "encoder")
                encoder.setRenderPipelineState(native)
                encoder.setScissorRect(damage)
                encoder.setFragmentBuffer(source, offset: 0, index: 0)
                encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
                encoder.endEncoding()
            }
            let encoded = now()
            cb.commit()
            cb.waitUntilCompleted()
            guard cb.status == .completed, ticket?.validated() ?? true else { throw Check("GPU failure") }
            let done = now()
            if verifyOutput { try verify() }
            return [done - start, encoded - start, UInt64(max(0, cb.gpuEndTime - cb.gpuStartTime) * 1e9)]
        }
    }

    func compare(blocks: Int) throws -> [String: Any] {
        for i in 0..<12 { _ = try draw(i % 2 == 1, verifyOutput: i < 2) }
        var rows = [[UInt64]]()
        for i in 0..<blocks {
            for side in [false, true, true, false] {
                let b = side != (i % 2 == 1)
                rows.append([b ? 1 : 0] + (try draw(b)))
            }
        }
        for b in [true, false] { _ = try draw(b, verifyOutput: true) }
        return ["name": name, "dimensions": [width, height], "scale": scale, "stride_pixels": stride,
                "gamma2": gamma, "damaged_rows": damage.height, "preserved_rows": height - damage.height,
                "readback_pixels_per_check": width * height, "blocks": blocks, "samples": rows]
    }
}

@main
enum Compare {
    static func main() {
        do {
            guard CommandLine.arguments.count == 3, let blocks = Int(CommandLine.arguments[2]),
                  (1...250).contains(blocks) else { throw Check("compare MSL BLOCKS") }
            let msl = try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1]))
            let device = try require(MTLCreateSystemDefaultDevice(), "Metal device")
            var cases: [[String: Any]] = []
            for (name, scale, padding, gamma, dirty) in [
                ("xrgb-1080p", 1, 0, false, false), ("xrgb-dirty", 1, 0, false, true),
                ("padded-2x-gamma", 2, 7, true, false), ("padded-2x-gamma-dirty", 2, 7, true, true)
            ] {
                try autoreleasepool {
                    let trial = try Trial(device: device, msl: msl, name: name, scale: scale,
                                          padding: padding, gamma: gamma, dirty: dirty)
                    try trial.checkBounds(device)
                    cases.append(try trial.compare(blocks: blocks))
                }
            }
            let output: [String: Any] = [
                "schema": "cocoa-way.metal.offscreen.v1", "device": device.name,
                "system": ProcessInfo.processInfo.operatingSystemVersionString, "cases": cases,
                "columns": ["aether", "serial_ns", "host_encode_ns", "gpu_ns"],
                "order": "ABBA/BAAB", "source": "bytesNoCopy", "target": "BGRA8 IOSurface",
                "scanout": false, "input_latency": false
            ]
            FileHandle.standardOutput.write(try JSONSerialization.data(withJSONObject: output))
        } catch {
            fputs("Metal comparison: \(error)\n", stderr)
            exit(1)
        }
    }
}
