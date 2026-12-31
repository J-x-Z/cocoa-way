import Darwin
import Foundation

enum WindowsQEMU {
    static let limitations = "Experimental, offline QEMU. Supply a matching Windows ISO or MBR FAT32 setup .raw and any required drivers. " +
        "No TPM 2.0 (swtpm) or Secure Boot: Windows 11 requirements are not met. " +
        "Manage the separate Cocoa window in QEMU; closing it may stop the VM."

    static func capability(arch: String) -> [String: Any] {
        do {
            let profile = try QEMUProfile(arch: arch)
            return ["available": true, "provider": profile.provider, "arch": arch,
                    "accelerator": profile.arm ? "hvf" : "tcg", "console_reopen": false,
                    "tpm": false, "secure_boot": false, "network": false,
                    "limitations": limitations]
        } catch {
            // File-open errors can contain an absolute Cellar path.
            let reason = (error as? QEMUProfile.Unavailable ?? .installation).rawValue
            return ["available": false, "reason": reason]
        }
    }

    static func execute(bundle: String, id: String, arch: String, prepare: Bool, installer: Bool,
                        diagnostics: Bool = false, selection: SelectedMedia.Grant? = nil) -> Never {
        let parent = getppid()
        do {
            if diagnostics && (arch != "arm64" || prepare || installer || selection != nil) {
                throw WorkerError("Windows Guest Tools require an ARM64 disk boot.")
            }
            let profile = try QEMUProfile(arch: arch)
            let machine = try QEMUMachine(bundle: bundle, id: id, profile: profile,
                                          prepare: prepare, installer: installer, selection: selection)
            if prepare {
                ProtocolIO.report("prepared", preparedInodes: machine.preparedInodes)
            } else {
                guard parent > 1, getppid() == parent else {
                    throw WorkerError("Parent disconnected before QEMU startup.")
                }
                ProtocolIO.report("starting", limitations)
                let usePort = diagnostics || machine.selectedMedia?.mode == .windowsDiagnosticsISO
                try QEMUSession.run(machine, parent: parent, diagnostics: usePort)
                ProtocolIO.report("stopped")
            }
        } catch {
            ProtocolIO.report("failed", String(error.localizedDescription.prefix(512)))
        }
        dispatchMain()
    }
}

struct QEMUProfile {
    enum Unavailable: String, LocalizedError {
        case architecture = "Expected arm64 or x86_64 for Windows."
        case hypervisor = "Windows ARM64 needs Hypervisor.framework on Apple silicon."
        case native = "Windows ARM64 requires a native Apple silicon helper."
        case installation = "A local Homebrew QEMU installation with EDK2 is required."
        case permissions = "Check QEMU and EDK2 file ownership and permissions."
        case firmware = "Missing QEMU executable or invalid EDK2 firmware."

        var errorDescription: String? { rawValue }
    }

    let arm: Bool
    var provider: String { arm ? "windows-hvf" : "windows-tcg" }
    var arch: String { arm ? "arm64" : "x86_64" }
    let binary: BundleFile
    var executable: String { binary.url.path }
    let resources: String
    let code: BundleFile
    let template: BundleFile

    init(arch: String) throws {
        guard arch == "arm64" || arch == "x86_64" else {
            throw Unavailable.architecture
        }
        arm = arch == "arm64"
        #if arch(arm64)
        let prefix = "/opt/homebrew"
        var hv: Int32 = 0
        var size = MemoryLayout.size(ofValue: hv)
        if arm && (sysctlbyname("kern.hv_support", &hv, &size, nil, 0) != 0 || hv != 1) {
            throw Unavailable.hypervisor
        }
        #else
        let prefix = "/usr/local"
        guard !arm else { throw Unavailable.native }
        #endif

        // Resolve Homebrew's opt link once. Never mix versions or consult PATH.
        let root = URL(fileURLWithPath: prefix + "/opt/qemu", isDirectory: true).resolvingSymlinksInPath()
        guard root.deletingLastPathComponent().path == prefix + "/Cellar/qemu" else {
            throw Unavailable.installation
        }
        binary = try BundleFile(root.path + "/bin/qemu-system-" + (arm ? "aarch64" : "x86_64"))
        resources = root.path + "/share/qemu"
        code = try BundleFile(resources + (arm ? "/edk2-aarch64-code.fd" : "/edk2-x86_64-code.fd"))
        template = try BundleFile(resources + (arm ? "/edk2-arm-vars.fd" : "/edk2-i386-vars.fd"))
        for file in [binary, code, template] {
            var info = stat()
            guard fstat(file.handle.fileDescriptor, &info) == 0,
                  info.st_uid == 0 || info.st_uid == geteuid(),
                  info.st_mode & (S_IWGRP | S_IWOTH) == 0, info.st_size > 0 else {
            throw Unavailable.permissions
            }
        }
        let flashSize = 512...Int64(64 * 1024 * 1024)
        guard access(executable, X_OK) == 0, try flashSize.contains(code.check()),
              try flashSize.contains(template.check()) else {
            throw Unavailable.firmware
        }
    }
}

