import AppKit

/// Only launched by test-hvf.py against a fresh, disposable EFI application.
/// Send fixed NSEvents to this view directly, never to the user's desktop.
@main @MainActor final class BoardTest: NSObject {
    private let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 640, height: 400),
                                  styleMask: [.titled, .resizable], backing: .buffered, defer: false)
#if CW_PHYSICAL_KEYS
    private let view = ConsoleView(physicalKeys: true)
#else
    private let view = ConsoleView(physicalKeys: false)
#endif
    private let deadline = DispatchTime.now() + .seconds(24)
    private var surface: BridgeSurface?
    private var stage = 0
    private var observations = [[String: Int]]()

    static func main() throws {
        guard CommandLine.arguments.count == 1 else { exit(2) }
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        let board = BoardTest()
        try board.start()
        withExtendedLifetime(board) { app.run() }
    }

    private func start() throws {
        let channel = try BridgeCommands(path: FileManager.default.currentDirectoryPath + "/input.ctl")
        view.emit = { lines in
            do { try channel.send(lines) } catch { Self.fail("command: \(error)") }
        }
        window.title = "Cocoa-Way · ARM64 EFI"
        window.ignoresMouseEvents = true
        window.contentView = view
        window.center()
        window.orderFrontRegardless()
        view.setActive(true)
        Timer.scheduledTimer(timeInterval: 1.0 / 30, target: self, selector: #selector(tick),
                             userInfo: nil, repeats: true).tolerance = 0.004
    }

    private static func fail(_ message: String) -> Never {
        FileHandle.standardError.write(Data("console test failed: \(message)\n".utf8))
        exit(1)
    }

    @objc private func tick() {
        guard .now() < deadline else { Self.fail("timeout at stage \(stage)") }
        do {
            if surface == nil {
                surface = try BridgeSurface(path: FileManager.default.currentDirectoryPath + "/display.fb")
            }
            guard let frame = try surface?.readFrame(after: view.sequence) else { return }
            try view.accept(frame)
            view.displayIfNeeded()
            guard view.lastDrawn == frame.sequence else { return }
            let colors = [0x4389ee, 0x18bbad, 0xf1b045, 0x78d491]
            func pixel(_ x: Int, _ y: Int) -> Int {
                let p = y * frame.stride + x * 4
                return Int(frame.pixels[p]) | Int(frame.pixels[p + 1]) << 8 | Int(frame.pixels[p + 2]) << 16
            }
            guard frame.width >= 640, frame.height >= 480,
                  pixel(12, 12) == 0x101924,
                  pixel(frame.width/2, frame.height/2) == colors[stage] else { return }
            for i in 0..<4 {
                let stripe = pixel((5 + i * 2) * frame.width / 16, frame.height * 11 / 16 + 5)
                guard stripe == (i <= stage ? colors[stage] : 0x24364d) else { return }
            }
            let r = view.imageRect
            guard !r.isEmpty, view.bounds.insetBy(dx: -0.01, dy: -0.01).contains(r),
                  abs(r.width / r.height - CGFloat(frame.width) / CGFloat(frame.height)) < 0.001 else {
                Self.fail("incorrect image placement")
            }
            observations.append(["stage": stage, "width": frame.width, "height": frame.height,
                                 "view_width": Int(view.bounds.width), "view_height": Int(view.bounds.height),
                                 "sequence": Int(truncatingIfNeeded: frame.sequence)])
            let codes: [UInt16] = [0, 6, 36]
            if stage == codes.count {
                view.setActive(false)
                let result = try JSONSerialization.data(withJSONObject: observations, options: .sortedKeys)
                FileHandle.standardOutput.write(result)
                exit(0)
            }
            for down in [true, false] {
                guard let event = NSEvent.keyEvent(with: down ? .keyDown : .keyUp,
                        location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                        windowNumber: window.windowNumber, context: nil, characters: "",
                        charactersIgnoringModifiers: "", isARepeat: false, keyCode: codes[stage]) else {
                    Self.fail("NSEvent")
                }
                if down { view.keyDown(with: event) } else { view.keyUp(with: event) }
            }
            window.setContentSize(stage == 0 ? NSSize(width: 560, height: 460) : NSSize(width: 720, height: 340))
            stage += 1
        } catch BridgeSurface.Failure.io(ENOENT) where surface == nil {
            return
        } catch BridgeSurface.Failure.incomplete {
            return
        } catch { Self.fail("stage \(stage): \(error)") }
    }
}
