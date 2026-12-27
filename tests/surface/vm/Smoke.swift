// Local socketpairs only. No VM entry point.
import Darwin
import Foundation
import Virtualization

@main struct Smoke {
    static func main() throws {
        alarm(5)
        let fourth = CommandLine.arguments.last == "--cursor-child"
        let fifth = CommandLine.arguments.last == "--text-child"
        if CommandLine.arguments.count == 1 || fourth || fifth {
            let last: Int32 = fifth ? 7 : fourth ? 6 : 5
            for fd: Int32 in 3...last {
                let flags = fcntl(fd, F_GETFL)
                precondition(flags >= 0 && flags & (O_NONBLOCK | O_ACCMODE) == O_RDWR)
                var byte: UInt8 = 0
                precondition(read(fd, &byte, 1) == 1 && byte == UInt8(fd))
                byte += 10
                precondition(write(fd, &byte, 1) == 1)
            }
            for fd: Int32 in (last + 1)...64 { precondition(fcntl(fd, F_GETFD) == -1 && errno == EBADF) }
            return
        }
        let channels = try Channel.surfacePorts()
        let pid = try launchHost(CommandLine.arguments[0], channels: channels)
        for (index, channel) in channels.enumerated() {
            var byte = UInt8(index + 3)
            precondition(write(channel.device.fileDescriptor, &byte, 1) == 1)
            precondition(read(channel.device.fileDescriptor, &byte, 1) == 1 && byte == UInt8(index + 13))
        }
        var status: Int32 = 0
        precondition(waitpid(pid, &status, 0) == pid && status == 0)
        let token = String(repeating: "a", count: 32)
        var outcome = Outcome()
        var launches = 0
        let log = "boot\r\nCW_SURFACE_READY \(token)\r\nCW_SURFACE_EXIT stale 0\n"
        for byte in log.utf8 { try outcome.receive(Data([byte])) { launches += 1 } }
        precondition(launches == 1)
        outcome.hostStatus = 0
        outcome.stopped = true
        precondition(!outcome.passed)
        for code in [0, 1, -1, 127] {
            var run = outcome
            try run.receive(Data("CW_SURFACE_EXIT \(token) \(code)\r\n".utf8)) { fatalError() }
            precondition(run.passed == (code == 0))
            run.stopped = false
            precondition(!run.passed)
            run.stopped = true
            run.hostStatus = 1
            precondition(!run.passed)
        }
        try checkOffer()
        try SessionChecks().run()
        checkGrants()
        dispatchMain()
    }

    private static func checkOffer() throws {
        let socket = try Channel("offer")
        var tickets = [String]()
        let offer = SurfaceOffer(control: socket.host, notify: { tickets.append($0) }, withdraw: { fatalError() })
        for byte in "CWT1_OFFER\n".utf8 {
            precondition(tickets.isEmpty)
            try socket.device.write(contentsOf: Data([byte]))
            offer.readable()
        }
        precondition(tickets.count == 1 && tickets[0].count == 16)
        let start = "viewer-start " + tickets[0]
        precondition(offer.answer("viewer-start stale") == nil && offer.answer(start + " ") == nil)
        var byte: UInt8 = 42
        precondition(recv(socket.device.fileDescriptor, &byte, 1, MSG_DONTWAIT) == -1 && errno == EAGAIN)
        precondition(offer.answer(start) == true && offer.answer(start) == nil)
        precondition(read(socket.device.fileDescriptor, &byte, 1) == 1 && byte == 1)
        for malformed in ["CWT1_READY\n", "CWT1_OFFER\n!", "CWT1_OFF\0"] {
            let bad = try Channel("bad")
            var rejected = false
            let other = SurfaceOffer(control: bad.host, notify: { _ in fatalError() }, withdraw: { rejected = true })
            try bad.device.write(contentsOf: Data(malformed.utf8))
            other.readable()
            precondition(rejected && other.ticket == nil)
        }
    }

    private static func checkGrants() {
        var first = SurfaceGrant()
        for i in [0, 1, 2, 3, 4] { first.open(i) }
        for i in [3, 0, 1, 2] { first.close(i) }
        first.exitStatus = 0
        precondition(!first.released)
        first.close(4)
        precondition(first.released)
        first.open(0)
        first.close(0)
        precondition(!first.released)

        var basic = SurfaceGrant()
        for i in [0, 1, 2] { basic.open(i) }
        for i in [2, 1, 0] { basic.close(i) }
        precondition(!basic.released)
        var overlap = basic
        overlap.open(0)
        overlap.close(0)
        overlap.exitStatus = -1
        precondition(!overlap.released)
        basic.exitStatus = 0
        precondition(basic.released)

        var interrupted = SurfaceGrant()
        interrupted.open(0)
        interrupted.close(0)
        interrupted.exitStatus = 0
        precondition(!interrupted.released)
        interrupted.exitStatus = -1
        precondition(interrupted.released)

        // Manual refusal is sent over the socket, not VZ's delegate queue.
        for prior in 0...4 {
            var skip = SurfaceGrant()
            for i in 0..<prior { skip.open(i) }
            skip.exitStatus = SurfaceSession.declined
            for i in prior..<4 { skip.open(i) }
            for i in [3, 0, 2] { skip.close(i) }
            precondition(!skip.released)
            var bad = skip
            bad.open(4)
            bad.close(4)
            bad.close(1)
            precondition(!bad.released)
            skip.close(1)
            precondition(skip.released)
        }
        var partial = SurfaceGrant()
        partial.exitStatus = SurfaceSession.declined
        partial.open(0)
        partial.close(0)
        precondition(!partial.released)
    }
}

