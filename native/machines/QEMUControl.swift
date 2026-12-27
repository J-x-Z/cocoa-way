import Darwin
import Foundation

// One outstanding command, apart from an explicit quit which can supersede it.
struct QEMUControl {
    private(set) var state = "starting"
    private(set) var shutdownRequested = false
    private(set) var message: String?
    private var pending: String? = "greeting"
    private(set) var quit = false

    private mutating func request(_ name: String) -> String {
        pending = name
        return name
    }

    mutating func command(_ command: String) -> String? {
        message = nil
        switch command {
        case "status": break
        case "show", "hide":
            message = "Use QEMU's own Cocoa window. This provider cannot show or hide it."
        case "force" where !quit:
            quit = true
            state = "stopping"
            shutdownRequested = false
            if pending != "greeting" && pending != "qmp_capabilities" { return request("quit") }
        case "pause" where pending == nil && state == "running":
            shutdownRequested = false
            state = "pausing"
            return request("stop")
        case "resume" where pending == nil && state == "paused":
            state = "resuming"
            return request("cont")
        case "shutdown" where pending == nil && state == "running" && !shutdownRequested:
            return request("system_powerdown")
        case "pause", "resume", "shutdown", "force":
            message = "Cannot \(command) in the current state."
        default: message = "Unknown command."
        }
        return nil
    }

    mutating func receive(_ data: Data) throws -> String? {
        guard let response = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw WorkerError("Invalid QMP response.")
        }
        message = nil
        if pending == "greeting" {
            guard response["QMP"] is [String: Any] else { throw WorkerError("Missing QMP greeting.") }
            return request("qmp_capabilities")
        }
        if let event = response["event"] as? String {
            if state == "stopping" { return nil }
            switch event {
            case "STOP" where pending != "stop":
                state = "paused"
                shutdownRequested = false
            case "RESUME" where pending != "cont": state = "running"
            case "SHUTDOWN":
                state = "stopping"
                shutdownRequested = false
            default: break
            }
            return nil
        }
        guard let id = response["id"] as? String, id == pending else { return nil }
        pending = nil
        if let error = response["error"] as? [String: Any] {
            let reason = String((error["desc"] as? String ?? "QMP command failed.").prefix(256))
            if state == "starting" || state == "stopping" { throw WorkerError(reason) }
            if state == "pausing" { state = "running" }
            if state == "resuming" { state = "paused" }
            message = reason
            return nil
        }
        guard response["return"] != nil else { throw WorkerError("Missing QMP command result.") }
        if id == "qmp_capabilities" { return request(quit ? "quit" : "cont") }
        if state != "stopping" {
            switch id {
            case "cont": state = "running"
            case "stop": state = "paused"
            case "system_powerdown": shutdownRequested = state == "running"
            default: break
            }
        }
        return nil
    }
}

struct QEMULines {
    let limit: Int
    private var line = Data()

    init(limit: Int) { self.limit = limit }

    mutating func feed(_ bytes: ArraySlice<UInt8>, discardOversize: Bool = false,
                       consume: (Data) throws -> Void) throws {
        for byte in bytes {
            if byte == 10 {
                if line.count <= limit {
                    if line.last == 13 { line.removeLast() }
                    try consume(line)
                }
                line.removeAll(keepingCapacity: true)
            } else if line.count <= limit {
                if line.count == limit && !discardOversize { throw WorkerError("Oversized QMP line.") }
                line.append(byte)
            }
        }
    }
}

enum QEMUSession {
    static func run(_ machine: QEMUMachine, parent: pid_t, guestPort: QEMUGuestPort? = nil) throws {
        // Route termination through the same cleanup path as parent stdin EOF.
        for sig in [SIGTERM, SIGINT, SIGHUP] { signal(sig) { _ in close(STDIN_FILENO) } }
        defer { withExtendedLifetime(machine) {} }
        let child = try QEMUChild(machine, guestPort: guestPort)
        defer { child.reap() }
        try monitor(child, parent: parent)
    }

