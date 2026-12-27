import AppKit
import Darwin
import QuartzCore

private func report(_ message: String) {
    FileHandle.standardError.write(Data("WindowsConsole: \(message)\n".utf8))
}

// Match winarm_lab.py's private run directories. Neither endpoint is a CLI option.
private struct WindowsRun: Sendable {
    let directory: String
    let device: dev_t

    init() throws {
        let cwd = FileManager.default.currentDirectoryPath
        // The launcher builds the tool under the same target as the private run.
        // Bind both sides, rather than trusting a cwd suffix or an environment override.
        guard let tool = Bundle.main.executableURL, tool.lastPathComponent == "WindowsConsole",
              tool.resolvingSymlinksInPath().path == tool.path, geteuid() != 0 else {
            throw BridgeSurface.Failure.unsafeFile
        }
        let scratch = tool.deletingLastPathComponent()
        let target = scratch.deletingLastPathComponent()
        let tree = target.deletingLastPathComponent()
        let work = tree.deletingLastPathComponent()
        let mount = work.deletingLastPathComponent()
        let root = target.path + "/"
        guard target.lastPathComponent == "target", work.lastPathComponent == "work",
              mount.deletingLastPathComponent().path == "/Volumes",
              scratch.lastPathComponent.range(of: #"^windows-console-[a-z0-9_]{8}\z"#,
                                              options: .regularExpression) != nil,
              cwd.hasPrefix(root), String(cwd.dropFirst(root.count)).range(
                of: #"^winarm-[A-Za-z0-9][A-Za-z0-9_-]{0,47}/runs/[0-9]{6}\z"#,
                options: .regularExpression) != nil else {
            throw BridgeSurface.Failure.unsafeFile
        }
        let run = URL(fileURLWithPath: cwd, isDirectory: true)
        let flags = try mount.resourceValues(forKeys: [.volumeURLKey, .volumeIsInternalKey,
                                                        .volumeIsLocalKey, .volumeIsReadOnlyKey])
        var here = stat(), volume = stat(), parent = stat()
        guard let actualMount = flags.allValues[.volumeURLKey] as? URL,
              actualMount.path == mount.path, flags.volumeIsInternal == false,
              flags.volumeIsLocal == true, flags.volumeIsReadOnly == false,
              run.resolvingSymlinksInPath().path == cwd, lstat("/Volumes", &parent) == 0,
              lstat(mount.path, &volume) == 0, volume.st_dev != parent.st_dev else {
            throw BridgeSurface.Failure.unsafeFile
        }
        let runs = run.deletingLastPathComponent()
        for dir in [tree, target, scratch, runs.deletingLastPathComponent(), runs, run] {
            guard lstat(dir.path, &here) == 0, here.st_dev == volume.st_dev, here.st_uid == geteuid(),
                  here.st_mode & S_IFMT == S_IFDIR, here.st_mode & 0o022 == 0,
                  dir == tree || dir == target || here.st_mode & 0o7777 == 0o700 else {
                throw BridgeSurface.Failure.unsafeFile
            }
        }
        guard lstat(tool.path, &here) == 0, here.st_dev == volume.st_dev, here.st_uid == geteuid(),
              here.st_mode & S_IFMT == S_IFREG, here.st_nlink == 1, here.st_mode & 0o022 == 0 else {
            throw BridgeSurface.Failure.unsafeFile
        }
        directory = cwd
        device = here.st_dev
    }

    enum Endpoint: String { case display = "display.fb", input = "input.ctl" }

    func path(_ endpoint: Endpoint) throws -> String {
        let name = directory + "/" + endpoint.rawValue
        var file = stat()
        guard lstat(name, &file) == 0 else { throw BridgeSurface.Failure.io(errno) }
        guard file.st_dev == device, file.st_uid == geteuid(), file.st_nlink == 1,
              file.st_mode & S_IFMT == S_IFREG, file.st_mode & 0o7777 == 0o600 else {
            throw BridgeSurface.Failure.unsafeFile
        }
        return name
    }

    // Keep the same handle even for an unpublished or racing frame.
    typealias Sample = (surface: BridgeSurface?, frame: BridgeSurface.Frame?)

    func sample(using opened: BridgeSurface?, after sequence: UInt64?, live: Bool = false,
                demand: Bool = false) throws -> Sample {
        var surface = opened
        do {
            if surface == nil { surface = try BridgeSurface(path: path(.display), interactive: live) }
            if live && demand { try surface?.requestFrame() }
            return (surface, try surface?.readFrame(after: sequence))
        } catch BridgeSurface.Failure.io(ENOENT) where surface == nil {
            return (nil, nil)
        } catch BridgeSurface.Failure.incomplete {
            return (surface, nil)
        }
    }
}

