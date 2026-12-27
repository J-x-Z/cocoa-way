import Foundation
import Virtualization

enum MacGuest {
    static func capability() -> [String: Any] {
        #if arch(arm64)
        return ["available": true, "media": "ipsw"]
        #else
        return ["available": false, "reason": "macOS guests require Apple silicon."]
        #endif
    }

    static func configure(_ config: VZVirtualMachineConfiguration, identity: BundleFile,
                          storage: URL, prepare: Bool, media: BundleFile?) async throws {
        #if arch(arm64)
        var restore: VZMacOSRestoreImage?
        if let media {
            guard try media.check() >= 65536,
                  try media.handle.read(upToCount: 4) == Data([0x50, 0x4b, 3, 4]) else {
                throw WorkerError("Select a valid macOS restore image (.ipsw).")
            }
            restore = try await VZMacOSRestoreImage.image(from: media.url)
            try media.check()
        }
        try platform(config, identity: identity, storage: storage, prepare: prepare, restore: restore)
        #else
        throw WorkerError("macOS guests require Apple silicon.")
        #endif
    }

    #if arch(arm64)
    // Preserve the hardware model and unique identifier together. A normal boot must
    // never fetch the latest model, replace persistent storage, or need the IPSW.
    private struct PlatformRecord: Codable {
        let model: Data
        let identifier: Data
    }

    static func platform(_ config: VZVirtualMachineConfiguration, identity: BundleFile,
                         storage: URL, prepare: Bool, restore: VZMacOSRestoreImage?) throws {
        var required: VZMacHardwareModel?
        if let restore {
            guard restore.isSupported, let requirements = restore.mostFeaturefulSupportedConfiguration,
                  requirements.hardwareModel.isSupported else {
                throw WorkerError("This macOS restore image is not supported by this Mac.")
            }
            let cpu = requirements.minimumSupportedCPUCount
            let memory = requirements.minimumSupportedMemorySize
            guard config.cpuCount >= cpu, config.memorySize >= memory else {
                throw WorkerError("This macOS image requires at least \(cpu) CPUs and \(memory >> 20) MiB of memory.")
            }
            required = requirements.hardwareModel
        }

        let platform = VZMacPlatformConfiguration()
        if prepare {
            guard let model = required else { throw WorkerError("Choose a macOS restore image (.ipsw).") }
            let identifier = VZMacMachineIdentifier()
            let record = PlatformRecord(model: model.dataRepresentation, identifier: identifier.dataRepresentation)
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.sortedKeys]
            let data = try encoder.encode(record)
            guard data.count <= 65536 else { throw WorkerError("Unsupported macOS platform record size.") }
            try identity.handle.write(contentsOf: data)
            try identity.handle.synchronize()
            platform.hardwareModel = model
            platform.machineIdentifier = identifier
            platform.auxiliaryStorage = try VZMacAuxiliaryStorage(creatingStorageAt: storage,
                                                                  hardwareModel: model, options: [])
        } else {
            let record = try JSONDecoder().decode(PlatformRecord.self, from: identity.read(limit: 65536))
            guard let model = VZMacHardwareModel(dataRepresentation: record.model), model.isSupported,
                  let identifier = VZMacMachineIdentifier(dataRepresentation: record.identifier) else {
                throw WorkerError("Invalid or unsupported macOS machine identity.")
            }
            if let required, required.dataRepresentation != record.model {
                throw WorkerError("The restore image does not match the saved virtual Mac model.")
            }
            platform.hardwareModel = model
            platform.machineIdentifier = identifier
            platform.auxiliaryStorage = VZMacAuxiliaryStorage(url: storage)
        }
        config.platform = platform
        config.bootLoader = VZMacOSBootLoader()
        let graphics = VZMacGraphicsDeviceConfiguration()
        graphics.displays = [VZMacGraphicsDisplayConfiguration(widthInPixels: 2048,
                                                                heightInPixels: 1280, pixelsPerInch: 144)]
        config.graphicsDevices = [graphics]
        config.keyboards = [VZUSBKeyboardConfiguration()]
        config.pointingDevices = [VZMacTrackpadConfiguration(), VZUSBScreenCoordinatePointingDeviceConfiguration()]
    }
    #endif
}
