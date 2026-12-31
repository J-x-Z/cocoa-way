import Foundation
import Virtualization
import Darwin

final class VMObserver: NSObject, VZVirtualMachineDelegate {
    let backend: ProbeDevice
    init(_ backend: ProbeDevice) { self.backend = backend }
    func guestDidStop(_ virtualMachine: VZVirtualMachine) {
        emit("guest_stopped")
        backend.releaseAfterStop()
        exit(0)
    }
    func virtualMachine(_ virtualMachine: VZVirtualMachine, didStopWithError error: Error) {
        emit("vm_failed", ["error": String(describing: error)])
        backend.releaseAfterStop()
        exit(1)
    }
}

let arguments = Array(CommandLine.arguments.dropFirst())
if arguments == ["selftest"] { exit(runSelfTests() ? 0 : 1) }
guard arguments.count >= 2, ["validate", "boot"].contains(arguments[0]),
      arguments[0] != "validate" || arguments.count == 2,
      arguments[0] != "boot" || arguments.count == 3 || arguments.count == 4 else {
    fputs("usage: gpu-vz-probe validate KERNEL | boot KERNEL INITRAMFS [DEVICE_ID]\n", stderr)
    exit(64)
}
emit("environment", ["os": ProcessInfo.processInfo.operatingSystemVersionString,
                     "page_size": getpagesize(), "vz_supported": VZVirtualMachine.isSupported,
                     "maximum_shared_regions": VZCustomVirtioDeviceConfiguration.maximumAllowedSharedMemoryRegionCount])
let provider = DeviceProvider()
if arguments[0] == "boot" {
    let id: UInt16
    if arguments.count == 4 {
        guard let parsed = UInt16(arguments[3]), [3, 16, 63].contains(parsed) else {
            fputs("boot supports lab ID 63, console IRQ ID 3, or passive identity-only ID 16\n", stderr); exit(64)
        }
        id = parsed
    } else { id = 63 }
    let config = makeConfiguration(kernel: arguments[1], id: id, shared: true, provider: provider)
    let loader = config.bootLoader as! VZLinuxBootLoader
    loader.commandLine = "console=hvc0 panic=0 rdinit=/init pci=nomsi"
    if id == 16 { loader.commandLine += " virtio_gpu.modeset=0" }
    if arguments.count > 2 { loader.initialRamdiskURL = URL(fileURLWithPath: arguments[2]) }
    let console = VZVirtioConsoleDeviceSerialPortConfiguration()
    console.attachment = VZFileHandleSerialPortAttachment(fileHandleForReading: nil,
                                                         fileHandleForWriting: .standardError)
    config.serialPorts = [console]
    do { try config.validate() } catch {
        emit("boot_validation_failed", ["error": String(describing: error)])
        exit(1)
    }
    let vm = VZVirtualMachine(configuration: config, queue: .main)
    let observer = VMObserver(provider.backend)
    vm.delegate = observer
    vm.start { result in
        switch result {
        case .success: emit("vm_started")
        case .failure(let error):
            emit("vm_start_failed", ["error": String(describing: error)])
            exit(1)
        }
    }
    DispatchQueue.main.asyncAfter(deadline: .now() + 20) {
        emit("timeout", ["state": vm.state.rawValue])
        if vm.canStop {
            vm.stop { error in
                emit("vm_stop_completed", ["error": String(describing: error)])
                if error == nil && vm.state == .stopped { provider.backend.releaseAfterStop() }
                exit(2)
            }
        } else { exit(2) }
    }
    withExtendedLifetime((provider, vm, observer)) { dispatchMain() }
}
for id: UInt16 in [4, 16, 63, 0xfffe] {
    for shared in [false, true] {
        let config = makeConfiguration(kernel: arguments[1], id: id, shared: shared, provider: provider)
        do {
            try config.validate()
            emit("configuration_accepted", ["device_id": id, "shared_memory": shared])
        } catch {
            let error = error as NSError
            emit("configuration_rejected", ["device_id": id, "shared_memory": shared,
                                             "domain": error.domain, "code": error.code,
                                             "description": error.localizedDescription,
                                             "user_info": String(describing: error.userInfo)])
        }
    }
}
