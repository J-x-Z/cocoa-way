import Foundation
import ImageIO
import UniformTypeIdentifiers

// Read only the VMM's exported RAMFB, never the host display.
@main enum Frame {
    static func main() {
        do {
            let directory = URL(fileURLWithPath: FileManager.default.currentDirectoryPath, isDirectory: true)
            let surface = try BridgeSurface(path: directory.appendingPathComponent("display.fb").path)
            guard let frame = try surface.readFrame(), let image = frame.makeImage() else { exit(3) }
            let target = directory.appendingPathComponent("frame-\(frame.sequence).png")
            if !FileManager.default.fileExists(atPath: target.path) {
                guard let dest = CGImageDestinationCreateWithURL(target as CFURL, UTType.png.identifier as CFString, 1, nil)
                else { exit(1) }
                CGImageDestinationAddImage(dest, image, nil)
                guard CGImageDestinationFinalize(dest) else { exit(1) }
            }
            print("\(frame.sequence) \(frame.width) \(frame.height)")
        } catch BridgeSurface.Failure.incomplete {
            exit(3)
        } catch {
            FileHandle.standardError.write(Data("RAMFB: \(error)\n".utf8))
            exit(1)
        }
    }
}
