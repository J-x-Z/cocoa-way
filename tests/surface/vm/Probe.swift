import Darwin
import Foundation
import Virtualization

private func fail(_ message: String) -> Never {
    fputs("surface VM: \(message)\n", stderr)
    exit(1)
}

private final class SocketLanes: NSObject, VZVirtioSocketListenerDelegate {
    // One guest, one connection per lane; no host TCP or LAN listener.
    private let ports: [UInt32] = [4050, 4051, 4052]
    private var links: [UInt32: VZVirtioSocketConnection] = [:]
    private var ready = false
    var start: (([Int32]) -> Void)?

    func install(on vm: VZVirtualMachine) throws {
        guard let device = vm.socketDevices.first as? VZVirtioSocketDevice else {
            throw HarnessError("missing VirtIO socket device")
        }
        let listener = VZVirtioSocketListener()
        listener.delegate = self
        for port in ports { device.setSocketListener(listener, forPort: port) }
    }

    func listener(_ listener: VZVirtioSocketListener, shouldAcceptNewConnection connection: VZVirtioSocketConnection,
                  from socketDevice: VZVirtioSocketDevice) -> Bool {
        let port = connection.destinationPort
        guard ports.contains(port), links[port] == nil, start != nil else { return false }
        links[port] = connection
        DispatchQueue.main.async { self.launchIfReady() }
        return true
    }

    func guestReady() {
        ready = true
        launchIfReady()
    }

    private func launchIfReady() {
        guard ready, links.count == ports.count, let launch = start else { return }
        start = nil
        fputs("CW_PTY_ACCEPTED 3\n", stderr)
        launch(ports.compactMap { links[$0]?.fileDescriptor })
    }
}

final class Probe: NSObject, VZVirtualMachineDelegate {
    private let host: String
    private let channels: [Channel]
    private let console = Pipe()
    private var outcome = Outcome()
    private var session: SurfaceHost?
    private let manual = ProcessInfo.processInfo.environment["CW_VIEWER_MANUAL"] == "1"
    private var previousOffer: String?
    private var approved = false
    private var recoverySignal: Channel?
    private var publication: GuestPublication?
    private var receivedCatalog = false
    private var interruptions: UInt8 = 0
    private var sockets: SocketLanes?

    func useSockets(_ vm: VZVirtualMachine) throws {
        let lanes = SocketLanes()
        lanes.start = { [weak self] fds in
            guard let self else { return }
            do {
                let args = previewArgs(ProcessInfo.processInfo.environment) + ["--typing"]
                let pid = try spawnDisplay(self.host, descriptors: fds, arguments: args)
                self.reap(pid)
            } catch { fail("\(error)") }
        }
        try lanes.install(on: vm)
        sockets = lanes
    }

    init(host: String, pointer: Bool, text: Bool) throws {
        self.host = host
        channels = try Channel.surfacePorts(pointer: pointer, text: text)
    }

    @MainActor func attach(_ config: VZVirtualMachineConfiguration) throws -> DispatchSourceRead {
        let device = VZVirtioConsoleDeviceConfiguration()
        let log = VZVirtioConsolePortConfiguration()
        log.isConsole = true
        log.attachment = VZFileHandleSerialPortAttachment(
            fileHandleForReading: nil, fileHandleForWriting: console.fileHandleForWriting)
        device.ports[0] = log
        for (index, channel) in channels.enumerated() {
            try channel.attach(device, at: index + 1)
        }
        if ProcessInfo.processInfo.environment["CW_VIEWER_RECOVER"] == "1" {
            let signal = try Channel("org.cocoaway.surface.rearm.v1")
            try signal.attach(device, at: channels.count + 1)
            recoverySignal = signal
        }
        if ProcessInfo.processInfo.environment["CW_VIEWER_CATALOG"] == "1" {
            let catalog = try GuestPort.channel()
            try catalog.attach(device, at: channels.count + (recoverySignal == nil ? 1 : 2))
            publication = GuestPublication(port: catalog.host) { [weak self] state in
                guard let self, case let .ready(arch, names, truncated) = state,
                      !self.receivedCatalog, arch == "arm64", !truncated,
                      names.sorted() == ["Browser", "Terminal"] else { fail("unexpected viewer catalog") }
                self.receivedCatalog = true
                print("CW_VIEWER_CATALOG 1 2")
            }
        }
        config.consoleDevices = [device]

        let fd = console.fileHandleForReading.fileDescriptor
        let reader = DispatchSource.makeReadSource(fileDescriptor: fd, queue: .main)
        reader.setEventHandler { [self] in
            var bytes = [UInt8](repeating: 0, count: 8192)
            let size = read(fd, &bytes, bytes.count)
            if size < 0 && errno == EINTR { return }
            guard size > 0 else { fail("lost guest console") }
            let data = Data(bytes.prefix(size))
            do {
                try FileHandle.standardError.write(contentsOf: data)
                try outcome.receive(data) { if self.session == nil { try self.startHost() } }
                checkResult()
            } catch { fail("\(error)") }
        }
        reader.resume()
        return reader
    }

