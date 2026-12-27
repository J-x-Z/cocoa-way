import Foundation
import Virtualization
import Containerization
import ContainerizationExtras

final class RealExtension: VZInstanceExtension, @unchecked Sendable {
    let provider = DeviceProvider()
    let initramfs: URL
    init(_ initramfs: URL) { self.initramfs = initramfs }
    func configureVZ(_ config: inout VZVirtualMachineConfiguration,
                     allocator: any AddressAllocator<Character>,
                     storageDeviceCount: Int, mountsByID: [String: [Mount]]) throws {
        emit("real_configureVZ", ["original_storage": config.storageDevices.count])
        // Replace only this fresh disposable VM's initial filesystem with a RAM init.
        config.storageDevices = []
        config.directorySharingDevices = []
        config.networkDevices = []
        guard let loader = config.bootLoader as? VZLinuxBootLoader else { throw ProbeError.malformed }
        loader.initialRamdiskURL = initramfs
        loader.commandLine = "console=hvc0 panic=0 rdinit=/init pci=nomsi"
        appendProbeDevice(to: config, provider: provider)
    }
    func didCreate(_ instance: VZVirtualMachineInstance) throws { emit("real_didCreate") }
    func willStop(_ instance: VZVirtualMachineInstance) async throws { emit("real_willStop") }
}

@main struct RealPackageProbe {
    static func main() async throws {
        let args = Array(CommandLine.arguments.dropFirst())
        guard args.count == 3 || args.count == 4 else { throw ProbeError.malformed }
        let agentMode = args.count == 4 && args[3] == "agent"
        let ext = RealExtension(URL(fileURLWithPath: args[1]))
        let instance = try VZVirtualMachineInstance { config in
            config.cpus = 2
            config.memoryInBytes = 512 * 1024 * 1024
            config.kernel = Kernel(path: URL(fileURLWithPath: args[0]), platform: .linuxArm)
            config.initialFilesystem = Mount.share(source: args[2], destination: "/", options: ["ro"])
            config.bootLog = .file(path: URL(fileURLWithPath: args[2]).appendingPathComponent("boot.log"))
            config.extensions = [ext]
        }
        emit("real_package_instance_created")
        if agentMode {
            do {
                try await instance.start()
                emit("real_package_agent_connected")
                try await Task.sleep(for: .seconds(5))
                try await instance.stop()
                await MainActor.run { ext.provider.backend.releaseAfterStop() }
                emit("real_package_vm_stopped_and_released", ["actual_package_linked": true,
                     "vminitd_agent_lifecycle": true])
                return
            } catch {
                emit("real_package_agent_error", ["error": String(describing: error)])
                if await stopVZ(instance) {
                    await MainActor.run { ext.provider.backend.releaseAfterStop() }
                }
                throw error
            }
        }
        // Diagnostic fallback uses the actual instance's public VZ object/queue.
        try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
            instance.vmQueue.async {
                instance.vzVirtualMachine.start { result in continuation.resume(with: result) }
            }
        }
        emit("real_package_vm_started")
        try await Task.sleep(for: .seconds(3))
        guard await stopVZ(instance) else { throw ProbeError.bounds }
        await MainActor.run { ext.provider.backend.releaseAfterStop() }
        emit("real_package_vm_stopped_and_released", ["actual_package_linked": true,
              "vminitd_agent_lifecycle": false])
    }

    static func stopVZ(_ instance: VZVirtualMachineInstance) async -> Bool {
        await withCheckedContinuation { (continuation: CheckedContinuation<Bool, Never>) in
            instance.vmQueue.async {
                if instance.vzVirtualMachine.state == .stopped { continuation.resume(returning: true); return }
                instance.vzVirtualMachine.stop { error in
                    emit("real_cleanup_stop", ["error": String(describing: error)])
                    continuation.resume(returning: error == nil && instance.vzVirtualMachine.state == .stopped)
                }
            }
        }
    }
}