private final class SessionChecks {
    private var live: SurfaceSession?

    func run() throws {
        // Stop while still waiting: no window, no completion or worker.
        let idle = try Channel.surfacePorts()
        live = SurfaceSession(channels: idle, launch: { fatalError() }, complete: { _ in fatalError() })
        live?.stop()
        live?.stop()
        // EOF must not be mistaken for the start of a guest handshake.
        let empty = try Channel.surfacePorts()
        live = SurfaceSession(channels: empty, launch: { fatalError() }) { [self] status in
            precondition(status == -1)
            try! failedLaunch()
        }
        try empty[0].device.close()
    }

    private func failedLaunch() throws {
        let sockets = try Channel.surfacePorts()
        var attempts = 0
        live = SurfaceSession(channels: sockets, launch: {
            attempts += 1
            throw POSIXError(.ENOENT)
        }) { [self] status in
            precondition(status == -1 && attempts == 1)
            try! skip()
        }
        try sockets[0].device.write(contentsOf: Data([3]))
    }

    private func skip() throws {
        let sockets = try Channel.surfacePorts()
        live = SurfaceSession(channels: sockets, manualStart: { [self] ticket in
            precondition(live?.phase == "offered")
            precondition(live?.decide("viewer-skip " + ticket) == true)
            precondition(live?.phase == "draining")
            precondition(live?.decide("viewer-start " + ticket) == false)
        }, launch: { fatalError() }) { [self] status in
            precondition(status == SurfaceSession.declined)
            var byte: UInt8 = 42
            precondition(read(sockets[0].device.fileDescriptor, &byte, 1) == 1 && byte == 0)
            try! roundTrip()
        }
        try sockets[0].device.write(contentsOf: Data("CWT1_OFFER\n".utf8))
    }

    private func roundTrip(text: Bool = false) throws {
        let config = VZVirtualMachineConfiguration()
        let catalog = try GuestPort.channel()
        let sockets = try Channel.attachDisplay(to: config, text: text, catalog: catalog)
        precondition(sockets.count == (text ? 5 : 4))
        let console = config.consoleDevices.first as! VZVirtioConsoleDeviceConfiguration
        precondition(console.ports[sockets.count]?.name == GuestPort.name)
        precondition(fcntl(catalog.host.fileDescriptor, F_GETFL) & O_NONBLOCK != 0)
        precondition(!sockets.contains { $0.name == GuestPort.name })
        var child: pid_t = 0
        let confirm: ((String) -> Void)? = text ? { [self] ticket in
            precondition(child == 0 && live?.ticket == ticket)
            precondition(live?.phase == "offered")
            precondition(live?.decide("viewer-start " + ticket) == true)
            precondition(live?.phase == "accepted")
            precondition(child == 0 && live?.ticket == nil)
            var byte: UInt8 = 0
            precondition(read(sockets[0].device.fileDescriptor, &byte, 1) == 1 && byte == 1)
            try! sockets[0].device.write(contentsOf: Data([3]))
        } : nil
        live = SurfaceSession(channels: sockets, manualStart: confirm, launch: {
            precondition(child == 0)
            child = try spawnDisplay(CommandLine.arguments[0], channels: sockets,
                                     arguments: [text ? "--text-child" : "--cursor-child"])
            return child
        }) { [self] status in
            precondition(child > 0 && status == 0)
            // Keep this socket open until the child verifies that the extra
            // descriptors were not inherited, with and without the fifth port.
            precondition(fcntl(catalog.host.fileDescriptor, F_GETFD) >= 0)
            for (i, channel) in sockets.enumerated() {
                var byte: UInt8 = 0
                precondition(read(channel.device.fileDescriptor, &byte, 1) == 1 && byte == UInt8(i + 13))
            }
            precondition(waitpid(child, nil, WNOHANG) == -1 && errno == ECHILD)
            live?.stop()
            live = nil
            if text { exit(0) }
            try! roundTrip(text: true)
        }
        for i in 1..<sockets.count {
            try sockets[i].device.write(contentsOf: Data([UInt8(i + 3)]))
        }
        try sockets[0].device.write(contentsOf: text ? Data("CWT1_OFFER\n".utf8) : Data([3]))
    }
}
