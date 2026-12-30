import Foundation
import Security
import Virtualization

struct Host {
    #if arch(arm64)
    static let arch = "arm64"
    #elseif arch(x86_64)
    static let arch = "x86_64"
    #endif

    enum Unavailable: String, LocalizedError {
        case signing = "Rebuild or re-sign cocoa-way-vm with com.apple.security.virtualization enabled."
        case translated = "Run the native arm64 cocoa-way-vm helper instead of using Rosetta."
        case unsupported = "Virtualization is unavailable. Run the native helper on a supported Mac with virtualization enabled."

        var errorDescription: String? { rawValue }
    }

    let minCPUs: Int
    let maxCPUs: Int
    let minMiB: Int
    let maxMiB: Int

    init() throws {
        guard let task = SecTaskCreateFromSelf(nil),
              SecTaskCopyValueForEntitlement(task, "com.apple.security.virtualization" as CFString, nil)
                as? Bool == true else {
            throw Unavailable.signing
        }
        #if arch(x86_64)
        var translated: Int32 = 0
        var length = MemoryLayout.size(ofValue: translated)
        if sysctlbyname("sysctl.proc_translated", &translated, &length, nil, 0) == 0, translated != 0 {
            throw Unavailable.translated
        }
        #endif
        guard VZVirtualMachine.isSupported else {
            throw Unavailable.unsupported
        }
        minCPUs = VZVirtualMachineConfiguration.minimumAllowedCPUCount
        maxCPUs = VZVirtualMachineConfiguration.maximumAllowedCPUCount
        // Keep the effective Linux minimum even when VZ permits less.
        minMiB = max(512, Int(VZVirtualMachineConfiguration.minimumAllowedMemorySize >> 20))
        maxMiB = Int(VZVirtualMachineConfiguration.maximumAllowedMemorySize >> 20)
    }
}

private struct Metadata {
    let name: String
    let cpus: Int
    let memory: UInt64
    let diskSize: Int64
    let installer: String?

    init(_ data: Data, id: String, host: Host, macOS: Bool, translation: String) throws {
        guard let json = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw WorkerError("Expected a JSON object in machine.json.")
        }
        func integer(_ key: String) throws -> Int {
            guard let n = json[key] as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID(),
                  !CFNumberIsFloatType(n), let value = Int(n.stringValue) else {
                throw WorkerError("Expected an integer for \(key) in machine.json.")
            }
            return value
        }
        guard try integer("version") == 1, json["id"] as? String == id else {
            throw WorkerError("Unsupported machine.json version or mismatched machine ID.")
        }
        let provider = json["provider"] ?? "linux"
        let mode = json["translation"] ?? "native"
        guard provider as? String == (macOS ? "macos" : "linux"),
              mode as? String == translation, !macOS || translation == "native" else {
            throw WorkerError("The requested backend does not match the saved machine.")
        }
        guard let name = json["name"] as? String, (1...60).contains(name.unicodeScalars.count),
              !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              !name.unicodeScalars.contains(where: { $0.properties.generalCategory == .control }) else {
            throw WorkerError("Expected a machine name of 1 to 60 characters.")
        }
        self.name = name
        guard json["arch"] as? String == Host.arch else {
            throw WorkerError("The guest architecture must be \(Host.arch) on this Mac.")
        }
        cpus = try integer("cpus")
        let mib = try integer("memory_mib")
        let gib = try integer("disk_gib")
        guard (host.minCPUs...host.maxCPUs).contains(cpus),
              (host.minMiB...host.maxMiB).contains(mib), (1...16384).contains(gib) else {
            throw WorkerError("Invalid CPU count, memory or disk size. Check the host limits with --probe.")
        }
        memory = UInt64(mib) << 20
        diskSize = Int64(gib) << 30
        if let path = json["installer"], !(path is NSNull) {
            guard let path = path as? String, path.hasPrefix("/"), !path.utf8.contains(0),
                  path.lowercased().hasSuffix(macOS ? ".ipsw" : ".iso") else {
                throw WorkerError("Choose matching local installation media.")
            }
            installer = path
        } else {
            installer = nil
        }
    }
}

/// Private developer kit only. Never take grants from VM metadata.
struct SurfaceOptions {
    enum Clipboard { case off, text, textAndPNG }
    let clipboard: Clipboard
    let playback: Bool
    let onDemand: Bool
    let bridgeMedia: Bool
    let manualStart: Bool

