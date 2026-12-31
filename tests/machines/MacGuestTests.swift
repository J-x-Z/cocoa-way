import Foundation
import Virtualization

// Compile separately from Entry.swift. No download or boot. --metadata only
// requests Apple's latest compatible model so the platform can be round-tripped.
@main
enum MacGuestTests {
    static func main() async {
        do {
            try await run()
        } catch {
            fputs("MacGuestTests: \(error.localizedDescription)\n", stderr)
            exit(1)
        }
    }

    static func require(_ condition: @autoclosure () throws -> Bool, _ reason: String) throws {
        if try !condition() { throw WorkerError(reason) }
    }

    static func rejects(_ body: () async throws -> Void) async throws {
        do { try await body() }
        catch { return }
        throw WorkerError("Accepted an invalid platform or installer.")
    }

    static func run() async throws {
        var shutdown = VMShutdownLatch()
        var deliveries = 0
        do { try shutdown.request { throw WorkerError("rejected") } }
        catch { /* A rejected delivery must remain retryable. */ }
        try require(!shutdown.pending, "A failed power request was latched.")
        shutdown.request { deliveries += 1 }
        shutdown.observe(.pausing, disconnected: false)
        shutdown.observe(.running, disconnected: false)
        shutdown.request { deliveries += 1 }
        try require(shutdown.pending && deliveries == 1, "Rejected pause lost the pending power request.")
        shutdown.observe(.paused, disconnected: false)
        shutdown.observe(.running, disconnected: false)
        shutdown.request { deliveries += 1 }
        try require(deliveries == 2, "Confirmed pause and resume did not re-enable shutdown.")
        shutdown.observe(.paused, disconnected: true)
        shutdown.request { deliveries += 1 }
        try require(shutdown.pending && deliveries == 2, "Late pause rearmed shutdown during exit.")

        for base in [["--surface-viewer"], ["--surface-viewer", "--clipboard-text"],
                     ["--surface-viewer", "--clipboard-text", "--clipboard-png"]] {
            let plain = SurfaceOptions(base[...])
            let sound = SurfaceOptions((base + ["--audio-output"])[...])
            let demand = SurfaceOptions((base + ["--on-demand"])[...])
            let both = SurfaceOptions((base + ["--on-demand", "--audio-output"])[...])
            let held = SurfaceOptions((base + ["--on-demand", "--audio-output", "--manual-start"])[...])
            let disk = SurfaceOptions((base + ["--on-demand", "--bridge-media", "--manual-start"])[...])
            try require(held?.bridgeMedia == false && disk?.manualStart == true &&
                        disk?.bridgeMedia == true && disk?.onDemand == true && disk?.playback == false &&
                        disk?.clipboard == plain?.clipboard, "The read-only bridge disk is an independent opt-in.")
            try require(plain?.manualStart == false && held?.manualStart == true &&
                        held?.onDemand == true && held?.playback == true && held?.clipboard == plain?.clipboard,
                        "Manual start must not grant media options.")
            try require(plain?.onDemand == false && sound?.onDemand == false &&
                        demand?.onDemand == true && both?.onDemand == true &&
                        demand?.playback == false && both?.playback == true &&
                        demand?.clipboard == plain?.clipboard && both?.clipboard == plain?.clipboard,
                        "Drawable scheduling must not change clipboard or playback grants.")
            try require(plain?.playback == false && sound?.playback == true,
                        "Playback must be explicitly requested.")
            try require(plain?.clipboard == sound?.clipboard, "Playback changed clipboard settings.")
        }
        for invalid in [["--audio-output"], ["--surface-viewer", "--audio-output", "--audio-output"],
                        ["--surface-viewer", "--bridge-media"], ["--bridge-media", "--manual-start"],
                        ["--surface-viewer", "--bridge-media", "--bridge-media", "--manual-start"],
                        ["--surface-viewer", "--manual-start", "--bridge-media"],
                        ["--manual-start"], ["--surface-viewer", "--manual-start", "--manual-start"],
                        ["--surface-viewer", "--manual-start", "--on-demand"],
                        ["--on-demand"], ["--surface-viewer", "--on-demand", "--on-demand"],
                        ["--surface-viewer", "--audio-output", "--on-demand"],
                        ["--surface-viewer", "--audio-output", "--clipboard-text"],
                        ["--surface-viewer", "--clipboard-png", "--audio-output"]] {
            try require(SurfaceOptions(invalid[...]) == nil, "Unexpected viewer option accepted.")
        }
        let host = try Host()
        let unavailable = ["available": false]
        let probe = ProtocolIO.probeEvent(vz: .success(host), hvf: unavailable, tcg: unavailable)
        try require(probe["state"] as? String == "ready" &&
                    (probe["vz"] as? [String: Bool])?["available"] == true &&
                    probe["min_cpus"] as? Int == host.minCPUs &&
                    probe["max_cpus"] as? Int == host.maxCPUs &&
                    probe["min_memory_mib"] as? Int == host.minMiB &&
                    probe["max_memory_mib"] as? Int == host.maxMiB,
                    "VZ-only probe lost the verified host limits.")
        let folder = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent()
            .appendingPathComponent("mac-test-\(UUID().uuidString)", isDirectory: true)
        let fm = FileManager.default
        try fm.createDirectory(at: folder, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
        defer { try? fm.removeItem(at: folder) }

        let disk = try BundleFile(folder.appendingPathComponent("Disk.raw").path, flags: O_RDWR | O_CREAT | O_EXCL)
        try disk.handle.truncate(atOffset: 64 << 30)
        let id = String(repeating: "b", count: 32)
        let fake = folder.appendingPathComponent("fixture.ipsw")
        let cpu = 4, memory = 4096
        let meta: [String: Any] = ["id": id, "version": 1, "name": "QA", "arch": "arm64",
                                   "provider": "macos", "cpus": cpu, "memory_mib": memory,
                                   "disk_gib": 64, "installer": fake.path]
        try JSONSerialization.data(withJSONObject: meta).write(to: folder.appendingPathComponent("machine.json"))
        try Data(repeating: 0, count: 65536).write(to: fake)
        try await rejects {
            _ = try await Machine(bundle: folder.path, id: id, host: host, prepare: true, installer: false)
        }
        try await rejects {
            _ = try await Machine(bundle: folder.path, id: id, host: host, prepare: true, installer: false, macOS: true)
        }
        try await rejects {
            _ = try await Machine(bundle: folder.path, id: id, host: host, prepare: true, installer: false,
                                  macOS: true, translation: "rosetta")
        }
        #if arch(arm64)
        var invalid = Data([0x50, 0x4b, 3, 4])
        invalid.append(Data(repeating: 0, count: 65536))
        try invalid.write(to: fake)
        try await rejects {
            _ = try await Machine(bundle: folder.path, id: id, host: host, prepare: true, installer: false, macOS: true)
        }
        #endif
        try fm.removeItem(at: fake)
        let identity = folder.appendingPathComponent("MachineID.bin"), efi = folder.appendingPathComponent("EFI.bin")
        try require(!fm.fileExists(atPath: identity.path) && !fm.fileExists(atPath: efi.path), "preflight left platform files")
        print("PASS macOS: mismatched backend, unsupported translation, missing/invalid IPSW rejected without allocating an identity")
        #if arch(arm64)
        guard CommandLine.arguments.dropFirst().first == "--metadata" else { return }
        let restore = try await VZMacOSRestoreImage.latestSupported
        let config = VZVirtualMachineConfiguration()
        let file = try BundleFile(identity.path, flags: O_RDWR | O_CREAT | O_EXCL)
        config.cpuCount = 1
        config.memorySize = 512 << 20
        try await rejects {
            try MacGuest.platform(config, identity: file, storage: efi, prepare: true, restore: restore)
        }
        config.cpuCount = cpu
        config.memorySize = UInt64(memory) << 20
        try MacGuest.platform(config, identity: file, storage: efi, prepare: true, restore: restore)
        let original = try Data(contentsOf: identity)
        let size = try BundleFile(efi.path).check()
        let machine = try await Machine(bundle: folder.path, id: id, host: host, prepare: false, installer: false, macOS: true)
        try machine.configuration.validate()
        try require(machine.configuration.bootLoader is VZMacOSBootLoader, "expected macOS boot loader")
        try require(machine.restoreImage == nil && machine.configuration.storageDevices.count == 1, "disk-only start")
        try require(machine.configuration.platform is VZMacPlatformConfiguration, "wrong macOS platform")
        try require(machine.configuration.directorySharingDevices.isEmpty, "unrequested file shares")
        try require(original == Data(contentsOf: identity), "identity regenerated")
        print("PASS macOS: \(restore.buildVersion), disk-only config validated, identity \(original.count) bytes, auxiliary \(size) bytes; no OS installed")
        withExtendedLifetime(machine) {}
        #endif
    }
}
