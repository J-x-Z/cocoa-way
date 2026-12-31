import Foundation
import Virtualization
import Darwin

enum HostFault: Error { case path, busy }

final class Observer: NSObject, VZVirtualMachineDelegate {
    let provider: G2HostProvider
    var endApp: (() -> Bool)?
    init(_ provider: G2HostProvider) { self.provider = provider }
    func guestDidStop(_ vm: VZVirtualMachine) {
        let ok = endApp?() ?? true
        g2emit("g2_guest_stopped"); provider.stopped { exit(ok ? 0 : 1) }
        DispatchQueue.main.asyncAfter(deadline: .now() + 4) {
            g2emit("g2_stop_callbacks_unsettled"); exit(1)
        }
    }
    func virtualMachine(_ vm: VZVirtualMachine, didStopWithError error: Error) {
        g2emit("g2_guest_error", ["error": String(describing: error)])
        _ = endApp?()
        provider.stopped { exit(1) }
        DispatchQueue.main.asyncAfter(deadline: .now() + 4) { exit(1) }
    }
}

@main struct Host {
    static let deadlineSeconds = 140
    static let stopGraceSeconds = 8
    static func offlineCommandLine(networkCount: Int) throws -> String {
        guard networkCount == 0 else { throw HostFault.path }
        // Each run gets a fresh machine ID. Never wait for a timezone prompt
        // on hvc0, which is a read-only diagnostic stream for this profile.
        return "console=hvc0 root=/dev/vda rw rootwait panic=0 pci=nomsi arm64.nosme g2.phase=venus-icd " +
            // There is no terminal to answer PID 1's device or size probes.
            "systemd.tty.term.console=dumb systemd.tty.rows.console=24 systemd.tty.columns.console=80 " +
            "systemd.mask=systemd-firstboot.service systemd.mask=systemd-networkd-wait-online.service"
    }
    struct DiskIdentity: Decodable {
        let device: UInt64, inode: UInt64, size: Int64
        func matches(_ path: URL) -> Bool {
            var info = stat()
            return lstat(path.path, &info) == 0 && UInt64(info.st_dev) == device
                && UInt64(info.st_ino) == inode && info.st_size == size
        }
    }
    struct CloneReceipt: Decodable {
        let root: String, source: String, writable_clone: String
        let clone_identity: DiskIdentity, source_identity: DiskIdentity
    }
    static func owned(_ path: URL, directory: Bool) throws {
        var info = stat()
        guard path.standardizedFileURL.path == path.resolvingSymlinksInPath().path,
              lstat(path.path, &info) == 0, info.st_uid == getuid(), info.st_mode & 0o022 == 0,
              info.st_mode & S_IFMT == (directory ? S_IFDIR : S_IFREG), directory || info.st_nlink == 1 else { throw HostFault.path }
    }
    static func main() {
        do { try run() }
        catch { g2emit("g2_host_rejected", ["error": String(describing: error)]); exit(64) }
    }
    static func run() throws {
        umask(0o077)
        let executable = URL(fileURLWithPath: CommandLine.arguments[0])
        let runtime = executable.deletingLastPathComponent()
        let kit = runtime.deletingLastPathComponent()
        let base = runtime.appendingPathComponent("base.ext4")
        let rootURL = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
        let runID = rootURL.lastPathComponent
        let ns = "metal-vz-graphics-app-fte-ready-a1"
        try owned(executable, directory: false)
        try owned(runtime, directory: true)
        try owned(kit, directory: true)
        guard executable.lastPathComponent == "g2-host", runtime.lastPathComponent == "runtime",
              kit.lastPathComponent == "kit",
              runID.range(of: #"^[0-9a-f]{32}\z"#, options: .regularExpression) != nil,
              rootURL.deletingLastPathComponent().path == kit.deletingLastPathComponent()
                .appendingPathComponent("state/runs").path,
              cw_supervised(kit.path) == 1 else { throw HostFault.path }
        let mode = Array(CommandLine.arguments.dropFirst())
        let saves = mode.count == 3 && mode[0] == "interactive" && mode[1] == "--local-saves-v1"
            && mode[2].range(of: #"^[0-9a-f]{32}\z"#, options: .regularExpression) != nil
        guard mode == ["provider"] || mode == ["interactive"] || saves else { throw HostFault.path }
        let profile = VenusGraphicsProfile.game
        if mode == ["provider"] {
            let gpu = try VenusVZProvider(profile: profile)
            gpu.backend.confirmStopped()
            guard gpu.backend.owner.closed, gpu.backend.owner.failures == 0 else { throw HostFault.path }
            do {
                let wrong = try VenusVZProvider(profile: .peScene)
                wrong.backend.confirmStopped()
                throw HostFault.path
            } catch GPUCode.invalidParameter {}
            g2emit("g2_app_provider_checked", ["profile": String(describing: profile),
                "budget": profile.budget, "aperture": profile.aperture, "opposite_rejected": true,
                "image_opened": false, "vm_created": false, "namespace": ns])
            return
        }

        // The system disk is always the launcher's disposable clone.
        let root = rootURL
        let build = root.appendingPathComponent(".build/" + ns)
        let image = build.appendingPathComponent("root.ext4")
        let kernel = runtime.appendingPathComponent("Image")
        let initrd = runtime.appendingPathComponent("g0-initramfs.img")
        let evidence = root.appendingPathComponent("evidence/" + ns)
        try owned(root, directory: true); try owned(root.appendingPathComponent(".build"), directory: true)
        try owned(build, directory: true); try owned(evidence, directory: true)
        guard image.path == build.appendingPathComponent("root.ext4").path,
              image.path != base.path else { throw HostFault.path }
        try owned(image, directory: false)
        let receiptPath = evidence.appendingPathComponent("clone.json")
        try owned(receiptPath, directory: false)
        let receipt = try JSONDecoder().decode(CloneReceipt.self, from: Data(contentsOf: receiptPath))
        let source = URL(fileURLWithPath: receipt.source)
        try owned(source, directory: false)
        guard receipt.root == root.path, receipt.writable_clone == image.path,
              source.path == base.path,
              receipt.clone_identity.matches(image), receipt.source_identity.matches(source),
              receipt.clone_identity.device == receipt.source_identity.device, receipt.clone_identity.inode != receipt.source_identity.inode else { throw HostFault.path }
        let lockPath = root.appendingPathComponent(".build/vm.lock")
        var before = stat()
        if lstat(lockPath.path, &before) == 0 { try owned(lockPath, directory: false) }
        else if errno != ENOENT { throw HostFault.path }
        let lock = open(lockPath.path, O_CREAT | O_RDWR | O_NOFOLLOW | O_CLOEXEC, 0o600)
        var info = stat()
        guard lock >= 0, fstat(lock, &info) == 0, info.st_uid == getuid(), info.st_mode & S_IFMT == S_IFREG,
              info.st_mode & 0o777 == 0o600, info.st_nlink == 1, info.st_size == 0,
              flock(lock, LOCK_EX | LOCK_NB) == 0 else { throw HostFault.busy }
        try owned(kernel, directory: false); try owned(initrd, directory: false)
        let config = VZVirtualMachineConfiguration()
        config.cpuCount = 4; config.memorySize = 4 * 1024 * 1024 * 1024
        config.networkDevices = []
        config.platform = VZGenericPlatformConfiguration()
        let loader = VZLinuxBootLoader(kernelURL: kernel)
        loader.initialRamdiskURL = initrd
        loader.commandLine = try offlineCommandLine(networkCount: config.networkDevices.count)
            + " g2.namespace=\(ns) systemd.mask=serial-getty@hvc0.service systemd.show_status=false"
            + CWSessionActivity.bootOption
        config.bootLoader = loader
        config.storageDevices = [VZVirtioBlockDeviceConfiguration(attachment:
            try VZDiskImageStorageDeviceAttachment(url: image, readOnly: false, cachingMode: .automatic, synchronizationMode: .full))]
        if saves {
            // Only a bounded, per-run exchange. No persistent file or writable
            // host directory is ever mapped into the guest.
            let state = kit.deletingLastPathComponent().appendingPathComponent("state")
            let path = state.appendingPathComponent(".save-\(mode[2]).raw")
            try owned(state, directory: true)
            try owned(path, directory: false)
            var info = stat()
            guard lstat(path.path, &info) == 0, info.st_mode & 0o7777 == 0o600,
                  info.st_size == 8 << 20, info.st_dev == receipt.clone_identity.device
                else { throw HostFault.path }
            let file = try FileHandle(forReadingFrom: path)
            defer { try? file.close() }
            guard try file.read(upToCount: 36) == Data(("CWI1" + mode[2]).utf8) else { throw HostFault.path }
            let exchange = VZVirtioBlockDeviceConfiguration(attachment:
                try VZDiskImageStorageDeviceAttachment(url: path, readOnly: false, cachingMode: .automatic, synchronizationMode: .full))
            exchange.blockDeviceIdentifier = "cw-saves-v1"
            config.storageDevices.append(exchange)
            loader.commandLine += " cw.saves=v1"
        }
        config.entropyDevices = [VZVirtioEntropyDeviceConfiguration()]
        let share = VZVirtioFileSystemDeviceConfiguration(tag: "g0host")
        share.share = VZSingleDirectoryShare(directory: VZSharedDirectory(url: runtime.appendingPathComponent("guest-inputs"), readOnly: true))
        config.directorySharingDevices = [share]
        let serial = VZVirtioConsoleDeviceSerialPortConfiguration()
        serial.attachment = VZFileHandleSerialPortAttachment(fileHandleForReading: nil, fileHandleForWriting: FileHandle(fileDescriptor: 3, closeOnDealloc: false))
        config.serialPorts = [serial]
        let window = try GameWindow(config: config, directory: runtime)
        let provider = try VenusVZProvider(profile: profile)
        provider.append(to: config); try config.validate()
        let vm = VZVirtualMachine(configuration: config, queue: .main)
        let observer = Observer(provider); vm.delegate = observer
        observer.endApp = { window.stop() }
        vm.start { result in
            switch result {
            case .success:
                g2emit("g2_vm_started", ["cpus": config.cpuCount, "ram_bytes": config.memorySize, "networks": 0])
                do {
                    provider.activity = window.activity
                    try window.watch(vm: vm, provider: provider)
                } catch {
                    g2emit("g2_app_watch_failed", ["error": String(describing: error)])
                    exit(1)
                }
            case .failure(let error): g2emit("g2_start_error", ["error": String(describing: error)]); exit(1)
            }
        }
        var stopping = false
        let stop = {
            guard !stopping else { return }
            stopping = true
            _ = observer.endApp?()
            guard vm.state != .stopped else { exit(2) }
            vm.stop { error in
                g2emit("g2_forced_stop", ["error": String(describing: error)])
                guard error == nil, vm.state == .stopped else { exit(2) }
                provider.stopped { exit(2) }
                DispatchQueue.main.asyncAfter(deadline: .now() + 4) {
                    g2emit("g2_stop_callbacks_unsettled"); exit(2)
                }
            }
        }
        let requestShutdown = {
            if !stopping && vm.canRequestStop { try? vm.requestStop() }
        }
        try window.activity.arm(start: deadlineSeconds) {
            g2emit("g2_deadline")
            requestShutdown()
            DispatchQueue.main.asyncAfter(deadline: .now() + .seconds(stopGraceSeconds), execute: stop)
        }
        signal(SIGTERM, SIG_IGN)
        let signalSource = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
        var requested = false
        let closeSession = {
            guard !requested && !stopping else { return }
            requested = true
            // Let the client finish Wayland and release its presentation tickets
            // before shutting down the guest. The outer supervisor allows 13s.
            if window.requestClose() {
                DispatchQueue.main.asyncAfter(deadline: .now() + 6, execute: requestShutdown)
            } else {
                requestShutdown()
            }
            DispatchQueue.main.asyncAfter(deadline: .now() + .seconds(stopGraceSeconds), execute: stop)
        }
        provider.backend.onSubmissionLost = closeSession
        signalSource.setEventHandler {
            guard !requested && !stopping else { return }
            g2emit("cw_stop_requested")
            closeSession()
        }
        signalSource.resume()
        withExtendedLifetime((lock, vm, observer, provider, signalSource)) { dispatchMain() }
    }
}
