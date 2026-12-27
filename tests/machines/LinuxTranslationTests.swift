import Foundation
import Virtualization

@main
enum LinuxTranslationTests {
    static func main() throws {
        let capability = LinuxTranslation.capability()
        let json = try JSONSerialization.data(withJSONObject: capability, options: .sortedKeys)
        print(String(decoding: json, as: UTF8.self))
        guard let available = capability["available"] as? Bool,
              let reason = capability["reason"] as? String, !reason.isEmpty,
              let tag = capability["tag"] as? String else {
            fatalError("Missing translation capability fields.")
        }
        try VZVirtioFileSystemDeviceConfiguration.validateTag(tag)
        let config = VZVirtualMachineConfiguration()
        try LinuxTranslation.configure(config)
        precondition(config.directorySharingDevices.isEmpty)

        func expectFailure(_ mode: String) {
            do {
                try LinuxTranslation.configure(config, mode: mode)
                fatalError("Unexpected success for mode '\(mode)'.")
            } catch {
                precondition(!error.localizedDescription.isEmpty)
            }
        }
        for mode in ["", "auto", "Rosetta", "rosetta "] {
            expectFailure(mode)
        }
        precondition(config.directorySharingDevices.isEmpty)
        if !available {
            expectFailure("rosetta")
            precondition(config.directorySharingDevices.isEmpty)
            return
        }
        #if arch(arm64)
        let existing = VZVirtioFileSystemDeviceConfiguration(tag: tag)
        config.directorySharingDevices = [existing]
        expectFailure("rosetta")
        precondition(config.directorySharingDevices.count == 1 && existing.share == nil)
        existing.tag = "unrelated"
        try LinuxTranslation.configure(config, mode: "rosetta")
        try LinuxTranslation.configure(config, mode: "rosetta")
        precondition(config.directorySharingDevices.count == 2)
        let device = config.directorySharingDevices.last as? VZVirtioFileSystemDeviceConfiguration
        precondition(device?.tag == tag && device?.share is VZLinuxRosettaDirectoryShare)
        try LinuxTranslation.configure(config, mode: "native")
        precondition(config.directorySharingDevices.count == 1)
        precondition(config.directorySharingDevices.first === existing)
        #else
        fatalError("Translation must be unavailable on Intel.")
        #endif
    }
}
