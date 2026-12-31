#if VM_QA
import AppKit
import CryptoKit
import Virtualization

// Opt in twice: compile this test source and append --self-test to --run.
// Boot never sends input. The harness decides when the guest is ready.
@MainActor
final class VMQADriver: NSObject {
    static let shared = VMQADriver()
    private(set) static var enabled = false
    private var busy = false
    private var began = false
    private var receivedFrame = false

    static func arguments(_ args: [String]) -> [String] {
        guard args.first == "--run", args.count >= 4, args.last == "--self-test" else { return args }
        enabled = true
        return Array(args.dropLast())
    }

    func command(_ line: String, vm: VZVirtualMachine?, window: NSWindow?) {
        let words = line.split(separator: " ").dropFirst().map(String.init)
        let action = words.first ?? ""
        func reject(_ reason: String) {
            ProtocolIO.reportQA(["qa": action, "ok": false, "message": reason])
        }
        guard !busy else { return reject("Wait for the previous QA reply.") }
        guard let vm, let window, let view = window.contentView as? VZVirtualMachineView,
              view.virtualMachine === vm else { return reject("No attached VM console.") }
        busy = true
        Task { @MainActor in
            defer { busy = false }
            do {
                try check(view)
                var info: [String: Any] = [:]
                let args = Array(words.dropFirst())
                let numbers = args.compactMap(Int.init)
                switch (action, args.count) {
                case ("key", 1):
                    try await key(args[0], view)
                    info["sent"] = args[0]
                case ("guest", 1) where ["qa-refresh", "qa-pointer", "qa-ok", "poweroff"].contains(args[0]):
                    for character in args[0] {
                        try await key(String(character), view)
                        try await Task.sleep(nanoseconds: 35_000_000)
                    }
                    try await key("enter", view)
                    info["sent"] = args[0]
                case ("click", 2), ("drag", 4):
                    guard numbers.count == args.count else { throw WorkerError("Expected point coordinates.") }
                    try await pointer(numbers, view)
                    info["sent"] = numbers
                case ("resize", 2) where numbers.count == 2:
                    info = try await resize(numbers[0], numbers[1], view, window, vm)
                case ("frame", 0), ("png", 0):
                    info = try await capture(view, png: action == "png")
                case ("test", 0):
                    let size = view.bounds.size
                    let width = size.width > 800 ? 800 : 960
                    info = try await resize(width, width * 5 / 8, view, window, vm)
                    window.performClose(nil)
                    guard !window.isVisible, vm.state == .running else {
                        throw WorkerError("Closing the console did not hide the live VM.")
                    }
                    Worker.shared.command("show")
                    try check(view)
                    info["reopened"] = true
                    try await key("tab", view)
                    try await pointer([100, 100], view)
                    try await pointer([110, 110, 200, 180], view)
                    info["sent"] = ["tab", "click", "drag"]
                case ("info", 0):
                    info["key_window"] = window.isKeyWindow
                    info["view_first_responder"] = window.firstResponder === view
                    info["captures_system_keys"] = view.capturesSystemKeys
                default: throw WorkerError("Invalid QA command or arguments.")
                }
                info["qa"] = action
                info["ok"] = true
                info["points"] = dimensions(view.bounds.size)
                if #available(macOS 14, *), let display = vm.graphicsDevices.first?.displays.first {
                    info["display_pixels"] = dimensions(display.sizeInPixels)
                }
                ProtocolIO.reportQA(info)
            } catch {
                reject(error.localizedDescription)
            }
        }
    }

    private func check(_ view: VZVirtualMachineView) throws {
        guard let window = view.window, window.contentView === view, window.isVisible,
              !window.isMiniaturized, !NSApp.isHidden, view.virtualMachine?.state == .running else {
            throw WorkerError("QA requires the running worker's visible VM view.")
        }
    }

    private func dimensions(_ size: CGSize) -> [Int] {
        [Int(size.width.rounded()), Int(size.height.rounded())]
    }

    private func resize(_ width: Int, _ height: Int, _ view: VZVirtualMachineView,
                        _ window: NSWindow, _ vm: VZVirtualMachine) async throws -> [String: Any] {
        guard (480...1920).contains(width), (300...1200).contains(height) else {
            throw WorkerError("Resize range: 480...1920 by 300...1200 points.")
        }
        let before = dimensions(view.bounds.size)
        var priorPixels: [Int]?
        began = false
        receivedFrame = false
        if #available(macOS 14, *), let display = vm.graphicsDevices.first?.displays.first {
            priorPixels = dimensions(display.sizeInPixels)
            display.addObserver(self)
        }
        defer {
            if #available(macOS 14, *) { vm.graphicsDevices.first?.displays.first?.removeObserver(self) }
        }
        window.setContentSize(NSSize(width: width, height: height))
        for _ in 0..<80 {
            try await Task.sleep(nanoseconds: 50_000_000)
            try check(view)
            if receivedFrame || priorPixels == nil || before == [width, height] { break }
        }
        guard dimensions(view.bounds.size) == [width, height] else {
            throw WorkerError("The VM view did not reach the requested size.")
        }
        var info: [String: Any] = ["previous_points": before]
        if #available(macOS 14, *), let previous = priorPixels,
           let display = vm.graphicsDevices.first?.displays.first {
            info["previous_display_pixels"] = previous
            info["frame_arrived"] = receivedFrame && dimensions(display.sizeInPixels) != previous
        }
        return info
    }
}

