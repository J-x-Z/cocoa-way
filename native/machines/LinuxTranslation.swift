import Foundation
import Virtualization

enum LinuxTranslation {
    private static let tag = "rosetta"

    private static func makeShare(probing: Bool = false) throws -> VZDirectoryShare {
        #if arch(arm64)
        guard VZVirtualMachine.isSupported else {
            throw WorkerError("Linux x86_64 translation is unavailable because virtualization is not supported.")
        }
        // macOS 27 includes Linux translation independently of Rosetta for Mac apps.
        if #unavailable(macOS 27) {
            switch VZLinuxRosettaDirectoryShare.availability {
            case .installed:
                break
            case .notInstalled:
                throw WorkerError("The Rosetta runtime for Linux x86_64 translation is not installed.")
            case .notSupported:
                throw WorkerError("Linux x86_64 translation is not supported on this Mac.")
            @unknown default:
                throw WorkerError("The Linux x86_64 translation runtime has an unknown availability status.")
            }
        }
        do {
            return try VZLinuxRosettaDirectoryShare()
        } catch {
            if probing { throw WorkerError("The Linux x86_64 translation runtime is unavailable.") }
            throw WorkerError("The Linux x86_64 translation runtime is unavailable. \(error.localizedDescription)")
        }
        #else
        throw WorkerError("Linux x86_64 translation requires a native Apple silicon helper and an ARM64 Linux VM.")
        #endif
    }

    static func capability() -> [String: Any] {
        do {
            // Check the runtime without attaching it to any VM or requesting installation.
            _ = try makeShare(probing: true)
            return ["available": true, "tag": tag,
                    "reason": "Linux x86_64 user-space translation is available. Guest setup is required."]
        } catch {
            return ["available": false, "tag": tag, "reason": error.localizedDescription]
        }
    }

    private static func isTranslation(_ device: VZDirectorySharingDeviceConfiguration) -> Bool {
        #if arch(arm64)
        return (device as? VZVirtioFileSystemDeviceConfiguration)?.share is VZLinuxRosettaDirectoryShare
        #else
        return false
        #endif
    }

    static func configure(_ config: VZVirtualMachineConfiguration, mode: String = "native") throws {
        guard mode == "native" || mode == "rosetta" else {
            throw WorkerError("Expected Linux translation mode 'native' or 'rosetta'.")
        }
        if mode == "native" {
            config.directorySharingDevices.removeAll(where: isTranslation)
            return
        }
        for case let device as VZVirtioFileSystemDeviceConfiguration in config.directorySharingDevices
            where device.tag == tag {
            if isTranslation(device) { return }
            throw WorkerError("The Linux translation tag '\(tag)' is already in use.")
        }
        try VZVirtioFileSystemDeviceConfiguration.validateTag(tag)
        let device = VZVirtioFileSystemDeviceConfiguration(tag: tag)
        device.share = try makeShare()
        config.directorySharingDevices.append(device)
    }
}