    init?(_ args: ArraySlice<String>) {
        manualStart = args.last == "--manual-start"
        let tools = args.dropLast(manualStart ? 1 : 0)
        bridgeMedia = tools.last == "--bridge-media"
        guard !bridgeMedia || manualStart else { return nil }
        let media = tools.dropLast(bridgeMedia ? 1 : 0)
        playback = media.last == "--audio-output"
        let display = media.dropLast(playback ? 1 : 0)
        onDemand = display.last == "--on-demand"
        switch Array(display.dropLast(onDemand ? 1 : 0)) {
        case ["--surface-viewer"]: clipboard = .off
        case ["--surface-viewer", "--clipboard-text"]: clipboard = .text
        case ["--surface-viewer", "--clipboard-text", "--clipboard-png"]: clipboard = .textAndPNG
        default: return nil
        }
    }
}

struct Machine {
    let name: String
    let configuration: VZVirtualMachineConfiguration
    let linuxOffline: Bool
    let preparedInodes: [UInt64]
    let restoreImage: BundleFile?
    let selectedMedia: SelectedMedia?
    let guestPort: FileHandle?
    #if SURFACE_KIT
    let viewerLaunch: SurfaceViewer?
    #endif
    private let files: [BundleFile]

    init(bundle: String, id: String, host: Host, prepare: Bool, installer: Bool,
         macOS: Bool = false, translation: String = "native", linuxOffline: Bool = false,
         guestTools: Bool = false,
         viewer: SurfaceOptions? = nil, selection: SelectedMedia.Grant? = nil) async throws {
        guard !linuxOffline || (!prepare && !macOS) else {
            throw WorkerError("Offline mode requires a Linux run.")
        }
        guard selection == nil || (!prepare && !installer && !macOS && !guestTools && viewer == nil) else {
            throw WorkerError("Invalid one-time media boot mode.")
        }
        #if SURFACE_KIT
        guard viewer == nil || (!macOS && !installer && !prepare) else {
            throw WorkerError("The surface viewer requires a normal Linux boot.")
        }
        let executable = try viewer.map { _ in try SurfaceViewer.executable() }
        #else
        guard viewer == nil else { throw WorkerError("Viewer not included in this worker.") }
        #endif
        guard !guestTools || (!macOS && !installer && !prepare) else {
            throw WorkerError("Guest Tools require a normal Linux boot.")
        }
        guard id.utf8.count == 32, id.utf8.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) }) else {
            throw WorkerError("Expected a 32-character lowercase hexadecimal machine ID.")
        }
        let directory = try BundleFile(bundle, flags: O_RDONLY | O_DIRECTORY)
        // Keep a second lease independent of MachineID.bin for the full VM lifetime.
        try directory.lock()
        let locked: BundleFile?
        if prepare {
            try directory.requireAbsent("EFI.bin")
            try directory.requireAbsent("MachineID.bin")
            locked = nil
        } else {
            locked = try BundleFile("MachineID.bin", in: directory)
            try locked?.lock()
        }
        let metadata = try BundleFile("machine.json", in: directory)
        let spec = try Metadata(metadata.read(limit: 64 * 1024), id: id, host: host,
                                macOS: macOS, translation: translation)
        name = spec.name
        let disk = try BundleFile("Disk.raw", in: directory, flags: O_RDWR)
        if let expected = ProcessInfo.processInfo.environment["COCOA_WAY_VM_STORAGE"] {
            let found = try "\(directory.inode()):\(disk.inode())"
            guard expected == found else {
                throw WorkerError("Virtual machine files changed during setup.")
            }
        } else if selection?.mode == .installerOnce {
            throw WorkerError("Virtual machine files changed during setup.")
        }
        guard try disk.check() == spec.diskSize else {
            throw WorkerError("Disk.raw size does not match disk_gib.")
        }
        var held = [directory, metadata, disk]
        var storage: [VZStorageDeviceConfiguration] = []
        var media: BundleFile?
        if installer || (prepare && (macOS || spec.installer != nil)) {
            guard let path = spec.installer else {
                throw WorkerError("No installation media is configured.")
            }
            let file = try BundleFile(path)
            if !macOS {
                try file.checkInstaller()
                let image = try VZDiskImageStorageDeviceAttachment(url: file.url, readOnly: true)
                storage.append(VZUSBMassStorageDeviceConfiguration(attachment: image))
            }
            held.append(file)
            media = file
        }
        restoreImage = macOS && installer ? media : nil
        let image = try VZDiskImageStorageDeviceAttachment(url: disk.url, readOnly: false)
        storage.append(VZVirtioBlockDeviceConfiguration(attachment: image))
        selectedMedia = try selection.map {
            try SelectedMedia(grant: $0, excluding: disk, installer: spec.installer, arch: Host.arch, windows: false)
        }
        if let selectedMedia {
            let attachment = try VZDiskImageStorageDeviceAttachment(url: selectedMedia.file.url, readOnly: true)
            try selectedMedia.check()
            let device = VZUSBMassStorageDeviceConfiguration(attachment: attachment)
            if selectedMedia.mode == .installerOnce { storage.insert(device, at: 0) }
            else { storage.append(device) }
        }
        #if SURFACE_KIT
        if viewer?.bridgeMedia == true {
            let tools = try SurfaceViewer.toolsDisk()
            let readOnly = try VZDiskImageStorageDeviceAttachment(url: tools.url, readOnly: true)
            try tools.check()
            storage.append(VZUSBMassStorageDeviceConfiguration(attachment: readOnly))
            held.append(tools)
        }
        #endif

        let identity = try locked ?? BundleFile("MachineID.bin", in: directory, flags: O_RDWR | O_EXCL | O_CREAT)
        var newEFI: BundleFile?
        var validated = false
        defer {
            if prepare && !validated {
                newEFI?.discardNewFile()
                identity.discardNewFile()
            }
        }
        held.append(identity)
        let efiURL = directory.url.appendingPathComponent("EFI.bin", isDirectory: false)
        if prepare { try identity.lock() }
        let config = VZVirtualMachineConfiguration()
        config.cpuCount = spec.cpus
        config.memorySize = spec.memory
        config.storageDevices = storage
        if linuxOffline {
            config.networkDevices = []
        } else {
            let network = VZVirtioNetworkDeviceConfiguration()
            network.attachment = VZNATNetworkDeviceAttachment()
            config.networkDevices = [network]
        }
        config.entropyDevices = [VZVirtioEntropyDeviceConfiguration()]
        let catalog = guestTools && viewer != nil ? try GuestPort.channel() : nil
        if let catalog {
            guestPort = catalog.host
        } else {
            guestPort = guestTools ? try GuestPort.attach(to: config) : nil
        }
        #if SURFACE_KIT
        if let executable, let viewer {
            viewerLaunch = try SurfaceViewer(viewer: executable, config: config, options: viewer, catalog: catalog)
        } else {
            viewerLaunch = nil
        }
        #endif
        let existing = prepare ? nil : try BundleFile("EFI.bin", in: directory, flags: O_RDWR)
        let maxFirmware = Int64(macOS ? 512 : 64) << 20
        if let existing, try !(512...maxFirmware).contains(existing.check()) {
            throw WorkerError("Invalid EFI.bin size.")
        }
        if macOS {
            try await MacGuest.configure(config, identity: identity, storage: efiURL,
                                         prepare: prepare, media: media)
        } else {
            try LinuxTranslation.configure(config, mode: translation)
            try Self.configureLinux(config, identity: identity, storage: efiURL, prepare: prepare)
        }
        let efi = try existing ?? BundleFile("EFI.bin", in: directory, flags: O_RDWR)
        if prepare { newEFI = efi }
        guard try (512...maxFirmware).contains(efi.check()) else {
            throw WorkerError("Invalid EFI.bin size.")
        }
        held.append(efi)
        try config.validate()
        guard !linuxOffline || config.networkDevices.isEmpty else {
            throw WorkerError("Offline Linux requires a VM without network devices.")
        }
        self.linuxOffline = linuxOffline
        // VZ takes file URLs, not descriptors. Recheck the named objects after attachment.
        for file in held { try file.check() }
        try selectedMedia?.check()
        guard try disk.check() == spec.diskSize else {
            throw WorkerError("Disk.raw changed during validation.")
        }
        preparedInodes = prepare ? try [identity.inode(), efi.inode()] : []
        files = held
        configuration = config
        validated = true
    }

    private static func configureLinux(_ config: VZVirtualMachineConfiguration, identity: BundleFile,
                                       storage: URL, prepare: Bool) throws {
        let loader = VZEFIBootLoader()
        let platform = VZGenericPlatformConfiguration()
        if prepare {
            let identifier = VZGenericMachineIdentifier()
            let data = identifier.dataRepresentation
            guard (1...4096).contains(data.count) else {
                throw WorkerError("Unsupported virtual machine identifier size.")
            }
            try identity.handle.write(contentsOf: data)
            platform.machineIdentifier = identifier
            loader.variableStore = try VZEFIVariableStore(creatingVariableStoreAt: storage, options: [])
        } else {
            guard let identifier = try VZGenericMachineIdentifier(dataRepresentation: identity.read(limit: 4096)) else {
                throw WorkerError("Invalid MachineID.bin.")
            }
            platform.machineIdentifier = identifier
            loader.variableStore = VZEFIVariableStore(url: storage)
        }
        config.platform = platform
        config.bootLoader = loader
        config.keyboards = [VZUSBKeyboardConfiguration()]
        config.pointingDevices = [VZUSBScreenCoordinatePointingDeviceConfiguration()]
        let graphics = VZVirtioGraphicsDeviceConfiguration()
        graphics.scanouts = [VZVirtioGraphicsScanoutConfiguration(widthInPixels: 1280, heightInPixels: 800)]
        config.graphicsDevices = [graphics]
    }
}