private extension VMQADriver {
    // Physical ANSI key codes. No event is posted to AppKit or the system.
    static let codes: [String: UInt16] = [
        "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8,
        "v": 9, "b": 11, "q": 12, "w": 13, "e": 14, "r": 15, "y": 16, "t": 17,
        "1": 18, "2": 19, "3": 20, "4": 21, "6": 22, "5": 23, "9": 25, "7": 26,
        "-": 27, "8": 28, "0": 29, "o": 31, "u": 32, "i": 34, "p": 35,
        "enter": 36, "l": 37, "j": 38, "k": 40, "n": 45, "m": 46, "tab": 48,
        ",": 43, "/": 44, ".": 47, "space": 49, "backspace": 51, "esc": 53
    ]

    func key(_ name: String, _ view: VZVirtualMachineView) async throws {
        try check(view)
        let ctrl = name == "ctrl-c"
        let token = ctrl ? "c" : name
        guard let code = Self.codes[token], let window = view.window else {
            throw WorkerError("Unsupported QA key.")
        }
        let text = ["enter": "\r", "tab": "\t", "space": " ", "esc": "\u{1b}",
                    "backspace": "\u{7f}"][token] ?? token
        func event(_ type: NSEvent.EventType, _ control: Bool) throws -> NSEvent {
            let modifier = type == .flagsChanged
            // Include the device-specific left Control bit (NX_DEVICELCTLKEYMASK).
            let flags = NSEvent.ModifierFlags.control.union(.init(rawValue: 0x1))
            guard let event = NSEvent.keyEvent(
                with: type, location: .zero, modifierFlags: control ? flags : [],
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                context: nil, characters: modifier ? "" : (control ? "\u{03}" : text),
                charactersIgnoringModifiers: modifier ? "" : text, isARepeat: false,
                keyCode: modifier ? 59 : code
            ) else { throw WorkerError("Could not construct a view key event.") }
            return event
        }
        let press = ctrl ? try event(.flagsChanged, true) : nil
        let down = try event(.keyDown, ctrl)
        let up = try event(.keyUp, ctrl)
        let release = ctrl ? try event(.flagsChanged, false) : nil
        if let press { view.flagsChanged(with: press) }
        view.keyDown(with: down)
        defer {
            view.keyUp(with: up)
            if let release { view.flagsChanged(with: release) }
        }
        try await Task.sleep(nanoseconds: 25_000_000)
    }

