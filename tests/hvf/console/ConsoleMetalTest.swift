import AppKit
import Metal

@main @MainActor
enum ConsoleMetalTest {
    private struct Failure: Error, CustomStringConvertible {
        let description: String
        init(_ message: String) { description = message }
    }

    private static func check(_ condition: Bool, _ message: String) throws {
        if !condition { throw Failure(message) }
    }

    private static func take(_ fifo: inout ConsoleMetalFIFO) throws -> ConsoleMetalFIFO.Ticket {
        guard let ticket = fifo.take() else { throw Failure("missing admission") }
        return ticket
    }

    private static func scheduling(_ depth: Int) throws {
        var fifo = ConsoleMetalFIFO(depth: depth)
        var active = [ConsoleMetalFIFO.Ticket]()
        for _ in 0..<depth {
            fifo.offer()
            active.append(try take(&fifo))
        }
        for _ in 0..<100 {
            fifo.offer()
            try check(fifo.take() == nil, "exceeded FIFO depth")
        }
        try check(fifo.drops == 99 && fifo.pending, "latest-only replacement")
        let first = active[0]
        fifo.finish(first, gpu: true)
        try check(fifo.take() == nil, "GPU completion is not presentation")
        fifo.finish(first, display: true)
        let last = try take(&fifo)
        try check(last.revision == UInt64(depth + 100), "did not select newest")
        fifo.finish(first, gpu: true, display: true)
        try check(fifo.inFlight == depth, "stale completion freed reused slot")
        fifo.finish(last, display: true)
        fifo.redraw()
        try check(fifo.take() == nil, "texture reused while GPU could still read")
        fifo.detach()
        try check(!fifo.pending && fifo.inFlight == depth, "detach lost GPU fences")
        fifo.finish(last, gpu: true)
        for ticket in active.dropFirst() { fifo.finish(ticket, gpu: true) }
        try check(fifo.inFlight == 0 && fifo.take() == nil, "detach did not quiesce")
        fifo.redraw()
        fifo.offer()
        try check(fifo.drops == 99, "replacing a redraw is not a lost frame")
        fifo.redraw()
        fifo.offer()
        try check(fifo.drops == 100, "redraw hid a pending frame loss")
    }

    private static func frame(stride: Int) -> BridgeSurface.Frame {
        // Top: red/green; bottom: blue/yellow. X is deliberately not alpha.
        let pad = [UInt8](repeating: 0xde, count: stride - 8)
        let top: [UInt8] = [0, 0, 255, 0, 0, 255, 0, 7]
        let bottom: [UInt8] = [255, 0, 0, 99, 0, 255, 255, 255]
        return BridgeSurface.Frame(sequence: 2, width: 2, height: 2, stride: stride,
                                   pixels: Data(top + pad + bottom + pad))
    }

    private static func render(_ renderer: ConsoleMetalRenderer, _ ticket: ConsoleMetalFIFO.Ticket,
                               width: Int, height: Int, imageHeight: Int? = nil) throws {
        let desc = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: width,
                                                           height: height, mipmapped: false)
        desc.storageMode = .shared
        desc.usage = .renderTarget
        guard let target = renderer.device.makeTexture(descriptor: desc),
              let command = renderer.encode(ticket, into: target) else { throw Failure("encode") }
        command.commit()
        command.waitUntilCompleted() // Only the offscreen test reads pixels back.
        guard command.status == .completed else { throw Failure("Metal command failed") }
        var data = [UInt8](repeating: 0xac, count: 4 * width * height)
        data.withUnsafeMutableBytes {
            target.getBytes($0.baseAddress!, bytesPerRow: width * 4,
                            from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
        }
        func pixel(_ x: Int, _ y: Int, _ expected: [UInt8]) throws {
            let offset = 4 * (y * width + x)
            let actual = Array(data[offset..<(offset + 4)])
            try check(actual == expected, "\(width)x\(height) at \(x),\(y): \(actual) != \(expected)")
        }
        let w = min(width, height), h = imageHeight ?? w
        let left = (width - w) / 2, top = (height - h) / 2
        let right = left + w - 1, bottom = top + h - 1
        try pixel(left, top, [0, 0, 255, 255])
        try pixel(right, top, [0, 255, 0, 255])
        try pixel(left, bottom, [255, 0, 0, 255])
        try pixel(right, bottom, [0, 255, 255, 255])
        for y in 0..<height {
            for x in 0..<width where x < left || x > right || y < top || y > bottom {
                try pixel(x, y, [0, 0, 0, 255])
            }
        }
    }

