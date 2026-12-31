import Foundation
import Virtualization
import Darwin

enum HostError: Error { case arguments, unsafePath, diskBusy }

final class GPUVMObserver: NSObject, VZVirtualMachineDelegate {
    let provider: GPUProvider
    init(_ provider: GPUProvider) { self.provider = provider }
    func guestDidStop(_ virtualMachine: VZVirtualMachine) {
        g1emit("g1_guest_stopped"); provider.backend.releaseAfterStop(); exit(0)
    }
    func virtualMachine(_ virtualMachine: VZVirtualMachine, didStopWithError error: Error) {
        g1emit("g1_guest_error", ["error": String(describing: error)])
        provider.backend.releaseAfterStop(); exit(1)
    }
}

@main struct GPUHost {
    static func main() throws {
        let args = Array(CommandLine.arguments.dropFirst())
        guard args.count == 5 else { throw HostError.arguments }
        umask(0o077)
        let root = URL(fileURLWithPath: args[0], isDirectory: true).standardizedFileURL
        let image = URL(fileURLWithPath: args[2]).standardizedFileURL
        let receipt = URL(fileURLWithPath: args[4], isDirectory: true).standardizedFileURL
        try G1Paths.validate(root: root, image: image, receipt: receipt)
        let lock = try G1Paths.lock()
        let arch = root.deletingLastPathComponent().appendingPathComponent(".build/arch")
        let kernel = try G1Paths.canonical(URL(fileURLWithPath: args[1]))
        let initramfs = try G1Paths.canonical(URL(fileURLWithPath: args[3]))
        guard kernel == arch.appendingPathComponent("Image"),
              initramfs == arch.appendingPathComponent("g0-initramfs.img") else { throw HostError.unsafePath }
        try G1Paths.existing(kernel, directory: false)
        try G1Paths.existing(initramfs, directory: false)
        let config = VZVirtualMachineConfiguration()
        config.cpuCount = 2; config.memorySize = 2 * 1024 * 1024 * 1024
        config.platform = VZGenericPlatformConfiguration()
        let loader = VZLinuxBootLoader(kernelURL: kernel)
        loader.initialRamdiskURL = initramfs
        loader.commandLine = "console=hvc0 root=/dev/vda rw rootwait panic=0 pci=nomsi g1.phase=drm"
        config.bootLoader = loader
        let attachment = try VZDiskImageStorageDeviceAttachment(url: image, readOnly: false,
            cachingMode: .automatic, synchronizationMode: .full)
        config.storageDevices = [VZVirtioBlockDeviceConfiguration(attachment: attachment)]
        let network = VZVirtioNetworkDeviceConfiguration()
        network.macAddress = VZMACAddress(string: "02:47:30:21:10:16")!
        network.attachment = VZNATNetworkDeviceAttachment()
        config.networkDevices = [network]
        config.entropyDevices = [VZVirtioEntropyDeviceConfiguration()]
        let share = VZVirtioFileSystemDeviceConfiguration(tag: "g0host")
        share.share = VZSingleDirectoryShare(directory: VZSharedDirectory(url: root, readOnly: true))
        config.directorySharingDevices = [share]
        let serial = VZVirtioConsoleDeviceSerialPortConfiguration()
        serial.attachment = VZFileHandleSerialPortAttachment(fileHandleForReading: nil, fileHandleForWriting: .standardError)
        config.serialPorts = [serial]
        let provider = GPUProvider(directory: receipt)
        provider.append(to: config)
        try config.validate()
        let vm = VZVirtualMachine(configuration: config, queue: .main)
        let observer = GPUVMObserver(provider)
        vm.delegate = observer
        vm.start { result in
            switch result {
            case .success: g1emit("g1_vm_started", ["cpus": 2, "ram_bytes": config.memorySize, "device_id": 16])
            case .failure(let error): g1emit("g1_start_error", ["error": String(describing: error)]); exit(1)
            }
        }
        let stop = {
            if vm.state == .stopped { exit(2) }
            vm.stop { error in
                g1emit("g1_forced_stop", ["error": String(describing: error)])
                if error == nil && vm.state == .stopped { provider.backend.releaseAfterStop() }
                exit(2)
            }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 140) {
            g1emit("g1_deadline")
            if vm.canRequestStop { try? vm.requestStop() }
            DispatchQueue.main.asyncAfter(deadline: .now() + 8, execute: stop)
        }
        signal(SIGTERM, SIG_IGN)
        let signalSource = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
        signalSource.setEventHandler(handler: stop); signalSource.resume()
        withExtendedLifetime((lock, vm, observer, provider, signalSource)) { dispatchMain() }
    }
}
