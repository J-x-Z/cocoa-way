import Darwin
import Foundation

extension QEMUMachine {
    // Never ask QEMU to reopen a user path, parse it as an option, or probe its image format.
    func arguments(headless: Bool) -> [String] {
        let arm = profile.arm
        var args = [profile.executable, "-no-user-config", "-nodefaults", "-L", profile.resources,
                    "-run-with", "exit-with-parent=on", "-S", "-qmp", "stdio",
                    "-monitor", "none", "-serial", "none", "-nic", "none",
                    "-display", headless ? "none" : "cocoa", "-name", "Cocoa-Way Windows",
                    "-machine", arm ? "virt,gic-version=3" : "q35",
                    "-accel", arm ? "hvf" : "tcg", "-cpu", arm ? "host" : "max",
                    "-smp", "cpus=\(cpus),sockets=1,cores=\(cpus),threads=1", "-m", "\(memory)M",
                    "-uuid", uuid.uuidString, "-rtc", "base=localtime",
                    // Keep the EFI framebuffer visible after ExitBootServices.
                    // Stock Windows ARM64 setup has no virtio-gpu driver.
                    "-device", arm ? "ramfb" : "VGA",
                    "-device", "qemu-xhci", "-device", "usb-kbd", "-device", "usb-tablet"]
        for (index, files) in attachments.enumerated() {
            for file in files {
                args += ["-add-fd", "fd=\(file.handle.fileDescriptor),set=\(index)"]
            }
        }
        let media: Removable
        if selectedMedia?.mode.isDataISO == true { media = .data }
        else if attachments.count == 4 { media = .installer(raw: rawInstaller != nil) }
        else { media = .none }
        let hvfTarget = arm && preparedInodes.isEmpty ? attachments[2].last : nil
        return args + Self.drives(uuid: uuid, media: media, hvfTarget: hvfTarget)
    }

    enum Removable { case none, data, installer(raw: Bool) }

    // A fourth attachment alone does not distinguish a data disc from an installer.
    static func diagnosticsDiskBoot(media: SelectedMedia.Mode?, attachmentCount: Int, prepared: Bool) -> Bool {
        guard !prepared else { return false }
        return (media == nil && attachmentCount == 3) ||
            (media == .windowsDiagnosticsISO && attachmentCount == 4)
    }

    private static func unallocated(_ target: BundleFile) -> Bool {
        // Creation extends the raw file without writing any blocks. Inspect the
        // pinned NVMe descriptor, not a pathname, guest contents or a sidecar.
        let fd = target.handle.fileDescriptor
        var info = stat(), volume = statfs()
        return fstat(fd, &info) == 0 && info.st_mode & S_IFMT == S_IFREG &&
            info.st_size > 0 && info.st_blocks == 0 &&
            info.st_flags & (UInt32(SF_DATALESS) | UInt32(UF_COMPRESSED)) == 0 &&
            fstatfs(fd, &volume) == 0 && volume.f_flags & UInt32(MNT_LOCAL) != 0
    }

    static func drives(uuid: UUID, media: Removable, hvfTarget: BundleFile? = nil) -> [String] {
        // Boot indices survive guest resets. On a fresh HVF disk EDK2 can
        // fall through to setup, then prefer Windows Boot Manager on restart.
        // Explicit repair / reinstall on an allocated disk stays USB-first.
        var systemIndex = 2
        if case .installer = media, let hvfTarget, unallocated(hvfTarget) {
            systemIndex = 0
        }
        var args = ["-drive", "if=pflash,id=firmware,unit=0,file=/dev/fdset/0,format=raw,readonly=on",
                 "-drive", "if=pflash,id=variables,unit=1,file=/dev/fdset/1,format=raw",
                 "-drive", "if=none,id=system,file=/dev/fdset/2,format=raw",
                 "-device", "nvme,drive=system,serial=\(uuid.uuidString.prefix(18)),bootindex=\(systemIndex)"]
        switch media {
        case .none: break
        case .data:
            // Keep NVMe first. A data disc is never the bootindex=1 installer.
            args += ["-drive", "if=none,id=dataiso,media=cdrom,file=/dev/fdset/3,format=raw,readonly=on",
                     "-device", "usb-storage,drive=dataiso,bootindex=3"]
        case .installer(let raw):
            let kind = raw ? "disk" : "cdrom"
            args += ["-drive", "if=none,id=install,media=\(kind),file=/dev/fdset/3,format=raw,readonly=on",
                     "-device", "usb-storage,drive=install,bootindex=1"]
        }
        return args
    }
}

final class QEMUChild {
    private let input = Pipe()
    private let headless: Bool
    let output = Pipe()
    let errors = Pipe()
    private(set) var pid: pid_t = 0

