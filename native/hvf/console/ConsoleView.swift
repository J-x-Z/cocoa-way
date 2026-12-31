import AppKit
import Darwin

/// The pinned engine consumes complete, LF-delimited records and compacts at 1 MiB.
/// Keep the descriptor local to one launch; never reopen a replaced input endpoint.
final class BridgeCommands {
    private let file: FileHandle
    private let path: String
    private var count: Int64 = 0

    init(path: String) throws {
        guard path.hasPrefix("/"), !path.utf8.contains(0) else { throw CocoaError(.fileWriteInvalidFileName) }
        let fd = open(path, O_WRONLY | O_APPEND | O_NOFOLLOW_ANY | O_CLOEXEC | O_NONBLOCK | O_NOCTTY)
        guard fd >= 0 else { throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO) }
        file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        self.path = path
        try check()
    }

    private func check() throws {
        var st = stat(), named = stat()
        guard fstat(file.fileDescriptor, &st) == 0,
              st.st_mode & S_IFMT == S_IFREG, st.st_nlink == 1, st.st_uid == geteuid(),
              st.st_mode & 0o077 == 0, lstat(path, &named) == 0,
              st.st_dev == named.st_dev, st.st_ino == named.st_ino else {
            throw CocoaError(.fileWriteNoPermission)
        }
        if count >= 1 << 20 && st.st_size == 0 { count = 0 }
        guard st.st_size == count else { throw CocoaError(.fileWriteNoPermission) }
    }

    func send(_ lines: [String]) throws {
        guard !lines.isEmpty else { return }
        guard lines.count <= 16, lines.allSatisfy({
            ($0.hasPrefix("KEY ") || $0.hasPrefix("POINTER ")) && $0.utf8.count <= 128 &&
                $0.utf8.allSatisfy { (32...126).contains($0) }
        }) else { throw CocoaError(.fileWriteInvalidFileName) }
        let bytes = Data((lines.joined(separator: "\n") + "\n").utf8)
        // Match the reader's LOCK_EX around read-through/truncate. Otherwise
        // its compaction could discard a key-up appended after the last read.
        let fd = file.fileDescriptor
        guard flock(fd, LOCK_EX) == 0 else { throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO) }
        defer { _ = flock(fd, LOCK_UN) }
        try check()
        guard count + Int64(bytes.count) <= 32 << 20 else { throw CocoaError(.fileWriteOutOfSpace) }
        try file.write(contentsOf: bytes)
        count += Int64(bytes.count)
    }
}

/// One outstanding writer. A blocked USB file must not hold the AppKit thread
/// or build up a queue of old mouse positions. Transition batches are barriers.
final class ConsoleInputPipe: @unchecked Sendable {
    private let queue = DispatchQueue(label: "cocoa-way.windows.input", qos: .userInteractive)
    private let gate = NSCondition()
    private let write: ([String]) throws -> Void
    private let report: (Error) -> Void
    private var pending: [String] = []
    private var draining = false
    private var failed = false

    init(write: @escaping ([String]) throws -> Void, report: @escaping (Error) -> Void) {
        self.write = write
        self.report = report
    }

    func enqueue(_ lines: [String]) {
        guard !lines.isEmpty else { return }
        precondition(lines.count <= 16)
        gate.lock()
        defer { gate.unlock() }
        if lines.count == 1, lines[0].hasPrefix("POINTER move:"),
           pending.last?.hasPrefix("POINTER move:") == true {
            pending[pending.count - 1] = lines[0]
            return
        }
        // Backpressure only after 256 unconsumed transitions. No lost key-up
        // or button-up, even on a temporarily stalled storage device.
        while !failed && pending.count + lines.count > 256 { gate.wait() }
        guard !failed else { return }
        pending.append(contentsOf: lines)
        if !draining {
            draining = true
            queue.async { self.drain() }
        }
    }

