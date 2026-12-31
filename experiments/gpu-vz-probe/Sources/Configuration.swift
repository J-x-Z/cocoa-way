import Foundation
import Virtualization

func emit(_ event: String, _ fields: [String: Any] = [:]) {
    var record = fields
    record["event"] = event
    record["time"] = ISO8601DateFormatter().string(from: Date())
    let data = try! JSONSerialization.data(withJSONObject: record, options: [.sortedKeys])
    FileHandle.standardOutput.write(data + Data([10]))
}

final class DeviceProvider: NSObject, VZCustomVirtioDeviceConfigurationDelegate {
    let backend = ProbeDevice()
    let console = ConsoleIRQ()
    func customVirtioConfiguration(_ configuration: VZCustomVirtioDeviceConfiguration,
                                   didCreateDevice device: VZCustomVirtioDevice) {
        emit("device_created", ["device_id": configuration.deviceID])
        if configuration.deviceID == 63 { backend.attach(device) }
        if configuration.deviceID == 3 { device.delegate = console }
    }
}

func appendProbeDevice(to configuration: VZVirtualMachineConfiguration, id: UInt16 = 63,
                       shared: Bool = true, provider: DeviceProvider) {
    let custom = VZCustomVirtioDeviceConfiguration()
    custom.deviceID = id
    custom.pciClassID = id == 16 ? 0x03 : id == 3 ? 0x07 : 0xff
    custom.pciSubclassID = id == 3 ? 0x80 : 0
    custom.virtioQueueCount = id == 16 || id == 3 ? 2 : 1
    if id == 63 {
        custom.mandatoryFeatures.subset0 = 4
        custom.optionalFeatures.subset0 = 3
    }
    custom.provider = VZCustomVirtioDeviceDelegateProvider(deviceQueue: .main, delegate: provider)
    if shared {
        custom.sharedMemoryRegions = [VZVirtioSharedMemoryRegionConfiguration(regionID: 0, size: 65536)]
    }
    configuration.customVirtioDevices.append(custom)
}

func makeConfiguration(kernel: String, id: UInt16, shared: Bool,
                       provider: DeviceProvider) -> VZVirtualMachineConfiguration {
    let configuration = VZVirtualMachineConfiguration()
    configuration.cpuCount = 2
    configuration.memorySize = 512 * 1024 * 1024
    configuration.platform = VZGenericPlatformConfiguration()
    configuration.bootLoader = VZLinuxBootLoader(kernelURL: URL(fileURLWithPath: kernel))
    appendProbeDevice(to: configuration, id: id, shared: shared, provider: provider)
    return configuration
}