    func useViewer(_ vm: VZVirtualMachine) throws {
        let confirm: ((String) -> Void)? = manual ? { [weak self] ticket in
            guard let self, let session = self.session, session.ticket == ticket else { fail("missing offer") }
            if let previous = self.previousOffer {
                guard previous != ticket, !session.decide("viewer-start " + previous),
                      session.decide("viewer-start " + ticket), !session.decide("viewer-start " + ticket)
                    else { fail("stale or duplicate launch") }
                self.approved = true
            } else {
                self.previousOffer = ticket
                guard session.decide("viewer-skip " + ticket) else { fail("skip failed") }
            }
        } : nil
        session = try SurfaceHost(vm: vm, channels: channels, offset: 1, manualStart: confirm, launch: { [weak self] ports in
            guard let self, !self.manual || self.approved else { fail("unapproved viewer") }
            return try launchHost(self.host, channels: ports)
        }) { [weak self] event in
            guard let self else { return }
            switch event {
            case .exited(let status):
                if recoverySignal != nil {
                    guard manual ? (interruptions == 0 && status == SurfaceSession.declined) :
                        ((interruptions == 0 && status == -1) || (interruptions == 1 && status > 0))
                        else { fail("expected interrupted viewer, got \(status)") }
                    interruptions += 1
                    return
                }
                outcome.hostStatus = status
                checkResult()
            case .released:
                guard let recoverySignal, let session, interruptions > 0 else { return }
                do {
                    try session.rearm()
                    do {
                        try session.rearm()
                        fail("duplicate grant")
                    } catch POSIXError.EBUSY {}
                    try FileHandle.standardOutput.write(contentsOf: Data("CW_REARM \(interruptions) 1\n".utf8))
                    try recoverySignal.host.write(contentsOf: Data([interruptions]))
                    if manual || interruptions == 2 { self.recoverySignal = nil }
                } catch { fail("viewer recovery: \(error)") }
            }
        }
    }

    private func startHost() throws {
        if let sockets {
            sockets.guestReady()
            return
        }
        reap(try launchHost(host, channels: channels))
    }

    private func reap(_ pid: pid_t) {
        DispatchQueue.global().async { [self] in
            var status: Int32 = 0
            var result: pid_t
            repeat { result = waitpid(pid, &status, 0) } while result < 0 && errno == EINTR
            let value = result == pid ? status : -1
            DispatchQueue.main.async { [self] in
                sockets = nil
                outcome.hostStatus = value
                checkResult()
            }
        }
    }

    private func checkResult() {
        if let status = outcome.hostStatus, status != 0 { fail("host wait status \(status)") }
        guard outcome.stopped else { return }
        if let status = outcome.guestStatus, status != 0 { fail("guest exit \(status)") }
        if outcome.passed {
            if manual && (!approved || interruptions != 1) { fail("incomplete manual launch") }
            if publication != nil && !receivedCatalog { fail("guest did not publish the test catalog") }
            exit(0)
        }
    }