private struct QEMUMetadata {
    let cpus: Int
    let memory: Int
    let diskSize: Int64
    let installer: String?

    init(_ data: Data, id: String, profile: QEMUProfile) throws {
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
        guard try integer("version") == 1, json["id"] as? String == id,
              json["provider"] as? String == profile.provider, json["arch"] as? String == profile.arch else {
            throw WorkerError("Windows machine ID, version or provider does not match the requested profile.")
        }
        guard let name = json["name"] as? String, (1...60).contains(name.unicodeScalars.count),
              !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              !name.unicodeScalars.contains(where: { $0.properties.generalCategory == .control }) else {
            throw WorkerError("Expected a machine name of 1 to 60 characters.")
        }
        cpus = try integer("cpus")
        memory = try integer("memory_mib")
        let gib = try integer("disk_gib")
        let host = ProcessInfo.processInfo
        guard cpus >= 1, cpus <= host.processorCount, memory >= 512,
              memory <= host.physicalMemory >> 20, (1...16384).contains(gib) else {
            throw WorkerError("Invalid Windows CPU count, memory or disk size.")
        }
        diskSize = Int64(gib) << 30
        if let path = json["installer"], !(path is NSNull) {
            guard let path = path as? String, path.hasPrefix("/"), !path.utf8.contains(0),
                  path.lowercased().hasSuffix(".iso") || path.lowercased().hasSuffix(".raw") else {
                throw WorkerError("The installer must be an absolute .iso or .raw path.")
            }
            installer = path
        } else {
            installer = nil
        }
    }
}

struct QEMUMachine {
    let profile: QEMUProfile
    let cpus: Int
    let memory: Int
    let uuid: UUID
    let attachments: [[BundleFile]]
    let rawInstaller: WindowsMedia.RawInstaller?
    let selectedMedia: SelectedMedia?
    let preparedInodes: [UInt64]
    private let held: [BundleFile]

