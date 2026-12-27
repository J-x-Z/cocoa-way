import AppKit

// Pass a private, completed EDK2 lab scanout. No firmware or Microsoft
// imagery is stored as source data, and the file is opened read only.
@main enum BootMarkTest {
    static func main() throws {
        precondition(CommandLine.arguments.count == 2)
        let surface = try BridgeSurface(path: CommandLine.arguments[1])
        guard let original = try surface.readFrame() else { fatalError("no stable frame") }
        precondition(BootMark.identify(original) == .firmware)
        let stride = original.stride
        var pixels = Data(repeating: 0, count: stride * 800)
        func sample() -> BridgeSurface.Frame {
            BridgeSurface.Frame(sequence: 2, width: 1280, height: 800, stride: stride, pixels: pixels)
        }
        precondition(BootMark.identify(sample()) == nil)
        for y in 0..<58 {
            let a = (371 + y) * stride + 543 * 4
            let b = (277 + y) * stride + 544 * 4
            pixels.replaceSubrange(b..<(b + 772), with: original.pixels[a..<(a + 772)])
        }
        precondition(BootMark.identify(sample()) == .windows)
        pixels[280 * stride + 550 * 4] ^= 1
        precondition(BootMark.identify(sample()) == nil)
        pixels = Data([255])
        precondition(BootMark.identify(sample()) == nil)
        print("BootMark: EDK2, Windows relocation, mismatched and short frames passed")
    }
}