    private func drain() {
        while true {
            gate.lock()
            guard !pending.isEmpty else {
                draining = false
                gate.unlock()
                return
            }
            let lines = Array(pending.prefix(16))
            pending.removeFirst(lines.count)
            gate.signal()
            gate.unlock()
            do { try write(lines) }
            catch {
                gate.lock()
                failed = true
                pending.removeAll()
                gate.broadcast()
                gate.unlock()
                report(error)
                return
            }
        }
    }
}

/// RAMFB console only. This path makes no claims about GPU acceleration.
@MainActor final class ConsoleView: NSView {
    private var input = BridgeInput()
    private var image: CGImage?
    private(set) var sequence: UInt64?
    private(set) var lastDrawn: UInt64?
    private var scrollRemainder: CGFloat = 0
    var emit: ([String]) -> Void = { _ in }
    var overlay: ((CGRect) -> Void)?

    convenience init(physicalKeys: Bool) {
        self.init(frame: .zero)
        input = BridgeInput(physicalKeys: physicalKeys)
    }

    override var acceptsFirstResponder: Bool { true }
    override var isOpaque: Bool { true }

    func setActive(_ active: Bool) {
        scrollRemainder = 0
        emit(input.setActive(active))
    }

    var imageRect: CGRect {
        guard let image else { return .zero }
        let scale = min(bounds.width / CGFloat(image.width), bounds.height / CGFloat(image.height))
        let w = scale * CGFloat(image.width), h = scale * CGFloat(image.height)
        return CGRect(x: bounds.midX - w / 2, y: bounds.midY - h / 2, width: w, height: h)
    }

    func accept(_ frame: BridgeSurface.Frame, redraw: Bool = true) throws {
        guard let next = frame.makeImage() else { throw BridgeSurface.Failure.invalidGeometry }
        image = next
        sequence = frame.sequence
        if redraw { needsDisplay = true }
    }

    override func draw(_ dirtyRect: NSRect) {
        NSColor.black.setFill()
        dirtyRect.fill()
        guard let image, let context = NSGraphicsContext.current?.cgContext else {
            if image == nil { overlay?(bounds) }
            return
        }
        context.interpolationQuality = .low
        context.draw(image, in: imageRect)
        overlay?(imageRect)
        lastDrawn = sequence
    }

    private func key(_ event: NSEvent, _ down: Bool) {
        emit(input.key(event.keyCode, down: down, flags: event.modifierFlags.rawValue,
                       isRepeat: event.isARepeat))
    }

    override func keyDown(with event: NSEvent) { key(event, true) }
    override func keyUp(with event: NSEvent) { key(event, false) }
    override func flagsChanged(with event: NSEvent) { emit(input.flagsChanged(event.modifierFlags.rawValue)) }

    private func pointer(_ event: NSEvent, _ action: BridgeInput.Pointer) {
        emit(input.pointer(action, at: convert(event.locationInWindow, from: nil),
                           in: imageRect, flipped: isFlipped, flags: event.modifierFlags.rawValue))
    }

    override func mouseMoved(with event: NSEvent) { pointer(event, .move) }
    override func mouseDown(with event: NSEvent) { pointer(event, .down(event.buttonNumber)) }
    override func mouseDragged(with event: NSEvent) { pointer(event, .move) }
    override func mouseUp(with event: NSEvent) { pointer(event, .up(event.buttonNumber)) }
    override func rightMouseDown(with event: NSEvent) { pointer(event, .down(event.buttonNumber)) }
    override func rightMouseDragged(with event: NSEvent) { pointer(event, .move) }
    override func rightMouseUp(with event: NSEvent) { pointer(event, .up(event.buttonNumber)) }
    override func scrollWheel(with event: NSEvent) {
        let dy = event.scrollingDeltaY
        guard dy.isFinite else { return }
        scrollRemainder = max(-127, min(127, scrollRemainder + (event.hasPreciseScrollingDeltas ? dy / 24 : dy)))
        let ticks = Int(scrollRemainder)
        scrollRemainder -= CGFloat(ticks)
        if ticks != 0 { pointer(event, .scroll(ticks)) }
    }
}