/// Notification bytes are hints. Read the newest complete framebuffer, never
/// make a frame queue out of them, and fall back to the display link on EOF.
@MainActor private final class FrameSignal {
    private let source: DispatchSourceRead

    init(_ fd: Int32, wake: @escaping @MainActor () -> Void) throws {
        try InputSocket.prepare(fd, variable: "CW_CONSOLE_NOTIFY_FD")
        let source = DispatchSource.makeReadSource(fileDescriptor: fd, queue: .main)
        self.source = source
        source.setCancelHandler { _ = Darwin.close(fd) }
        source.setEventHandler { [weak self] in
            var bytes = [UInt8](repeating: 0, count: 1024)
            let n = Darwin.read(fd, &bytes, 1024)
            if n > 0 {
                wake()
            } else if n == 0 || (errno != EAGAIN && errno != EINTR) {
                self?.source.cancel()
            }
        }
        source.resume()
    }

    deinit { source.cancel() }
}

@main @MainActor final class WindowsConsole: NSObject, NSApplicationDelegate, NSWindowDelegate {
    static func main() {
        let args = CommandLine.arguments.dropFirst()
        var physical = args.elementsEqual(["--physical"])
        #if WINDOWS_LAB_QA
        if args.elementsEqual(["--physical", "--qa"]) && isatty(STDIN_FILENO) == 1 { physical = true }
        #endif
        guard args.isEmpty || physical || args.elementsEqual(["--preview"]) else {
            report("usage: WindowsConsole [--preview | --physical]")
            exit(2)
        }
        let parent = getppid()
        guard parent > 1 else { exit(1) }
        do {
            let run = try WindowsRun()
            if args.elementsEqual(["--preview"]) {
                try preview(run, parent: parent)
                return
            }
            let app = NSApplication.shared
            app.setActivationPolicy(.regular)
            let console = WindowsConsole(run: run, parent: parent, physical: physical)
            app.delegate = console
            withExtendedLifetime(console) { app.run() }
        } catch {
            report("\(error)")
            exit(1)
        }
    }