    init(bundle: String, id: String, profile: QEMUProfile, prepare: Bool, installer: Bool,
         selection: SelectedMedia.Grant? = nil) throws {
        guard selection == nil || (!prepare && !installer),
              selection?.mode != .windowsDiagnosticsISO || profile.arm else {
            throw WorkerError("Invalid one-time media boot mode.")
        }
        guard id.utf8.count == 32, id.utf8.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) }) else {
            throw WorkerError("Expected a 32-character lowercase hexadecimal machine ID.")
        }
        self.profile = profile
        let directory = try BundleFile(bundle, flags: O_RDONLY | O_DIRECTORY)
        try directory.lock()
        if prepare {
            try directory.requireAbsent("MachineID.bin")
            try directory.requireAbsent("EFI.bin")
        }
        let metadata = try BundleFile("machine.json", in: directory)
        let spec = try QEMUMetadata(metadata.read(limit: 64 * 1024), id: id, profile: profile)
        cpus = spec.cpus
        memory = spec.memory
        let disk = try BundleFile("Disk.raw", in: directory, flags: O_RDWR)
        if let expected = ProcessInfo.processInfo.environment["COCOA_WAY_VM_STORAGE"] {
            guard try expected == "\(directory.inode()):\(disk.inode())" else {
                throw WorkerError("Virtual machine files changed during setup.")
            }
        } else if selection?.mode == .installerOnce || selection?.mode == .windowsDiagnosticsISO {
            throw WorkerError("Virtual machine files changed during setup.")
        }
        guard try disk.check() == spec.diskSize else {
            throw WorkerError("Disk.raw size does not match disk_gib.")
        }
        var media = [[BundleFile]]()
        selectedMedia = try selection.map {
            try SelectedMedia(grant: $0, excluding: disk, installer: spec.installer, arch: profile.arch, windows: true)
        }
        if installer || (prepare && spec.installer != nil) {
            guard let path = spec.installer else { throw WorkerError("No Windows installer is configured.") }
            let file = try BundleFile(path)
            if path.lowercased().hasSuffix(".iso") { try file.checkInstaller() }
            rawInstaller = try WindowsMedia.rejectMismatch(file, expected: profile.arch)
            try rawInstaller?.check(excluding: disk)
            media = [[file]]
        } else {
            rawInstaller = selectedMedia?.rawInstaller
            if let selectedMedia { media = [[selectedMedia.file]] }
        }
        let create = O_RDWR | O_EXCL | O_CREAT
        let identity = try BundleFile("MachineID.bin", in: directory, flags: prepare ? create : O_RDONLY)
        var newEFI: BundleFile?
        var validated = false
        defer {
            if prepare && !validated {
                newEFI?.discardNewFile()
                identity.discardNewFile()
            }
        }
        try identity.lock()
        let efi: BundleFile
        if prepare {
            uuid = UUID()
            var bytes = uuid.uuid
            try identity.handle.write(contentsOf: withUnsafeBytes(of: &bytes) { Data($0) })
            efi = try BundleFile("EFI.bin", in: directory, flags: create)
            newEFI = efi
            try profile.template.handle.seek(toOffset: 0)
            try efi.handle.write(contentsOf: profile.template.read(limit: 64 * 1024 * 1024))
        } else {
            let data = try identity.read(limit: 16)
            guard data.count == 16, data[6] >> 4 == 4, data[8] >> 6 == 2 else {
                throw WorkerError("Invalid Windows MachineID.bin.")
            }
            uuid = UUID(uuid: data.withUnsafeBytes { $0.loadUnaligned(as: uuid_t.self) })
            efi = try BundleFile("EFI.bin", in: directory, flags: O_RDWR)
        }
        // QEMU opens the block graph read-only before promoting writable nodes.
        func writable(_ file: BundleFile) throws -> [BundleFile] {
            let reader = try BundleFile(file.url.lastPathComponent, in: directory)
            guard try file.inode() == reader.inode() else { throw WorkerError("A disk image was replaced.") }
            return [reader, file]
        }
        attachments = try [[profile.code], writable(efi), writable(disk)] + media
        held = [directory, metadata, identity]
        for file in held + attachments.flatMap({ $0 }) { try file.check() }
        try rawInstaller?.check()
        try selectedMedia?.check()
        guard try identity.check() == 16, try disk.check() == spec.diskSize,
              try efi.check() == profile.template.check() else {
            throw WorkerError("Unexpected Windows machine ID, disk or EFI variable store size.")
        }
        preparedInodes = prepare ? try [identity.inode(), efi.inode()] : []
        validated = true
    }
}

// FVPROV1 12614 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiOTM3NzM1MzhjYzlhNmNlNjM0YzllODk2YmNkZjE1MWE5YzlmOTUyNTZiNjUyODEyOTFjZDUwZWQzZGVkNjdiNCIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2UvbmF0aXZlL21hY2hpbmVzL1FFTVUuc3dpZnQifSwic2lnbmF0dXJlcyI6W3sia2V5X2lkIjoiOTllYTYzZWZjY2ZkMGZkYmQ2OGUxNmVkOGYwM2QzMzdmMTVlYzJlNGE2YTNkNjRlMTFkNzE0ZWExZTU0MjUzMyIsInB1YmxpY19rZXlfaGV4IjoiYWRiM2UxN2NkMTJmOTU2ZDAwNzBlMTY2M2Y1MzE1MzdmY2VkZjczMDhkMDE2NThmZWE0NTZmZWVhOGY3ZmJjNSIsInNpZ25hdHVyZV9oZXgiOiI1MDI5Y2RjMDQwZTU0NDViMTA3ZTg4MTlmZDEyOTRlMTA1OWVlNjJmMGE0YjQ1ZjAxN2U1NTcwYzdlZGI3NTIwYjAyNDNiNmVmYzUyOGYyNWQ1Nzg5NGQ2NTI3ZDhjYzYyMTc2NjNiODllMTUzOTI3Y2ZjZjg3YjgxOGVhNjcwNSJ9XX1d FVPROV1-END
