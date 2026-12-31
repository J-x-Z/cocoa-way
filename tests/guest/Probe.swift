import Darwin
import Foundation
import Virtualization

enum ProbeError: Error { case testEnvelope, snapshot, reuse }

final class Exchange: NSObject, VZVirtualMachineDelegate {
    private let input = Pipe()
    private let output = Pipe()
    private var ready = false
    private var finished = false
    private var marker = Data()
    private var catalog = GuestCatalogClient()
    private var seen = Set<String>()
    private var rounds = 0

    func guestDidStop(_ virtualMachine: VZVirtualMachine) {
        guard finished else { fail("stopped before acknowledgement") }
        print(#"{"os":"linux","arch":"arm64","negotiations":2,"catalog_size":2,"distinct_ids":4,"shutdown":true,"transport":"virtio-console"}"#)
        exit(0)
    }

    func virtualMachine(_ virtualMachine: VZVirtualMachine, didStopWithError error: Error) {
        fail(error.localizedDescription)
    }

    private func write(_ bytes: Data) throws {
        try input.fileHandleForWriting.write(contentsOf: bytes)
    }

    private func update(_ data: Data) throws {
        if !ready || rounds == 2 {
            let expected = ready ? "CW_FINISHED\n" : "CW_READY\n"
            marker.append(data)
            guard !finished, Data(expected.utf8).starts(with: marker) else { throw ProbeError.testEnvelope }
            if marker.count != expected.utf8.count { return }
            marker.removeAll()
            if ready {
                finished = true
                try write(Data("CW_STOP\n".utf8))
            } else {
                ready = true
                try write(catalog.start())
            }
            return
        }
        switch try catalog.receive(data) {
        case .needMore: return
        case .send(let line): try write(line)
        case .complete(let snapshot):
            try catalog.finish()
            guard snapshot.status.os == .linux, snapshot.status.arch == .arm64, !snapshot.truncated,
                  snapshot.apps.map(\.name).sorted() == ["Browser", "Terminal"] else {
                throw ProbeError.snapshot
            }
            for app in snapshot.apps {
                guard seen.insert(app.id).inserted else { throw ProbeError.reuse }
            }
            rounds += 1
            if rounds < 2 {
                catalog = GuestCatalogClient()
                try write(catalog.start())
            } else {
                try write(Data("CW_RECEIVED\n".utf8))
            }
        }
    }

    func attach(_ config: VZVirtualMachineConfiguration) -> DispatchSourceRead {
        let serial = VZVirtioConsoleDeviceConfiguration()
        let console = VZVirtioConsolePortConfiguration()
        console.isConsole = true
        console.attachment = VZFileHandleSerialPortAttachment(fileHandleForReading: nil,
                                                              fileHandleForWriting: .standardError)
        serial.ports[0] = console
        let port = VZVirtioConsolePortConfiguration()
        port.name = "org.cocoaway.guest.v1"
        port.attachment = VZFileHandleSerialPortAttachment(fileHandleForReading: input.fileHandleForReading,
                                                           fileHandleForWriting: output.fileHandleForWriting)
        serial.ports[1] = port
        config.consoleDevices = [serial]
        let fd = output.fileHandleForReading.fileDescriptor
        let listener = DispatchSource.makeReadSource(fileDescriptor: fd, queue: .main)
        listener.setEventHandler { [self] in
            var buffer = [UInt8](repeating: 0, count: 2048)
            let n = read(fd, &buffer, buffer.count)
            if n <= 0 { fail("lost port") }
            do { try update(Data(buffer.prefix(n))) }
            catch { fail("guest exchange: \(error)") }
        }
        listener.resume()
        return listener
    }
}

private func fail(_ message: String) -> Never {
    fputs("Guest check: \(message)\n", stderr)
    exit(1)
}

final class PublicationProbe: NSObject, VZVirtualMachineDelegate {
    var received = false

    func guestDidStop(_ virtualMachine: VZVirtualMachine) {
        guard received else { fail("guest stopped before publishing its catalog") }
        print(#"{"arch":"arm64","catalog_size":2,"phase":"ready","acknowledged":true,"shutdown":true}"#)
        exit(0)
    }

    func virtualMachine(_ virtualMachine: VZVirtualMachine, didStopWithError error: Error) {
        fail(error.localizedDescription)
    }
}

@main struct GuestProbe {
    @MainActor
    static func main() {
        let publish = CommandLine.arguments.count == 4 && CommandLine.arguments[3] == "--publication"
        guard CommandLine.arguments.count == 3 || publish else { fail("kernel initrd [--publication]") }
        signal(SIGPIPE, SIG_IGN)
        alarm(30)
        let config = VZVirtualMachineConfiguration()
        let loader = VZLinuxBootLoader(kernelURL: URL(fileURLWithPath: CommandLine.arguments[1]))
        loader.initialRamdiskURL = URL(fileURLWithPath: CommandLine.arguments[2])
        loader.commandLine = (publish ? "cw.publish=1" : "console=hvc0") + " quiet panic=1 pci=nomsi"
        config.bootLoader = loader
        config.cpuCount = 2
        config.memorySize = 512 << 20
        config.entropyDevices = [VZVirtioEntropyDeviceConfiguration()]
        let delegate: VZVirtualMachineDelegate
        let reader: Any
        if publish {
            let client = PublicationProbe()
            delegate = client
            do {
                let port = try GuestPort.attach(to: config)
                reader = GuestPublication(port: port) { state in
                    guard case let .ready(arch, names, truncated) = state, !client.received,
                          arch == "arm64", !truncated, names.sorted() == ["Browser", "Terminal"] else {
                        fail("unexpected publication")
                    }
                    client.received = true
                }
            } catch { fail(error.localizedDescription) }
        } else {
            let client = Exchange()
            reader = client.attach(config)
            delegate = client
        }
        do { try config.validate() } catch { fail(error.localizedDescription) }
        let vm = VZVirtualMachine(configuration: config, queue: .main)
        vm.delegate = delegate
        vm.start { result in
            if case .failure(let error) = result { fail(error.localizedDescription) }
        }
        withExtendedLifetime((delegate, reader, vm)) { dispatchMain() }
    }
}
