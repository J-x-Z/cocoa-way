#if CW_AETHER_GRAPHICS
import AetherGraphics
import Foundation
import Metal
import QuartzCore

// Verify drawable compatibility and completion order without running a VM.
@main
struct DrawableProbe {
    enum Failure: Error { case resources, completion, pixel }
    static func main() {
        do { try run() } catch {
            print("drawable check failed:", error)
            exit(1)
        }
    }

    static func run() throws {
        guard let device = MTLCreateSystemDefaultDevice(),
              let queue = device.makeCommandQueue(), let command = queue.makeCommandBuffer(),
              let buffer = device.makeBuffer(length: 1920*1080*4, options: .storageModeShared),
              let sample = device.makeBuffer(length: 256, options: .storageModeShared) else {
            throw Failure.resources
        }
        let layer = CAMetalLayer()
        layer.device = device
        layer.pixelFormat = .bgra8Unorm
        layer.framebufferOnly = false
        layer.maximumDrawableCount = 2
        layer.drawableSize = CGSize(width: 1920, height: 1080)
        guard let drawable = layer.nextDrawable() else { throw Failure.resources }
        let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm,
            width: 1920, height: 1080, mipmapped: false)
        descriptor.usage = [.renderTarget, .shaderRead, .shaderWrite]
        guard let original = device.makeTexture(descriptor: descriptor) else { throw Failure.resources }
        descriptor.storageMode = .private
        descriptor.usage = .renderTarget
        guard let warm = device.makeTexture(descriptor: descriptor) else { throw Failure.resources }
        let data = try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1]))
        let frame = try AetherFrame(device: device, msl: data, width: 1920, height: 1080, stride: 1920,
                                    destinationWidth: 1920, destinationHeight: 1080)
        for (name, texture) in [("implicit", original), ("private", warm), ("drawable", drawable.texture)] {
            do {
                try frame.warm(target: texture)
                print(name, texture.storageMode.rawValue, texture.usage.rawValue, "ready")
            } catch {
                print(name, texture.storageMode.rawValue, texture.usage.rawValue, error,
                      String(cString: ag_present_error()))
                if name != "implicit" { throw error }
            }
        }
        buffer.contents().storeBytes(of: UInt32(0x004b12ab), as: UInt32.self)
        let ticket = try frame.encode(command: command, target: drawable.texture, source: buffer)
        #if CW_AETHER_POINTWISE
        guard ticket.pointwise else { throw Failure.resources }
        #endif
        guard let check = command.makeBlitCommandEncoder() else { throw Failure.resources }
        check.copy(from: drawable.texture, sourceSlice: 0, sourceLevel: 0,
                   sourceOrigin: MTLOrigin(x: 0, y: 0, z: 0),
                   sourceSize: MTLSize(width: 1, height: 1, depth: 1),
                   to: sample, destinationOffset: 0, destinationBytesPerRow: 256,
                   destinationBytesPerImage: 256)
        check.endEncoding()
        let completed = DispatchSemaphore(value: 0)
        command.addCompletedHandler { cmd in
            if cmd.status == .completed, ticket.validated() { completed.signal() }
        }
        command.commit()
        guard completed.wait(timeout: .now() + 3) == .success else { throw Failure.completion }
        guard sample.contents().load(as: UInt32.self) == 0xff4b12ab else { throw Failure.pixel }
        print("drawable marker and ticket verified")
    }
}
#endif
