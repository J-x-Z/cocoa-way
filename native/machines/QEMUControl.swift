import Darwin
import Foundation

// One outstanding state change, apart from an explicit quit which can supersede it.
struct QEMUControl {
    private(set) var state = "starting" {
        didSet {
            if state == "paused" || state == "stopping" { powerButtonSent = false }
        }
    }
    // A rejected pause must not erase an already delivered power button.
    private var powerButtonSent = false
    var shutdownRequested: Bool { state == "running" && powerButtonSent }
    private(set) var message: String?
    private var pending: String? = "greeting"
    private var observedState: String?
    private var confirmationDeadline: DispatchTime?
    private var disconnectHandled = false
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
            observedState = nil
            if pending != "greeting" && pending != "qmp_capabilities" { return request("quit") }
        case "pause" where pending == nil && state == "running":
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

    // Never start or resume on EOF. Let an already issued transition settle
    // inside the original grace period before deciding how to stop the guest.
    mutating func parentDisconnected() -> String? {
        guard !disconnectHandled, !quit, state != "stopping",
              state != "pausing", state != "resuming" else { return nil }
        disconnectHandled = true
        if state != "running" { return command("force") }
        guard !shutdownRequested, pending != "system_powerdown" else { return nil }
        return command("shutdown")
    }

    private mutating func useEvent(_ observed: String) {
        state = observed
        message = "Could not confirm QEMU state. Using the latest VM event."
    }

    mutating func expireConfirmation(at now: DispatchTime) -> Bool {
        guard pending == "query-status", let confirmationDeadline, now >= confirmationDeadline,
              let observed = observedState else { return false }
        // QMP IDs here are command names. Reserve this ID until the late
        // reply drains, but don't block pause, resume or graceful shutdown.
        pending = nil
        observedState = nil
        useEvent(observed)
        return true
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
            switch event {
            case "SHUTDOWN":
                // A late reply (including an error) must not restart the guest
                // or send the monitor down its failed-channel SIGKILL path.
                pending = nil
                observedState = nil
                state = "stopping"
            case "STOP", "RESUME":
                guard state != "stopping" else { return nil }
                let next = event == "STOP" ? "paused" : "running"
                if pending == "stop" || pending == "cont" || pending == "query-status" {
                    observedState = next
                } else {
                    state = next
                }
            default: break
            }
            return nil
        }
        guard let id = response["id"] as? String else { return nil }
        if id == "query-status" { confirmationDeadline = nil }
        guard id == pending else { return nil }
        pending = nil
        let observed = observedState
        observedState = nil
        if id == "query-status", let observed {
            if let result = response["return"] as? [String: Any],
               let running = result["running"] as? NSNumber, CFGetTypeID(running) == CFBooleanGetTypeID() {
                state = running.boolValue ? "running" : "paused"
            } else {
                useEvent(observed)
            }
            return nil
        }
        if let error = response["error"] as? [String: Any] {
            let reason = String((error["desc"] as? String ?? "QMP command failed.").prefix(256))
            if state == "starting" || state == "stopping" { throw WorkerError(reason) }
            if state == "pausing" { state = observed ?? "running" }
            if state == "resuming" { state = observed ?? "paused" }
            message = reason
            return nil
        }
        guard response["return"] != nil else { throw WorkerError("Missing QMP command result.") }
        if id == "qmp_capabilities" { return request(quit ? "quit" : "cont") }
        if state != "stopping" {
            switch id {
            case "cont", "stop":
                let expected = id == "cont" ? "running" : "paused"
                if let observed, observed != expected {
                    // Events and replies share the stream. A successful command
                    // need not describe the final state after a competing event.
                    guard confirmationDeadline == nil else {
                        useEvent(observed)
                        return nil
                    }
                    observedState = observed
                    confirmationDeadline = .now() + 2
                    return request("query-status")
                }
                state = expected
            case "system_powerdown": powerButtonSent = state == "running"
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
    static func run(_ machine: QEMUMachine, parent: pid_t, diagnostics: Bool = false) throws {
        // Route termination through the same cleanup path as parent stdin EOF.
        for sig in [SIGTERM, SIGINT, SIGHUP] { signal(sig) { _ in close(STDIN_FILENO) } }
        defer { withExtendedLifetime(machine) {} }
        let channel = diagnostics ? try GuestPort.channel() : nil
        let probe = try channel.map { try WindowsPortProbe(host: $0.host) }
        let port = try channel.map { try QEMUGuestPort(device: $0.device) }
        let child = try QEMUChild(machine, guestPort: port)
        defer { child.reap() }
        try monitor(child, parent: parent, probe: probe, media: machine.selectedMedia?.mode)
    }

    static func monitor(_ child: QEMUChild, parent: pid_t, input: Int32 = STDIN_FILENO,
                        probe: WindowsPortProbe? = nil, media: SelectedMedia.Mode? = nil) throws {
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
        if let probe { fds.append(pollfd(fd: probe.fd, events: Int16(POLLIN), revents: 0)) }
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
            if control.expireConfirmation(at: now) { report = true }
            if disconnected && orphan == nil {
                orphan = .now() + 5
                fds[0].fd = -1
                fds[3].fd = -1
            }
            if let orphan, !control.quit {
                try send(now >= orphan ? control.command("force") : control.parentDisconnected())
            }
            if control.quit && stopping == nil { stopping = .now() + 3 }
            if control.state == "starting" && now >= startup {
                throw WorkerError("Timed out waiting for QEMU startup.")
            }
            if let stopping, now >= stopping {
                throw WorkerError("QEMU did not exit after the stop request.")
            }
            if let probe, fds[4].fd >= 0 {
                if orphan != nil || control.shutdownRequested || control.state == "stopping" {
                    fds[4].fd = -1
                } else if probe.advance(readable: fds[4].revents != 0) {
                    fds[4].fd = -1
                    report = true
                }
            }
            if report && orphan == nil {
                var out = pollfd(fd: STDOUT_FILENO, events: Int16(POLLOUT), revents: 0)
                if poll(&out, 1, 0) > 0 && out.revents & Int16(POLLOUT) != 0 {
                    ProtocolIO.report(control.state, control.message, shutdownRequested: control.shutdownRequested,
                                      windowsGraphics: probe?.result?.rawValue,
                                      windowsD3D12: probe?.d3d12Result?.rawValue, media: media)
                    report = false
                }
            }
        }
    }
}