    func pointer(_ coordinates: [Int], _ view: VZVirtualMachineView) async throws {
        try check(view)
        guard let window = view.window else { throw WorkerError("Missing console.") }
        func point(_ offset: Int) throws -> NSPoint {
            let x = CGFloat(coordinates[offset]) + 0.5
            let y = CGFloat(coordinates[offset + 1]) + 0.5
            let bounds = view.bounds
            guard x > 0, y > 0, x < bounds.width, y < bounds.height else {
                throw WorkerError("Coordinates must be inside the VM view, from its top left.")
            }
            let local = NSPoint(x: bounds.minX + x, y: view.isFlipped ? bounds.minY + y : bounds.maxY - y)
            return view.convert(local, to: nil)
        }
        let start = try point(0)
        let drag = coordinates.count == 4
        let end = drag ? try point(2) : start
        func event(_ type: NSEvent.EventType, at location: NSPoint) throws -> NSEvent {
            guard let event = NSEvent.mouseEvent(
                with: type, location: location, modifierFlags: [],
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                context: nil, eventNumber: 1, clickCount: type == .mouseMoved ? 0 : 1,
                pressure: type == .leftMouseDown || type == .leftMouseDragged ? 1 : 0
            ) else { throw WorkerError("Could not construct a view mouse event.") }
            return event
        }
        view.mouseMoved(with: try event(.mouseMoved, at: start))
        view.mouseDown(with: try event(.leftMouseDown, at: start))
        var position = start
        var released = false
        defer {
            if !released, let up = try? event(.leftMouseUp, at: position) { view.mouseUp(with: up) }
        }
        if drag {
            for i in 1...10 {
                try await Task.sleep(nanoseconds: 25_000_000)
                try check(view)
                let t = CGFloat(i) / 10
                position = NSPoint(x: start.x + t * (end.x - start.x), y: start.y + t * (end.y - start.y))
                view.mouseDragged(with: try event(.leftMouseDragged, at: position))
            }
        }
        try await Task.sleep(nanoseconds: 30_000_000)
        view.mouseUp(with: try event(.leftMouseUp, at: position))
        released = true
    }
}

private extension VMQADriver {
    // AppKit may omit GPU-backed contents. A blank cache is not evidence of a
    // blank guest. Never fall back to a display or WindowServer capture.
    func capture(_ view: VZVirtualMachineView, png: Bool) async throws -> [String: Any] {
        let size = dimensions(view.convertToBacking(view.bounds).size)
        let width = size[0], height = size[1]
        guard (1...4096).contains(width), (1...3072).contains(height),
              let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height,
                  bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                  colorSpaceName: .deviceRGB, bytesPerRow: width * 4, bitsPerPixel: 32),
              let pixels = bitmap.bitmapData else {
            throw WorkerError("Cannot allocate a bounded VM view bitmap.")
        }
        bitmap.size = view.bounds.size
        memset(pixels, 0, bitmap.bytesPerRow * height)
        view.cacheDisplay(in: view.bounds, to: bitmap)
        guard let image = bitmap.cgImage else { throw WorkerError("VM view bitmap unavailable.") }
        let result = try await Task.detached(priority: .userInitiated) {
            guard let bytes = image.dataProvider?.data as Data?, image.bitsPerPixel == 32,
                  bytes.count == width * height * 4 else {
                throw WorkerError("Could not read VM view pixels.")
            }
            let varied = bytes.withUnsafeBytes { (raw: UnsafeRawBufferPointer) -> Bool in
                let pixels = raw.bindMemory(to: UInt32.self)
                // Ignore transparent pixels and the outer border of the view.
                var first: UInt32?
                for y in (height / 20)..<(height - height / 20) {
                    for x in (width / 20)..<(width - width / 20) {
                        let pixel = pixels[y * width + x]
                        if pixel >> 24 == 0 { continue }
                        let rgb = pixel & 0x00ffffff
                        if let first, first != rgb { return true }
                        first = rgb
                    }
                }
                return false
            }
            let digest = SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined()
            var encoded: String?
            if png {
                guard let data = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]),
                      data.count <= 16 * 1024 * 1024 else {
                    throw WorkerError("PNG unavailable or over 16 MiB. Resize the console first.")
                }
                encoded = data.base64EncodedString()
            }
            return (varied, digest, encoded)
        }.value
        var info: [String: Any] = ["source": "view_cache", "pixels": size, "sha256": result.1,
                                   "frame": result.0 ? "nonuniform" : "inconclusive"]
        info["png_base64"] = result.2
        return info
    }
}

@available(macOS 14, *)
extension VMQADriver: @preconcurrency VZGraphicsDisplayObserver {
    func displayDidBeginReconfiguration(_ display: VZGraphicsDisplay) {
        began = true
        receivedFrame = false
    }

    func displayDidEndReconfiguration(_ display: VZGraphicsDisplay) {
        receivedFrame = began
    }
}
#endif