    // Draw through the same view, without a window, activation or a control handle.
    private static func preview(_ run: WindowsRun, parent: pid_t) throws {
        let deadline = DispatchTime.now() + .seconds(10)
        var surface: BridgeSurface?
        while getppid() == parent && DispatchTime.now() < deadline {
            let sample = try run.sample(using: surface, after: nil)
            surface = sample.surface
            guard let frame = sample.frame else {
                usleep(50_000)
                continue
            }
            let width = min(frame.width, 1280), height = min(frame.height, 800)
            guard let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8,
                                          bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
                                          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else {
                throw BridgeSurface.Failure.invalidGeometry
            }
            let view = ConsoleView(frame: NSRect(x: 0, y: 0, width: width, height: height))
            try view.accept(frame)
            NSGraphicsContext.saveGraphicsState()
            defer { NSGraphicsContext.restoreGraphicsState() }
            NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
            view.draw(view.bounds)
            guard let drawn = view.lastDrawn, drawn == frame.sequence else {
                report("preview did not draw the supplied frame")
                exit(1)
            }
            print(#"{"lastDrawn":\#(drawn),"width":\#(frame.width),"height":\#(frame.height)}"#)
            return
        }
        report(getppid() == parent ? "timed out waiting for display.fb" : "parent exited")
        exit(1)
    }

    private let run: WindowsRun
    private var surface: BridgeSurface?
    private let parent: pid_t
    private let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1024, height: 640),
                                  styleMask: [.titled, .closable, .miniaturizable, .resizable],
                                  backing: .buffered, defer: false)
    private let view: ConsoleView
    private let physical: Bool
    private var metal: WindowMetal?
    private var signalSource: FrameSignal?
    private var pendingFrame = false
    #if WINDOWS_LAB_QA
    private var trial: CursorTrial?
    #endif
    private let status = NSTextField(wrappingLabelWithString: "")
    private let deadline = DispatchTime.now() + .seconds(60)
    private let brandingDeadline = DispatchTime.now() + .seconds(600)
    private let reader = DispatchQueue(label: "cocoa-way.windows.display", qos: .userInitiated)
    private let termination = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
    private var reading = false
    private var refresh: CADisplayLink?
    private var cadence = ScanoutCadence()
    private var active = false
    private var closing = false
    private var failed = false

    private init(run: WindowsRun, parent: pid_t, physical: Bool) {
        self.physical = physical
        view = ConsoleView(physicalKeys: physical)
        self.run = run
        self.parent = parent
        super.init()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        signal(SIGTERM, SIG_IGN)
        termination.setEventHandler { [weak self] in self?.stop() }
        termination.resume()
        window.title = "Windows 11 ARM64 - Cocoa-Way"
        window.delegate = self
        window.isReleasedWhenClosed = false
        window.collectionBehavior = .fullScreenPrimary
        window.contentMinSize = NSSize(width: 480, height: 300)
        window.acceptsMouseMovedEvents = true
        window.contentView = view
        window.initialFirstResponder = view
        status.frame = view.bounds.insetBy(dx: 24, dy: 0)
        status.frame.size.height = 72
        status.frame.origin.y = view.bounds.midY - 36
        status.autoresizingMask = [.width, .minYMargin, .maxYMargin]
        status.alignment = .center
        status.font = .systemFont(ofSize: 16)
        status.textColor = .white
        status.drawsBackground = true
        status.backgroundColor = .black
        status.isHidden = true
        view.addSubview(status)
        view.overlay = BootMark.firmware.draw
        window.center()
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(view)
        if #available(macOS 14, *) { NSApp.activate() } else { NSApp.activate(ignoringOtherApps: true) }

        do {
            let environment = ProcessInfo.processInfo.environment
            if let raw = environment["CW_CONSOLE_NOTIFY_FD"] {
                guard let fd = Int32(raw), let input = environment["CW_CONSOLE_FD"], input != raw
                else { throw POSIXError(.EINVAL) }
                signalSource = try FrameSignal(fd) { [weak self] in
                    guard let self, !self.failed, !self.closing else { return }
                    if self.reading { self.pendingFrame = true }
                    else { self.sample(demand: false) }
                }
            }
            let writer: ([String]) throws -> Void
            if let raw = environment["CW_CONSOLE_FD"] {
                guard physical, let fd = Int32(raw) else { throw POSIXError(.EINVAL) }
                writer = try InputSocket(fd: fd).send
            } else {
                writer = try BridgeCommands(path: run.path(.input)).send
            }
            if let raw = environment["CW_CONSOLE_METAL"] {
                guard let depth = Int(raw), (1...2).contains(depth) else { throw POSIXError(.EINVAL) }
                metal = WindowMetal(view: view, fifoDepth: depth)
                if metal == nil { report("Metal unavailable; using Core Graphics") }
                #if WINDOWS_LAB_QA
                metal?.onPresented = { [weak self] sequence, time in
                    self?.trial?.presented(sequence, at: time)
                }
                #endif
            }
            let pipe = ConsoleInputPipe(write: writer) { [weak self] error in
                let detail = error.localizedDescription
                DispatchQueue.main.async { [weak self] in self?.fail("Cannot send guest input: \(detail)") }
            }
            view.emit = { [weak self] lines in
                guard !lines.isEmpty else { return }
                #if WINDOWS_LAB_QA
                self?.trial?.cancel()
                #endif
                pipe.enqueue(lines)
                self?.boost()
            }
            #if WINDOWS_LAB_QA
            if CommandLine.arguments.last == "--qa" {
                GuestQA.read(trial: { [weak self] responsive in
                    guard let self, !self.closing, !self.failed, self.view.sequence != nil,
                          self.window.occlusionState.contains(.visible), self.trial?.done != false else {
                        report("Pointer trial requires a visible, idle console")
                        return
                    }
                    self.trial = CursorTrial(active: responsive)
                    self.trial?.start { [weak self] lines, boost in
                        pipe.enqueue(lines)
                        if boost { self?.boost() }
                    }
                }) { [weak self] lines in
                    guard let self, !self.closing, !self.failed, self.view.sequence != nil else { return }
                    self.view.emit(lines)
                }
            }
            #endif
        } catch {
            fail("Cannot open private console: \(error)")
        }
        if #available(macOS 14, *) {
            let link = view.displayLink(target: self, selector: #selector(refreshTick))
            link.isPaused = true
            link.add(to: .main, forMode: .common)
            refresh = link
        }
        let timer = Timer(timeInterval: refresh == nil ? 1.0 / 30 : 0.1,
                          target: self, selector: #selector(tick),
                          userInfo: nil, repeats: true)
        timer.tolerance = 0.004
        RunLoop.main.add(timer, forMode: .common)
        boost()
    }

    private func boost() {
        guard !closing, !failed else { return }
        let now = CACurrentMediaTime()
        let wake = !cadence.demandsFrame(at: now) || refresh?.isPaused == true
        cadence.input(at: now)
        if wake {
            refresh?.isPaused = false
            sample(demand: true)
        }
    }

    @objc private func refreshTick(_ sender: CADisplayLink) {
        let now = CACurrentMediaTime()
        guard !closing, !failed, cadence.followsMotion(at: now),
              window.occlusionState.contains(.visible) else { sender.isPaused = true; return }
        sample(demand: cadence.demandsFrame(at: now))
    }

    @objc private func tick() {
        guard getppid() == parent else { stop(); return }
        guard !closing, !failed else { return }
        if view.sequence == nil && DispatchTime.now() >= deadline {
            fail("No complete frame in display.fb after 60 seconds.")
            return
        }
        if refresh?.isPaused != false { sample(demand: cadence.demandsFrame(at: CACurrentMediaTime())) }
    }

    private func sample(demand: Bool) {
        let sequence = view.sequence
        guard !reading, sequence == nil || window.occlusionState.contains(.visible) else { return }
        reading = true
        reader.async { [run, surface] in
            let result = Result { try run.sample(using: surface, after: sequence, live: true, demand: demand) }
            DispatchQueue.main.async { self.receive(result) }
        }
    }

    private func receive(_ result: Result<WindowsRun.Sample, Error>) {
        reading = false
        guard !closing, !failed else { return }
        defer {
            if pendingFrame && !failed {
                pendingFrame = false
                sample(demand: false)
            }
        }
        do {
            let sample = try result.get()
            surface = sample.surface
            guard let frame = sample.frame else { return }
            if DispatchTime.now() < brandingDeadline, let mark = BootMark.identify(frame) {
                view.overlay = mark.draw
            } else {
                view.overlay = nil
            }
            let useMetal = view.overlay == nil && metal?.isEnabled == true
            try view.accept(frame, redraw: !useMetal)
            let now = CACurrentMediaTime()
            cadence.received(at: now)
            if refresh?.isPaused == true, cadence.followsMotion(at: now), window.occlusionState.contains(.visible) {
                refresh?.isPaused = false
            }
            if useMetal {
                if metal?.present(frame) != true { view.needsDisplay = true }
            } else {
                metal?.clear()
            }
            #if WINDOWS_LAB_QA
            trial?.receive(frame)
            #endif
            status.isHidden = true
            updateFocus()
        } catch {
            fail("Cannot display Windows (display.fb): \(error)")
        }
    }

    private func updateFocus(_ enabled: Bool = true) {
        let next = enabled && !closing && !failed && view.sequence != nil && NSApp.isActive
            && window.isKeyWindow && window.firstResponder === view
        guard active != next else { return }
        active = next
        view.setActive(next)
    }

    private func fail(_ message: String) {
        guard !failed else { return }
        failed = true
        metal?.disable()
        report(message)
        updateFocus(false)
        status.stringValue = message
        status.isHidden = false
        DispatchQueue.main.asyncAfter(deadline: .now() + .seconds(5)) { self.stop() }
    }

    private func stop() {
        guard !closing else { return }
        closing = true
        refresh?.invalidate()
        signalSource = nil
        if let metal {
            report(metal.summary())
            metal.disable()
        }
        updateFocus(false)
        exit(failed ? 1 : 0)
    }

    func applicationDidBecomeActive(_ notification: Notification) { updateFocus() }
    func applicationWillResignActive(_ notification: Notification) { updateFocus(false) }
    func windowDidBecomeKey(_ notification: Notification) { updateFocus() }
    func windowDidResignKey(_ notification: Notification) { updateFocus(false) }
    func windowDidResize(_ notification: Notification) {
        view.needsDisplay = true
        metal?.resize()
    }
    func windowDidChangeBackingProperties(_ notification: Notification) { metal?.resize() }
    func windowDidChangeOcclusionState(_ notification: Notification) {
        metal?.setVisible(window.occlusionState.contains(.visible))
    }
    func windowDidMiniaturize(_ notification: Notification) { metal?.setVisible(false) }
    func windowDidDeminiaturize(_ notification: Notification) { metal?.setVisible(true) }
    func windowShouldClose(_ sender: NSWindow) -> Bool {
        // Closing the console must not interrupt Setup or strand a headless VM.
        updateFocus(false)
        sender.miniaturize(nil)
        return false
    }
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        window.deminiaturize(nil)
        window.makeKeyAndOrderFront(nil)
        return true
    }
    func applicationWillTerminate(_ notification: Notification) { updateFocus(false) }
}
