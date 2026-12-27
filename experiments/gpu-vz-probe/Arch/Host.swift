import Foundation
import Virtualization
import Darwin

final class ArchObserver: NSObject, VZVirtualMachineDelegate {
    let provider: DeviceProvider
    init(_ provider: DeviceProvider) { self.provider = provider }
    func guestDidStop(_ virtualMachine: VZVirtualMachine) {
        emit("arch_guest_stopped")
        provider.backend.releaseAfterStop()
        exit(0)
    }
    func virtualMachine(_ virtualMachine: VZVirtualMachine, didStopWithError error: Error) {
        emit("arch_guest_error", ["error": String(describing: error)])
        provider.backend.releaseAfterStop()
        exit(1)
    }
}

@main struct ArchHost {
    static func main() throws {
        let args = Array(CommandLine.arguments.dropFirst())
        guard args.count == 5 else { throw ProbeError.malformed }
        let root = URL(fileURLWithPath: args[0], isDirectory: true).standardizedFileURL
        let image = URL(fileURLWithPath: args[2]).resolvingSymlinksInPath()
        guard image.path.hasPrefix(root.appendingPathComponent(".build/arch/").path),
              ["inventory", "keyring", "download", "plan", "install", "repair", "kernel", "g0", "g0-uio", "vulkan", "persistence", "command", "offline-command"].contains(args[4])
        else { throw ProbeError.bounds }
        let offline = args[4] == "offline-command"
        let config = VZVirtualMachineConfiguration()
        config.cpuCount = 2
        config.memorySize = 2 * 1024 * 1024 * 1024
        config.platform = VZGenericPlatformConfiguration()
        let loader = VZLinuxBootLoader(kernelURL: URL(fileURLWithPath: args[1]))
        loader.initialRamdiskURL = URL(fileURLWithPath: args[3])
        let phase = offline ? "command" : args[4]
        loader.commandLine = "console=hvc0 root=/dev/vda rw rootwait panic=0 pci=nomsi g0.phase=\(phase)"
        if offline {
            loader.commandLine += " systemd.mask=systemd-networkd-wait-online.service"
        }
        config.bootLoader = loader
        let disk = try VZDiskImageStorageDeviceAttachment(url: image, readOnly: false,
                         cachingMode: .automatic, synchronizationMode: .full)
        config.storageDevices = [VZVirtioBlockDeviceConfiguration(attachment: disk)]
        if !offline {
            let network = VZVirtioNetworkDeviceConfiguration()
            network.macAddress = VZMACAddress(string: "02:47:30:20:10:63")!
            network.attachment = VZNATNetworkDeviceAttachment()
            config.networkDevices = [network]
        }
        config.entropyDevices = [VZVirtioEntropyDeviceConfiguration()]
        let share = VZVirtioFileSystemDeviceConfiguration(tag: "g0host")
        share.share = VZSingleDirectoryShare(directory: VZSharedDirectory(url: root, readOnly: true))
        config.directorySharingDevices = [share]
        let console = VZVirtioConsoleDeviceSerialPortConfiguration()
        console.attachment = VZFileHandleSerialPortAttachment(fileHandleForReading: nil,
                                                              fileHandleForWriting: .standardError)
        config.serialPorts = [console]
        let provider = DeviceProvider()
        if !offline { appendProbeDevice(to: config, provider: provider) }
        try config.validate()
        let vm = VZVirtualMachine(configuration: config, queue: .main)
        let observer = ArchObserver(provider)
        vm.delegate = observer
        vm.start { result in
            switch result {
            case .success: emit("arch_vm_started", ["phase": args[4], "cpus": 2,
                                "network": offline ? "none" : "public-VZ-NAT", "disk_sync": "full"])
            case .failure(let error): emit("arch_start_error", ["error": String(describing: error)]); exit(1)
            }
        }
        let stop = {
            if vm.state == .stopped { exit(2) }
            vm.stop { error in
                emit("arch_forced_stop", ["error": String(describing: error)])
                if error == nil && vm.state == .stopped { provider.backend.releaseAfterStop() }
                exit(2)
            }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 145) {
            emit("arch_deadline", ["can_request_stop": vm.canRequestStop])
            if vm.canRequestStop { do { try vm.requestStop() } catch { emit("arch_request_stop_error") } }
            DispatchQueue.main.asyncAfter(deadline: .now() + 8, execute: stop)
        }
        let termination = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
        signal(SIGTERM, SIG_IGN)
        termination.setEventHandler(handler: stop)
        termination.resume()
        withExtendedLifetime((provider, vm, observer, termination)) { dispatchMain() }
    }
}