    private static func detachedView() throws {
        let view = NSView(frame: CGRect(x: 0, y: 0, width: 640, height: 480))
        try check(WindowMetal(view: view, fifoDepth: 3) == nil, "invalid FIFO")
        guard let metal = WindowMetal(view: view) else { throw Failure("view init") }
        let source = frame(stride: 8)
        try check(!metal.present(source), "no window")
        metal.setVisible(false)
        metal.resize()
        metal.setVisible(true)
        metal.clear()
        metal.disable()
        try check(!metal.isEnabled && !metal.present(source), "disable")
        try check(view.window == nil && metal.stats.submitted == 0 &&
                  metal.stats.copyBytes == 0 && metal.summary().contains("last_presented_time=none"),
                  "unexpected submission or fabricated presentation")
    }

    static func main() throws {
        for depth in 1...2 { try scheduling(depth) }
        try detachedView()
        var stats = WindowMetal.Stats()
        stats.record(sequence: 2, time: 0)
        try check(stats.presented == 0 && stats.lastPresentedTime == nil, "zero time counted")
        stats.record(sequence: 6, time: 3.5)
        stats.record(sequence: 4, time: 2.5)
        try check(stats.presented == 2 && stats.skipped == 1 && stats.firstPresentedTime == 2.5
                  && stats.lastPresentedTime == 3.5 && stats.lastPresentedSequence == 6, "sample order")

        guard let renderer = ConsoleMetalRenderer(depth: 2) else { throw Failure("Metal unavailable") }
        var fifo = ConsoleMetalFIFO(depth: 2)
        for stride in [8, 12, 13] {
            let source = frame(stride: stride)
            fifo.offer()
            let ticket = try take(&fifo)
            try check(renderer.upload(source, ticket: ticket) == 16, "padded upload bytes")
            try render(renderer, ticket, width: 2, height: 2)
            fifo.finish(ticket, gpu: true, display: true)
            for (width, height) in [(8, 4), (4, 8)] {
                fifo.redraw()
                let resized = try take(&fifo)
                try check(renderer.upload(source, ticket: resized) == 0, "resize uploaded again")
                try render(renderer, resized, width: width, height: height)
                fifo.finish(resized, gpu: true, display: true)
            }
        }
        // Downsample a 2:1 image into a square, including black top/bottom rows.
        let pattern = frame(stride: 8).pixels
        var wide = Data()
        for y in 0..<4 {
            for x in 0..<8 {
                let offset = (y / 2 * 2 + x / 4) * 4
                wide.append(pattern[offset..<(offset + 4)])
            }
        }
        fifo.offer()
        let scaled = try take(&fifo)
        let landscape = BridgeSurface.Frame(sequence: 4, width: 8, height: 4, stride: 32, pixels: wide)
        try check(renderer.upload(landscape, ticket: scaled) == 128, "resolution change")
        try render(renderer, scaled, width: 4, height: 4, imageHeight: 2)
        fifo.finish(scaled, gpu: true, display: true)
        for (w, h, stride, count) in [(2, 2, 8, 15), (2, 2, 7, 14), (0, 2, 0, 0),
                                      (2, Int.max, 8, 0), (Int.max, 2, 8, 0)] {
            let bad = BridgeSurface.Frame(sequence: 2, width: w, height: h, stride: stride,
                                         pixels: Data(count: count))
            try check(!ConsoleMetalRenderer.valid(bad), "invalid geometry accepted")
        }
        print("PASS offscreen \(renderer.device.name): BGRX rows, alpha, padding, bars, resize, FIFO 1/2; no window or presentation")
    }
}
