import Foundation
import Virtualization

// Explicit test doubles for unrelated upstream types, NOT a Containerization runtime.
public struct Mount: Sendable {}
public final class VZVirtualMachineInstance: Sendable {}
struct UnusedAllocator: AddressAllocator {
    func allocate() throws -> Character { "a" }
    func reserve(_ address: Character) throws {}
    func release(_ address: Character) throws {}
    func disableAllocator() -> Bool { true }
}

@main struct ContractTest {
    static func main() throws {
        let ext = ContainerizationG0Extension()
        var configuration = VZVirtualMachineConfiguration()
        let existing = VZCustomVirtioDeviceConfiguration()
        existing.deviceID = 4
        configuration.customVirtioDevices = [existing]
        try ext.configureVZ(&configuration, allocator: UnusedAllocator(), storageDeviceCount: 0, mountsByID: [:])
        precondition(configuration.customVirtioDevices.count == 2)
        precondition(configuration.customVirtioDevices[0].deviceID == 4)
        precondition(configuration.customVirtioDevices[1].deviceID == 63)
        precondition(configuration.customVirtioDevices[1].provider != nil)
        precondition(configuration.customVirtioDevices[1].sharedMemoryRegions.count == 1)
        emit("containerization_source_contract_pass", ["preserves_existing_devices": true,
             "actual_package_linked": false, "full_lifecycle_tested": false])
    }
}