    init(_ machine: QEMUMachine, headless: Bool = false, guestPort: QEMUGuestPort? = nil) throws {
        defer { guestPort?.close() }
        self.headless = headless
        func check(_ result: Int32) throws {
            if result != 0 { throw WorkerError("Cannot launch QEMU: \(String(cString: strerror(result))).") }
        }
        var actions: posix_spawn_file_actions_t?
        var attributes: posix_spawnattr_t?
        try check(posix_spawn_file_actions_init(&actions))
        defer { posix_spawn_file_actions_destroy(&actions) }
        try check(posix_spawnattr_init(&attributes))
        defer { posix_spawnattr_destroy(&attributes) }
        try check(posix_spawnattr_setflags(&attributes, Int16(POSIX_SPAWN_CLOEXEC_DEFAULT)))
        try check(posix_spawn_file_actions_addchdir_np(&actions, "/"))
        for file in machine.attachments.joined() {
            try file.check()
            try check(posix_spawn_file_actions_addinherit_np(&actions, file.handle.fileDescriptor))
        }
        let streams = [input.fileHandleForReading, output.fileHandleForWriting, errors.fileHandleForWriting]
        for (index, stream) in streams.enumerated() {
            try check(posix_spawn_file_actions_adddup2(&actions, stream.fileDescriptor, Int32(index)))
        }
        for stream in [input.fileHandleForWriting, output.fileHandleForReading, errors.fileHandleForReading] {
            guard fcntl(stream.fileDescriptor, F_SETFL, O_NONBLOCK) == 0 else {
                throw WorkerError("Cannot configure QEMU control pipes.")
            }
        }
        // No inherited loader, QEMU, search path or parent configuration overrides.
        var arguments = machine.arguments(headless: headless)
        let media = machine.selectedMedia?.mode
        guard media != .windowsDiagnosticsISO || guestPort != nil else {
            throw WorkerError("Windows Guest Tools diagnostics port is missing.")
        }
        if let guestPort {
            let diskBoot = machine.rawInstaller == nil && QEMUMachine.diagnosticsDiskBoot(
                media: media, attachmentCount: machine.attachments.count, prepared: !machine.preparedInodes.isEmpty)
            arguments += try guestPort.attach(to: &actions, arm: machine.profile.arm,
                                              diskBoot: diskBoot, headless: headless)
        }
        let argv = arguments.map { strdup($0) } + [nil]
        let env = [strdup("LC_ALL=C"), nil]
        defer {
            for item in argv + env { free(item) }
        }
        guard !argv.dropLast().contains(nil), env[0] != nil else { throw WorkerError("Out of memory.") }
        try machine.profile.binary.check()
        try machine.rawInstaller?.check()
        try machine.selectedMedia?.check()
        try check(posix_spawn(&pid, machine.profile.executable, &actions, &attributes, argv, env))
        for stream in streams { try? stream.close() }
    }

    func send(_ command: String) throws {
        if headless && command == "cont" { throw WorkerError("Refusing to run a guest in a frozen check.") }
        try writeRequest(command)
    }

    #if VM_SETUP_PROBE
    func resumeSetupProbe() throws {
        guard headless else { throw WorkerError("Setup probe requires a headless instance.") }
        try writeRequest("cont")
    }

    func dumpSetupProbe(to file: URL) throws {
        guard headless else { throw WorkerError("Setup probe requires a headless instance.") }
        try writeRequest("screendump", arguments: ["filename": file.path, "format": "ppm"])
    }
    #endif

    private func writeRequest(_ command: String, arguments: [String: String]? = nil) throws {
        var message: [String: Any] = ["execute": command, "id": command]
        message["arguments"] = arguments
        let request = try JSONSerialization.data(withJSONObject: message) + [10]
        let written = request.withUnsafeBytes { write(input.fileHandleForWriting.fileDescriptor, $0.baseAddress, $0.count) }
        guard written == request.count else { throw WorkerError("Cannot send \(command) to QEMU.") }
    }

    func exitStatus() throws -> Int32? {
        var status: Int32 = 0
        let result = waitpid(pid, &status, WNOHANG)
        if result == 0 || (result < 0 && errno == EINTR) { return nil }
        pid = 0
        guard result > 0 else { throw WorkerError("Cannot determine the QEMU exit status.") }
        return status
    }

    func reap() {
        guard pid > 0 else { return }
        // Only for a failed launch, broken control channel or expired stop deadline.
        kill(pid, SIGKILL)
        while waitpid(pid, nil, 0) < 0 && errno == EINTR {}
        pid = 0
    }
}
