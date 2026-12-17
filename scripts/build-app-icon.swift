// Run from the repository root after changing the source artwork:
// swift scripts/build-app-icon.swift
import AppKit
import Foundation

let fm = FileManager.default
let assets = URL(fileURLWithPath: fm.currentDirectoryPath).appendingPathComponent("assets")
let source = assets.appendingPathComponent("icon.png")
guard let original = NSImage(contentsOf: source),
      let image = original.cgImage(forProposedRect: nil, context: nil, hints: nil),
      image.width == 1024, image.height == 1024 else {
    fatalError("Expected a 1024-pixel assets/icon.png")
}

let iconset = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".iconset")
try fm.createDirectory(at: iconset, withIntermediateDirectories: false)
defer { try? fm.removeItem(at: iconset) }

// The blue tile is inset in an opaque ivory canvas. Clip to the tile, not the
// canvas edges. Keep the standard outer padding transparent at every scale.
for points in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let side = points * scale
        let ctx = CGContext(data: nil, width: side, height: side, bitsPerComponent: 8,
            bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        let factor = CGFloat(side) / 1024
        ctx.scaleBy(x: factor, y: factor)
        ctx.clear(CGRect(x: 0, y: 0, width: 1024, height: 1024))
        let tile = CGRect(x: 100, y: 100, width: 824, height: 824)
        ctx.addPath(CGPath(roundedRect: tile, cornerWidth: 190, cornerHeight: 190, transform: nil))
        ctx.clip()
        ctx.interpolationQuality = .high
        ctx.draw(image, in: CGRect(x: -1, y: 9, width: 1024, height: 1014))
        let suffix = scale == 1 ? "" : "@2x"
        let name = "icon_\(points)x\(points)\(suffix).png"
        let bitmap = NSBitmapImageRep(cgImage: ctx.makeImage()!)
        precondition(bitmap.colorAt(x: 0, y: 0)?.alphaComponent == 0)
        precondition(bitmap.colorAt(x: side / 2, y: side / 2)?.alphaComponent == 1)
        let data = bitmap.representation(using: .png, properties: [:])!
        try data.write(to: iconset.appendingPathComponent(name))
    }
}

let tool = Process()
tool.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
tool.arguments = ["-c", "icns", iconset.path, "-o", assets.appendingPathComponent("AppIcon.icns").path]
try tool.run()
tool.waitUntilExit()
if tool.terminationStatus != 0 { throw CocoaError(.fileWriteUnknown) }