    static func monitor(_ child: QEMUChild, parent: pid_t, input: Int32 = STDIN_FILENO) throws {
        var control = QEMUControl()
        var commands = QEMULines(limit: 32)
        var qmp = QEMULines(limit: 64 * 1024)
        var diagnostic = Data()
        var buffer = [UInt8](repeating: 0, count: 4096)
        var fds = [input, child.output.fileHandleForReading.fileDescriptor,
                   child.errors.fileHandleForReading.fileDescriptor, STDOUT_FILENO].map {
            pollfd(fd: $0, events: Int16(POLLIN), revents: 0)
        }
        fds[3].events = 0
        let startup = DispatchTime.now() + 20
        var orphan: DispatchTime?
        var stopping: DispatchTime?
        var nextInput = DispatchTime.now()
        var report = false

        func send(_ name: String?) throws {
            if let name { try child.send(name) }
        }
        while true {
            let now = DispatchTime.now()
            if now >= nextInput && orphan == nil { fds[0].fd = input }
            let ready = poll(&fds, nfds_t(fds.count), 100)
            if ready < 0 && errno == EINTR { continue }
            guard ready >= 0 else { throw WorkerError("Cannot monitor QEMU.") }
            var disconnected = getppid() != parent || fds[3].revents != 0
            for index in 0...2 where fds[index].revents != 0 {
                let count = read(fds[index].fd, &buffer, buffer.count)
                if count < 0 && (errno == EAGAIN || errno == EINTR) { continue }
                if count <= 0 {
                    fds[index].fd = -1
                    if index == 0 { disconnected = true }
                    if index == 1 { stopping = stopping ?? .now() + 2 }
                    continue
                }
                switch index {
                case 0:
                    // Bound stdin work and coalesce replies even if the peer floods status.
                    fds[0].fd = -1
                    nextInput = .now() + .milliseconds(25)
                    try commands.feed(buffer.prefix(count), discardOversize: true) { line in
                        try send(control.command(String(decoding: line, as: UTF8.self)))
                        report = true
                    }
                case 1:
                    try qmp.feed(buffer.prefix(count)) { line in
                        let old = (control.state, control.shutdownRequested)
                        let request = try control.receive(line)
                        if request == "cont" && disconnected {
                            try send(control.command("force"))
                        } else {
                            try send(request)
                        }
                        if old != (control.state, control.shutdownRequested) || control.message != nil {
                            report = true
                        }
                    }
                default:
                    diagnostic.append(contentsOf: buffer.prefix(count))
                    if diagnostic.count > 512 { diagnostic.removeFirst(diagnostic.count - 512) }
                }
            }
            if let status = try child.exitStatus() {
                guard status == 0, control.state != "starting" else {
                    let detail = String(decoding: diagnostic, as: UTF8.self)
                    throw WorkerError("QEMU exited unexpectedly (status \(status)). \(detail)")
                }
                return
            }
            if disconnected && orphan == nil {
                orphan = .now() + 5
                fds[0].fd = -1
                fds[3].fd = -1
                let running = control.state == "running"
                try send(control.command(running ? "shutdown" : "force"))
            }
            if let orphan, now >= orphan && !control.quit {
                try send(control.command("force"))
            }
            if control.quit && stopping == nil { stopping = .now() + 3 }
            if control.state == "starting" && now >= startup {
                throw WorkerError("Timed out waiting for QEMU startup.")
            }
            if let stopping, now >= stopping {
                throw WorkerError("QEMU did not exit after the stop request.")
            }
            if report && orphan == nil {
                var out = pollfd(fd: STDOUT_FILENO, events: Int16(POLLOUT), revents: 0)
                if poll(&out, 1, 0) > 0 && out.revents & Int16(POLLOUT) != 0 {
                    ProtocolIO.report(control.state, control.message, shutdownRequested: control.shutdownRequested)
                    report = false
                }
            }
        }
    }
}
