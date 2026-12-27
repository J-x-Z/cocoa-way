import Foundation
import Virtualization
#if !G0_SOURCE_CONTRACT_TEST
import Containerization
import ContainerizationExtras
#endif

// Mutable device state is confined to the main device queue, never the VM queue.
// Retain this extension until AFTER instance.stop() completes, then call releaseAfterStop().
final class ContainerizationG0Extension: VZInstanceExtension, @unchecked Sendable {
    private let provider = DeviceProvider()

    func configureVZ(_ config: inout VZVirtualMachineConfiguration,
                     allocator: any AddressAllocator<Character>,
                     storageDeviceCount: Int, mountsByID: [String: [Mount]]) throws {
        appendProbeDevice(to: config, provider: provider)
    }

    func didCreate(_ instance: VZVirtualMachineInstance) throws {}
    func willStop(_ instance: VZVirtualMachineInstance) async throws {
        // This upstream hook is BEFORE vm.stop(), so freeing mapped memory here is unsafe.
    }

    @MainActor func releaseAfterStop() {
        // Caller must first await instance.stop(), or observe stopped on instance.vmQueue.
        provider.backend.releaseAfterStop()
    }
}
