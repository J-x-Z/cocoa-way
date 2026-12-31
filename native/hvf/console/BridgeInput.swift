import CoreGraphics
import Foundation

/// One instance per local view. Enable only while the view owns input in the key
/// window. Deliver returned BRIDGEVM_INPUT_CONTROL lines in order, adding one LF each.
struct BridgeInput {
    enum Pointer {
        case move, down(Int), up(Int), scroll(Int) // AppKit button number; vertical notches
    }

    private enum Action {
        case hold(String)
        case tap(UInt8)
    }

    // Mac virtual key -> USB keyboard usage and the unpatched probe's action.
    // Only the guest agent accepts bare "down:w"; stock xHCI needs a tap.
    private static let keys: [UInt16: (usage: UInt8, action: Action)] = {
        var keys: [UInt16: (UInt8, Action)] = [
            36: (0x28, .hold("enter")), 76: (0x28, .hold("enter")),
            53: (0x29, .hold("esc")), 51: (0x2a, .hold("backspace")),
            48: (0x2b, .hold("tab")), 49: (0x2c, .hold("space")),
            27: (0x2d, .tap(0x2d)), 24: (0x2e, .tap(0x3d)),
            33: (0x2f, .tap(0x5b)), 30: (0x30, .tap(0x5d)),
            42: (0x31, .tap(0x5c)), 41: (0x33, .tap(0x3b)),
            39: (0x34, .tap(0x27)), 50: (0x35, .tap(0x60)),
            43: (0x36, .tap(0x2c)), 47: (0x37, .tap(0x2e)), 44: (0x38, .tap(0x2f)),
            105: (0x46, .hold("printscreen")), 114: (0x49, .hold("insert")),
            115: (0x4a, .hold("home")), 116: (0x4b, .hold("pageup")),
            117: (0x4c, .hold("delete")), 119: (0x4d, .hold("end")),
            121: (0x4e, .hold("pagedown")), 124: (0x4f, .hold("right")),
            123: (0x50, .hold("left")), 125: (0x51, .hold("down")),
            126: (0x52, .hold("up")), 10: (0x64, .hold("isobackslash"))
        ]
        let positions: [UInt16] = [
            0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15,
            1, 17, 32, 9, 13, 7, 16, 6, 18, 19, 20, 21, 23, 22, 26, 28, 25, 29
        ]
        for (index, byte) in "abcdefghijklmnopqrstuvwxyz1234567890".utf8.enumerated() {
            keys[positions[index]] = (0x04 + UInt8(index), .tap(byte))
        }
        let functions: [UInt16] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111]
        for (index, code) in functions.enumerated() {
            keys[code] = (0x3a + UInt8(index), .hold("f\(index + 1)"))
        }
        return keys
    }()

    // NSEvent.ModifierFlags.rawValue, aggregated across left and right sides.
    private static let modifiers: [(flag: UInt, usage: UInt8, name: String)] = [
        (1 << 20, 0xe3, "win"), (1 << 18, 0xe0, "ctrl"),
        (1 << 19, 0xe2, "alt"), (1 << 17, 0xe1, "shift")
    ]
    private let physicalKeys: Bool
    private var active = false
    private var pressed: [(code: UInt16?, usage: UInt8, name: String?)] = []
    private var drag: (button: Int, position: String)?

    /// Opt in only for a probe built with patches/keyboard.patch. The control
    /// file has no capability handshake, so keep the wire mode fixed per view.
    init(physicalKeys: Bool = false) {
        self.physicalKeys = physicalKeys
    }

    /// Local press order, including modifiers and positions that can only tap on the wire.
    var pressedUsages: [UInt8] { pressed.map { $0.usage } }

    mutating func setActive(_ active: Bool) -> [String] {
        self.active = active
        guard !active else { return [] }
        var lines: [String] = []
        if let drag { lines.append("POINTER release:\(drag.position)") }
        drag = nil
        for key in pressed.reversed() {
            if let name = key.name { lines.append("KEY up:\(name)") }
        }
        pressed.removeAll(keepingCapacity: true)
        return lines
    }

    /// Call on flagsChanged. Separate holds let modifiers change mid-key or mid-drag.
    mutating func flagsChanged(_ flags: UInt) -> [String] {
        guard active else { return [] }
        var lines: [String] = []
        for mod in Self.modifiers.reversed() where flags & mod.flag == 0 {
            if let index = pressed.firstIndex(where: { $0.usage == mod.usage }) {
                pressed.remove(at: index)
                lines.append("KEY up:\(mod.name)")
            }
        }
        for mod in Self.modifiers where flags & mod.flag != 0 {
            guard pressed.count < 6, !pressed.contains(where: { $0.usage == mod.usage }) else { continue }
            pressed.append((nil, mod.usage, mod.name))
            lines.append("KEY down:\(mod.name)")
        }
        return lines
    }

    mutating func key(_ code: UInt16, down: Bool, flags: UInt? = nil, isRepeat: Bool = false) -> [String] {
        guard active, !isRepeat, let key = Self.keys[code] else { return [] }
        var lines: [String] = []
        if !down {
            guard let index = pressed.firstIndex(where: { $0.code == code }) else { return [] }
            if let name = pressed.remove(at: index).name { lines.append("KEY up:\(name)") }
        }
        if let flags { lines += flagsChanged(flags) }
        // The probe limits its held list to six entries, including bare modifiers.
        guard down, pressed.count < 6, !pressed.contains(where: { $0.usage == key.usage }) else { return lines }
        let name: String
        switch key.action {
        case .hold(let token):
            name = token
        case .tap where physicalKeys:
            name = String(format: "hid-%02x", key.usage)
        case .tap(let byte):
            pressed.append((code, key.usage, nil))
            lines.append("KEY text-hex:\(String(byte, radix: 16))")
            return lines
        }
        pressed.append((code, key.usage, name))
        lines.append("KEY down:\(name)")
        return lines
    }

    /// Point and displayed image rect must share a coordinate space. Pass view.isFlipped
    /// for view coordinates, or leave false for AppKit window coordinates.
    mutating func pointer(_ action: Pointer, at point: CGPoint, in image: CGRect,
                          flipped: Bool = false, flags: UInt? = nil) -> [String] {
        guard active else { return [] }
        let position = Self.position(point, in: image, flipped: flipped, clamp: drag != nil)
        let line: String
        switch action {
        case .down(let button):
            guard let position, drag == nil, button == 0 || button == 1 else { return [] }
            drag = (button, position)
            line = "POINTER \(button == 0 ? "press" : "right-press"):\(position)"
        case .up(let button):
            guard let held = drag, held.button == button else { return [] }
            drag = nil
            line = "POINTER release:\(position ?? held.position)"
        case .move:
            guard let position else { return [] }
            drag?.position = position
            line = "POINTER move:\(position)"
        case .scroll(let steps):
            guard let position, steps != 0 else { return [] }
            drag?.position = position
            line = "POINTER scroll:\(max(-127, min(127, steps)))@\(position)"
        }
        return (flags.map { flagsChanged($0) } ?? []) + [line]
    }

    private static func position(_ point: CGPoint, in image: CGRect, flipped: Bool, clamp: Bool) -> String? {
        guard image.size.width.isFinite, image.size.height.isFinite,
              image.size.width > 0, image.size.height > 0 else { return nil }
        let x = (point.x - image.origin.x) / image.size.width
        let y = (point.y - image.origin.y) / image.size.height
        guard x.isFinite, y.isFinite, clamp || (0...1).contains(x) && (0...1).contains(y) else { return nil }
        func axis(_ v: CGFloat) -> Int { Int((max(0, min(1, v)) * 32767).rounded()) }
        return "\(axis(x))x\(axis(flipped ? y : 1 - y))"
    }
}