    func guestDidStop(_ virtualMachine: VZVirtualMachine) {
        outcome.stopped = true
        if let session { session.finishInput() }
        else { for channel in channels { shutdown(channel.device.fileDescriptor, SHUT_WR) } }
        checkResult()
        // The stop callback may beat the last queued console read.
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) { [self] in
            if outcome.guestStatus == nil { fail("stopped without guest exit record") }
        }
    }

    func virtualMachine(_ virtualMachine: VZVirtualMachine, didStopWithError error: Error) {
        fail(error.localizedDescription)
    }
}

@main struct SurfaceVM {
    @MainActor static func main() {
        let args = CommandLine.arguments
        let translated = args.count == 5 && args.last == "--rosetta"
        let text = args.count == 5 && args.last == "--clipboard-text"
        let pointer = text || (args.count == 5 && args.last == "--pointer")
        guard args.count == 4 || translated || pointer else { fail("expected kernel, initrd, host path and optional --rosetta, --pointer or --clipboard-text") }
        signal(SIGPIPE, SIG_IGN)
        let config = VZVirtualMachineConfiguration()
        let loader = VZLinuxBootLoader(kernelURL: URL(fileURLWithPath: args[1]))
        loader.initialRamdiskURL = URL(fileURLWithPath: args[2])
        loader.commandLine = "console=hvc0 quiet panic=1 pci=nomsi"
        if ProcessInfo.processInfo.environment["CW_FF_REGIONS"] == "1" {
            loader.commandLine += " cwqa.regions=1"
        }
        if ProcessInfo.processInfo.environment["CW_VIEWER_RECOVER"] == "1" {
            loader.commandLine += " cwqa.viewer_recover=1"
        }
        if ProcessInfo.processInfo.environment["CW_VIEWER_MANUAL"] == "1" {
            loader.commandLine += " cwqa.viewer_manual=1"
        }
        let transport = ProcessInfo.processInfo.environment["CW_TERMINAL_MODE"]
        if let mode = transport {
            guard ["baseline", "trim", "reuse", "rect", "regions", "fused", "waypipe",
                   "regions-profile", "fused-profile", "console-fused", "vsock-fused"].contains(mode) else { fail("invalid terminal mode") }
            if mode == "console-fused" || mode == "vsock-fused" {
                config.socketDevices = [VZVirtioSocketDeviceConfiguration()]
            }
            loader.commandLine += " cw.typing=\(mode)"
        }
        config.bootLoader = loader
        config.cpuCount = 2
        config.memorySize = ProcessInfo.processInfo.environment["CW_VIEWER_FIREFOX"] == "1" ? 2048 << 20 : 512 << 20
        config.entropyDevices = [VZVirtioEntropyDeviceConfiguration()]
        do {
            if translated { try LinuxTranslation.configure(config, mode: "rosetta") }
            if ProcessInfo.processInfo.environment["CW_VIEWER_AUDIO"] == "1" {
                try GuestChannel.attachPlayback(to: config)
                guard let sound = config.audioDevices.first as? VZVirtioSoundDeviceConfiguration,
                      config.audioDevices.count == 1, sound.streams.count == 1,
                      sound.streams[0] is VZVirtioSoundDeviceOutputStreamConfiguration else {
                    fail("expected playback only")
                }
            }
            let probe = try Probe(host: args[3], pointer: pointer, text: text)
            let reader = try probe.attach(config)
            try config.validate()
            let vm = VZVirtualMachine(configuration: config, queue: .main)
            vm.delegate = probe
            if ProcessInfo.processInfo.environment["CW_VIEWER_GTK"] == "1" { try probe.useViewer(vm) }
            if transport == "vsock-fused" { try probe.useSockets(vm) }
            vm.start { result in
                if case .failure(let error) = result { fail(error.localizedDescription) }
            }
            withExtendedLifetime((probe, reader, vm)) { dispatchMain() }
        } catch { fail("\(error)") }
    }
}
