#if SURFACE_KIT
import Darwin
import Foundation
import Virtualization

/// The VM's main queue serializes port callbacks and the child watcher.
/// A viewer exit alone never authorizes reusing the guest's data streams.
final class SurfaceHost: NSObject, VZVirtioConsoleDeviceDelegate {
    enum Event { case exited(Int32), released }

    private var channels: [GuestChannel]
    private let launch: ([GuestChannel]) throws -> pid_t
    private let event: (Event) -> Void
    private let manualStart: ((String) -> Void)?
    private let ports: [VZVirtioConsolePort]
    private weak var console: VZVirtioConsoleDevice?
    private var session: SurfaceSession?
    private var grant = SurfaceGrant()

    init(vm: VZVirtualMachine, channels: [GuestChannel], offset: Int = 0,
         manualStart: ((String) -> Void)? = nil,
         launch: @escaping ([GuestChannel]) throws -> pid_t, event: @escaping (Event) -> Void) throws {
        guard let console = vm.consoleDevices.first as? VZVirtioConsoleDevice, console.delegate == nil else {
            throw POSIXError(.ENODEV)
        }
        ports = try channels.enumerated().map { index, channel in
            guard let port = console.ports[offset + index], port.name == channel.name else {
                throw POSIXError(.EINVAL)
            }
            return port
        }
        self.channels = channels
        self.manualStart = manualStart
        self.launch = launch
        self.event = event
        self.console = console
        super.init()
        console.delegate = self
        arm()
    }

    private func arm() {
        grant = SurfaceGrant()
        session = SurfaceSession(channels: channels, manualStart: manualStart, launch: { [channels, launch] in
            try launch(channels)
        }) { [weak self] status in
            guard let self else { return }
            self.session = nil
            self.grant.exitStatus = status
            self.event(.exited(status))
            if self.grant.released { self.event(.released) }
        }
    }

    func consoleDevice(_ consoleDevice: VZVirtioConsoleDevice, didOpen port: VZVirtioConsolePort) {
        guard consoleDevice === console, let index = ports.firstIndex(of: port) else { return }
        grant.open(index)
    }

    func consoleDevice(_ consoleDevice: VZVirtioConsoleDevice, didClose port: VZVirtioConsolePort) {
        guard consoleDevice === console, let index = ports.firstIndex(of: port) else { return }
        grant.close(index)
        session?.withdraw()
        if grant.released { event(.released); return }
        guard grant.drained, let active = session else { return }
        // A dead bridge cannot send an exit packet. VZ still holds a writer
        // on each socket, so signal EOF after the viewer's 3 s Metal drain.
        DispatchQueue.main.asyncAfter(deadline: .now() + 4) { [weak self, weak active] in
            guard let self, let active, self.session === active else { return }
            self.finishInput()
        }
    }

    func finishInput() {
        for channel in channels { shutdown(channel.device.fileDescriptor, SHUT_WR) }
    }

    var decision: SurfaceOfferDecision? { session?.decision }
    var ticket: String? { decision?.ticket }
    private(set) var round: UInt64 = 1
    var phase: String? {
        guard manualStart != nil else { return nil }
        return session?.phase ?? (grant.released ? "released" : "draining")
    }

    func decide(_ command: String) -> Bool {
        session?.decide(command) == true
    }

    func rearm(command: String = "viewer-rearm") throws {
        // The panel binds a rearm to the released round. Keep the original
        // unqualified command for interactive use on the private stdin pipe.
        guard command == "viewer-rearm" || command == "viewer-rearm \(round)",
              round < .max, console != nil, session == nil, grant.released else { throw POSIXError(.EBUSY) }
        let fresh = try channels.map { try GuestChannel($0.name) }
        let attachments = try fresh.map { try $0.attachment() }
        // Replace even unused clipboard/cursor streams. Prepare all FDs
        // before touching the live VM, and expose control last.
        for port in ports { port.attachment = nil }
        channels = fresh
        for index in ports.indices.reversed() { ports[index].attachment = attachments[index] }
        round += 1
        arm()
    }

    #if CW_GAME_SESSION
    func requestClose() -> Bool { session?.requestClose() == true }
    #endif

    func stop() {
        console?.delegate = nil
        console = nil
        session?.stop()
        session = nil
    }
}
#endif
