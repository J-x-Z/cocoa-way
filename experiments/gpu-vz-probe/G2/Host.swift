import Foundation
import Virtualization
import Darwin
#if G2_VENUS_LAB
import AppKit
#endif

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
    static func offlineCommandLine(networkCount: Int, phase: String = "coherence") throws -> String {
        guard networkCount == 0, ["coherence", "venus", "venus-icd", "venus-reset", "venus-fault"].contains(phase) else { throw HostFault.path }
        // The retained multi-user lab service wants network-online despite having no NIC.
        return "console=hvc0 root=/dev/vda rw rootwait panic=0 pci=nomsi g2.phase=\(phase) systemd.mask=systemd-networkd-wait-online.service"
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
    static func argumentPaths(_ arguments: [String]) throws -> [URL] {
        let flags = ["--root", "--image", "--kernel", "--initrd"]
        guard arguments.count == 9, ["--allow-boot", "--check-paths"].contains(arguments[0]) else { throw HostFault.path }
        return try flags.enumerated().map { index, flag in
            let value = arguments[index * 2 + 2]
            guard arguments[index * 2 + 1] == flag, value.hasPrefix("/") else { throw HostFault.path }
            let path = URL(fileURLWithPath: value)
            guard path.standardizedFileURL.path == value else { throw HostFault.path }
            return path
        }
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
        var arguments = Array(CommandLine.arguments.dropFirst())
        if arguments == ["--check-boot-contract"] {
            let commandLine = try offlineCommandLine(networkCount: 0)
            var rejectsNetworked = false
            do { _ = try offlineCommandLine(networkCount: 1) }
            catch HostFault.path { rejectsNetworked = true }
            guard rejectsNetworked else { throw HostFault.path }
            g2emit("g2_offline_boot_contract_pass", ["command_line": commandLine, "networks": 0,
                "rejects_networked": rejectsNetworked, "deadline_seconds": deadlineSeconds,
                "stop_grace_seconds": stopGraceSeconds, "vm_created": false, "image_opened": false])
            return
        }
        var namespace: String?
        if arguments.count >= 2, arguments[arguments.count - 2] == "--namespace" {
            namespace = arguments.removeLast(); arguments.removeLast()
        }
        let useMetal = arguments.last == "--metal-lab"
        if useMetal { arguments.removeLast() }
        let useGraphics = arguments.last == "--venus-graphics-lab"
        let usePresentation = useGraphics && namespace?.hasPrefix("metal-vz-graphics-present-") == true
        let useICD = useGraphics || arguments.last == "--venus-icd-lab"
        let useFault = arguments.last == "--venus-fault-lab"
        let useReset = useFault || arguments.last == "--venus-reset-lab"
        let useVenus = useReset || useICD || arguments.last == "--venus-lab"
        if useVenus { arguments.removeLast() }
#if G2_VENUS_LAB
        let graphicsProfile = useGraphics ? VenusGraphicsProfile.select(namespace ?? "") : nil
        guard !useVenus || !useMetal else { throw HostFault.path }
#else
        guard !useVenus else { throw HostFault.path }
#endif
        guard useGraphics == (namespace?.hasPrefix("metal-vz-graphics-") == true) else { throw HostFault.path }
        if let namespace {
            guard useMetal || useVenus, namespace.range(of: "^metal-vz-[a-z0-9][a-z0-9-]{0,39}$", options: .regularExpression) != nil,
                  !namespace.contains("\n") else { throw HostFault.path }
        }
        let paths = try argumentPaths(arguments)
        let root = paths[0], image = paths[1], kernel = paths[2], initrd = paths[3]
        let suffix = useMetal || useVenus ? "/" + (namespace ?? "metal-vz") : ""
        let build = root.appendingPathComponent(".build" + suffix)
        let evidence = root.appendingPathComponent("evidence" + suffix)
        try owned(root, directory: true); try owned(root.appendingPathComponent(".build"), directory: true)
        try owned(build, directory: true); try owned(evidence, directory: true)
        let executable = URL(fileURLWithPath: CommandLine.arguments[0])
        let executableName = usePresentation ? "CocoaWayGPULab.app/Contents/MacOS/g2-host" : "g2-host"
        guard executable.path == build.appendingPathComponent(executableName).path,
              image.path == build.appendingPathComponent("root.ext4").path else { throw HostFault.path }
        try owned(executable, directory: false)
        let repository = root.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        try owned(repository.appendingPathComponent(".git"), directory: false)
        try owned(image, directory: false)
        let receiptPath = evidence.appendingPathComponent("clone.json")
        try owned(receiptPath, directory: false)
        let receipt = try JSONDecoder().decode(CloneReceipt.self, from: Data(contentsOf: receiptPath))
        let source = URL(fileURLWithPath: receipt.source)
        try owned(source, directory: false)
        guard receipt.root == root.path, receipt.writable_clone == image.path,
              !source.path.hasPrefix(repository.path + "/"),
              receipt.clone_identity.matches(image), receipt.source_identity.matches(source),
              receipt.clone_identity.device != receipt.source_identity.device
                || receipt.clone_identity.inode != receipt.source_identity.inode else { throw HostFault.path }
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
        config.cpuCount = 2; config.memorySize = 2 * 1024 * 1024 * 1024
        config.networkDevices = []
        config.platform = VZGenericPlatformConfiguration()
        let loader = VZLinuxBootLoader(kernelURL: kernel)
        loader.initialRamdiskURL = initrd
        let commandLine = try offlineCommandLine(networkCount: config.networkDevices.count,
                                                phase: useFault ? "venus-fault" : useReset ? "venus-reset" : useICD ? "venus-icd" : useVenus ? "venus" : "coherence")
        loader.commandLine = commandLine
        if useICD || useReset {
            guard let namespace else { throw HostFault.path }
            loader.commandLine = commandLine + " g2.namespace=\(namespace)"
        }
        config.bootLoader = loader
        config.storageDevices = [VZVirtioBlockDeviceConfiguration(attachment:
            try VZDiskImageStorageDeviceAttachment(url: image, readOnly: false, cachingMode: .automatic, synchronizationMode: .full))]
        config.entropyDevices = [VZVirtioEntropyDeviceConfiguration()]
        let share = VZVirtioFileSystemDeviceConfiguration(tag: "g0host")
        share.share = VZSingleDirectoryShare(directory: VZSharedDirectory(url: root, readOnly: true))
        config.directorySharingDevices = [share]
        let serial = VZVirtioConsoleDeviceSerialPortConfiguration()
        serial.attachment = VZFileHandleSerialPortAttachment(fileHandleForReading: nil, fileHandleForWriting: .standardError)
        config.serialPorts = [serial]
        let appWindow = namespace?.hasPrefix("metal-vz-graphics-app-") == true
#if SURFACE_KIT
        guard useGraphics, appWindow, let appNamespace = namespace,
              appNamespace.range(of: #"^metal-vz-graphics-app-(play-(rx-|one-|two-)?|(slot-)?(hd-|keys-hd-|trace-keys-hd-|pace-keys-hd-)?)[0-9]{3}\z"#, options: .regularExpression) != nil
        else { throw HostFault.path }
        let trial = try AppWindowTrial(config: config, directory: image.deletingLastPathComponent(),
                                       namespace: appNamespace)
#else
        guard !appWindow else { throw HostFault.path }
#endif
        let metal = useMetal ? try MetalLabProvider() : nil
        if let metal { g2emit("g2_metal_provider", metal.identity) }
        let provider: G2HostProvider
#if G2_VENUS_LAB
        let wantsSlot = useGraphics && namespace?.range(
            of: #"^metal-vz-graphics-dmabuf-slot-[0-9]{3}\z"#, options: .regularExpression) != nil
        if usePresentation || wantsSlot { config.socketDevices = [VZVirtioSocketDeviceConfiguration()] }
        provider = useVenus ? try VenusVZProvider(explicitLab: true, stockICD: useICD, profile: graphicsProfile,
            resetLab: useReset, faultOnly: useFault,
            resetArm: useReset ? build.appendingPathComponent("reset-armed") : nil,
            presentationLab: usePresentation) : G2Provider(metal: metal)
#else
        guard !usePresentation else { throw HostFault.path }
        provider = G2Provider(metal: metal)
#endif
        provider.append(to: config); try config.validate()
        if CommandLine.arguments[1] == "--check-paths" {
            g2emit("g2_host_preflight_pass", ["cpus": config.cpuCount, "ram_bytes": config.memorySize,
                                             "networks": config.networkDevices.count, "image": image.path,
                                             "command_line": loader.commandLine,
                                             "deadline_seconds": deadlineSeconds, "stop_grace_seconds": stopGraceSeconds,
                                             "vm_created": false])
            return
        }
        let vm = VZVirtualMachine(configuration: config, queue: .main)
        let observer = Observer(provider); vm.delegate = observer
#if SURFACE_KIT
        observer.endApp = { trial.stop() }
#endif
#if G2_VENUS_LAB
        let presenter: VenusPresentation?
        let sharedSlot: SharedSlotProbe?
        if wantsSlot {
            guard let gpu = provider as? VenusVZProvider else { throw HostFault.path }
            let slot = try SharedSlotProbe(owner: gpu.backend.owner)
            observer.endApp = { slot.stop() }
            sharedSlot = slot
        } else { sharedSlot = nil }
        if usePresentation, let gpu = provider as? VenusVZProvider {
            guard let profile = graphicsProfile, let namespace else { throw HostFault.path }
            let passive = profile.isBridge || namespace.hasPrefix("metal-vz-graphics-present-bench-")
            NSApplication.shared.setActivationPolicy(passive ? .accessory : .regular)
            presenter = try VenusPresentation(gpu: gpu, namespace: namespace, profile: profile)
        } else { presenter = nil }
#endif
        vm.start { result in
            switch result {
            case .success:
                g2emit("g2_vm_started", ["cpus": 2, "ram_bytes": config.memorySize, "networks": 0])
#if SURFACE_KIT
                do {
                    guard let gpu = provider as? VenusVZProvider else { throw HostFault.path }
                    try trial.watch(vm: vm, owner: gpu.backend.owner)
                }
                catch { g2emit("g2_app_watch_failed", ["error": String(describing: error)]); exit(1) }
#endif
#if G2_VENUS_LAB
                if let sharedSlot {
                    guard let socket = vm.socketDevices.first as? VZVirtioSocketDevice else { exit(1) }
                    sharedSlot.start(socket)
                }
                if let presenter {
                    guard let socket = vm.socketDevices.first as? VZVirtioSocketDevice else { exit(1) }
                    presenter.start(socket: socket)
                }
#endif
            case .failure(let error): g2emit("g2_start_error", ["error": String(describing: error)]); exit(1)
            }
        }
        let stop = {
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
        DispatchQueue.main.asyncAfter(deadline: .now() + .seconds(deadlineSeconds)) {
            g2emit("g2_deadline"); if vm.canRequestStop { try? vm.requestStop() }
            DispatchQueue.main.asyncAfter(deadline: .now() + .seconds(stopGraceSeconds), execute: stop)
        }
        signal(SIGTERM, SIG_IGN)
        let signalSource = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
        signalSource.setEventHandler(handler: stop); signalSource.resume()
#if G2_VENUS_LAB
        if let presenter {
            withExtendedLifetime((lock, vm, observer, provider, signalSource, presenter)) { NSApp.run() }
            return
        }
#endif
        withExtendedLifetime((lock, vm, observer, provider, signalSource)) { dispatchMain() }
    }
}
