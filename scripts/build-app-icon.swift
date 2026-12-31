// From the source root: swift scripts/build-app-icon.swift [output-directory]
// The Finder fallback, preview installer and embedded mark share the same cutout.
import AppKit
import Foundation

let fm = FileManager.default
let assets = URL(fileURLWithPath: fm.currentDirectoryPath).appendingPathComponent("assets")
let document = assets.appendingPathComponent("AppIcon.icon")
let output = CommandLine.arguments.dropFirst().first.map { URL(fileURLWithPath: $0) } ?? assets
try fm.createDirectory(at: output, withIntermediateDirectories: true)

struct Icon: Decodable {
    struct Group: Decodable {
        struct Layer: Decodable {
            let file: String
            enum CodingKeys: String, CodingKey { case file = "image-name" }
        }
        let layers: [Layer]
    }
    let groups: [Group]
}

let model = try JSONDecoder().decode(Icon.self, from: Data(contentsOf: document.appendingPathComponent("icon.json")))
let files = model.groups.reversed().flatMap { $0.layers.reversed() }.map(\.file)
precondition(files == ["Inside.svg", "Fold.svg", "Edge.svg"], "Check the Dock layers after editing the icon")
let art = try files.map { name -> NSImage in
    let data = try Data(contentsOf: document.appendingPathComponent("Assets/" + name))
    guard let image = NSImage(data: data), image.size == NSSize(width: 1024, height: 1024) else {
        fatalError("Invalid artwork: \(name)")
    }
    return image
}

func raster(_ size: Int, draw: () -> Void) -> CGImage {
    let context = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8,
                            bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    context.clear(CGRect(x: 0, y: 0, width: size, height: size))
    context.interpolationQuality = .high
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
    draw()
    NSGraphicsContext.restoreGraphicsState()
    return context.makeImage()!
}

// The system may add a material plate to icon stacks. Composite only the
// original vector layers for the transparent distribution and the web mark.
let master = raster(1024) {
    for image in art {
        image.draw(in: NSRect(x: 0, y: 0, width: 1024, height: 1024))
    }
}
func write(_ image: CGImage, to url: URL) throws {
    let rep = NSBitmapImageRep(cgImage: image)
    let mid = image.width / 2
    for (x, y) in [(0,0), (mid,mid), (mid*3/2,mid)] {
        precondition(rep.colorAt(x:x, y:y)!.alphaComponent == 0, "Unexpected backplate")
    }
    precondition(rep.colorAt(x:image.width * 7 / 32, y:mid)!.alphaComponent > 0.9, "Empty mark")
    try rep.representation(using:.png, properties:[:])!.write(to:url, options:.atomic)
}
try write(master, to: output.appendingPathComponent("icon.png"))

let iconset = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".iconset")
try fm.createDirectory(at: iconset, withIntermediateDirectories: false)
defer { try? fm.removeItem(at: iconset) }
for points in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let side = points * scale
        // A small icon needs a bounded filter so the tips remain separated.
        let image = side == 1024 ? master : raster(side) {
            let edge = CGFloat(side)
            let inset = points <= 32 ? -edge / 32 : 0
            let bounds = CGRect(x: 0, y: 0, width: edge, height: edge).insetBy(dx: inset, dy: inset)
            let context = NSGraphicsContext.current!.cgContext
            if side == 16 {
                let sample = raster(32) {
                    let c = NSGraphicsContext.current!.cgContext
                    c.draw(master, in: bounds.applying(CGAffineTransform(scaleX: 2, y: 2)))
                }
                context.interpolationQuality = .low
                context.draw(sample, in: CGRect(x: 0, y: 0, width: edge, height: edge))
            } else {
                context.draw(master, in: bounds)
            }
        }
        let suffix = scale == 1 ? "" : "@2x"
        try write(image, to: iconset.appendingPathComponent("icon_\(points)x\(points)\(suffix).png"))
    }
}

let tool = Process()
tool.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
tool.arguments = ["-c", "icns", iconset.path, "-o", output.appendingPathComponent("AppIcon.icns").path]
try tool.run()
tool.waitUntilExit()
if tool.terminationStatus != 0 { throw CocoaError(.fileWriteUnknown) }
