import AppKit

/// The pinned EDK2 build draws a 193 x 58 bitmap. Only replace those exact
/// pixels in the host view. Never cover a prompt or modify the guest scanout.
enum BootMark: CaseIterable {
    case firmware, windows

    // Windows Boot Manager reuses the BGRT bitmap at a new anchor.
    private var origin: (x: Int, y: Int) {
        self == .firmware ? (543, 371) : (544, 277)
    }

    static func identify(_ frame: BridgeSurface.Frame) -> BootMark? {
        guard frame.width == 1280, frame.height == 800, (5120...65536).contains(frame.stride),
              frame.pixels.count >= frame.stride * 800 else { return nil }
        return frame.pixels.withUnsafeBytes { (p: UnsafeRawBufferPointer) in
            allCases.first { $0.matches(p, stride: frame.stride) }
        }
    }

    private func matches(_ p: UnsafeRawBufferPointer, stride: Int) -> Bool {
        let start = origin.y * stride + origin.x * 4
        guard p[start] == 255, p[start + 1] == 255, p[start + 2] == 255 else { return false }
        var h: UInt64 = 14695981039346656037
        for y in 0..<58 {
            for x in 0..<193 {
                let offset = start + y * stride + x * 4
                for b in 0..<3 { h = (h ^ UInt64(p[offset + b])) &* 1099511628211 }
            }
        }
        return h == 0xd02bddfea8707b73
    }

    @MainActor func draw(_ image: CGRect) {
        guard image.width > 0, image.height > 0, let c = NSGraphicsContext.current?.cgContext else { return }
        c.saveGState()
        defer { c.restoreGState() }
        let unit = min(image.width / 1280, image.height / 800)
        c.translateBy(x: image.midX + (CGFloat(origin.x) - 543.5) * unit,
                      y: image.midY + (371 - CGFloat(origin.y)) * unit)
        c.scaleBy(x: unit, y: unit)
        c.setFillColor(NSColor.black.cgColor)
        c.fill(CGRect(x: -97.5, y: -30, width: 195, height: 60))
        c.setLineCap(.round)
        c.setLineWidth(5.5)
        for (x, color) in [(-73.0, NSColor(srgbRed: 0.28, green: 0.62, blue: 1, alpha: 1)),
                           (-64.0, NSColor(srgbRed: 0.42, green: 0.93, blue: 0.90, alpha: 1))] {
            c.setStrokeColor(color.cgColor)
            c.move(to: CGPoint(x: x + 5, y: 16))
            c.addCurve(to: CGPoint(x: x + 5, y: -16), control1: CGPoint(x: x - 19, y: 12),
                       control2: CGPoint(x: x - 19, y: -12))
            c.strokePath()
        }
        let title = NSAttributedString(string: "Cocoa-Way", attributes: [
            .font: NSFont.systemFont(ofSize: 26, weight: .semibold),
            .kern: -0.55, .foregroundColor: NSColor.white])
        title.draw(at: NSPoint(x: -46, y: -title.size().height / 2))
    }
}
