import Darwin
import Foundation

// Standalone VM_SETUP_PROBE entry point instead of Entry.swift. Unlike QEMUChecks this
// actually resumes a guest. Only the operator can identify the captured screen.
private var interrupted: sig_atomic_t = 0

@main
enum QEMUSetupProbe {
    private static let mediaURL = URL(fileURLWithPath: CommandLine.arguments[2]).standardizedFileURL
    private static let target = mediaURL.deletingLastPathComponent().path
    private static let installer = mediaURL.lastPathComponent
    private static let create = O_RDWR | O_CREAT | O_EXCL

    // Catch the mostly black QEMU "Display output is not active" fallback
    // without assuming a locale or that any colorful output proves setup ran.
    private static func inspect(_ file: BundleFile, requireActive: Bool) throws -> (Int, Int, Int64) {
        let bytes = try file.check()
        let header = try file.handle.read(upToCount: 64) ?? Data()
        let fields = header.split(separator: 10, maxSplits: 3, omittingEmptySubsequences: false)
        guard fields.count == 4, fields[0].elementsEqual("P6".utf8), fields[2].elementsEqual("255".utf8) else {
            throw WorkerError("Invalid PPM header.")
        }
        let size = String(decoding: fields[1], as: UTF8.self).split(separator: " ")
        guard size.count == 2, let w = Int(size[0]), let h = Int(size[1]),
              (1...8192).contains(w), (1...8192).contains(h), bytes == 8 + fields[1].count + 3 * w * h else {
            throw WorkerError("Incomplete or oversized PPM.")
        }
        if requireActive {
            let rowSize = 3 * w
            let sampleStep = max(1, h / 64)
            var vivid = 0
            var samples = 0
            for y in stride(from: 0, to: h, by: sampleStep) {
                try file.handle.seek(toOffset: UInt64(8 + fields[1].count + y * rowSize))
                guard let row = try file.handle.read(upToCount: rowSize), row.count == rowSize else {
                    throw WorkerError("Truncated sample.")
                }
                for x in stride(from: 0, to: rowSize, by: 24) {
                    if max(row[x], row[x+1], row[x+2]) > 32 { vivid += 1 }
                    samples += 1
                }
            }
            guard vivid * 100 > samples else { throw WorkerError("Setup display is inactive or nearly black.") }
        }
        return (w, h, Int64(bytes))
    }

    static func main() {
        if CommandLine.arguments.count == 3, CommandLine.arguments[1] == "--inspect" {
            do {
                let file = try BundleFile(CommandLine.arguments[2])
                let (w, h, _) = try inspect(file, requireActive: true)
                print("Active frame: \(w)x\(h). Verify contents manually.")
                return
            } catch {
                fputs("\(error.localizedDescription)\n", stderr)
                exit(1)
            }
        }
        guard CommandLine.arguments.count == 3, CommandLine.arguments[1] == "--allow-boot",
              mediaURL.pathExtension.lowercased() == "raw" else {
            fputs("Usage: QEMUSetupProbe --allow-boot /path/to/installer.raw (offline Windows ARM64).\n", stderr)
            exit(2)
        }
        signal(SIGPIPE, SIG_IGN)
        for sig in [SIGINT, SIGTERM, SIGHUP] { signal(sig) { _ in interrupted = 1 } }
        umask(0o077)
        do { try run() }
        catch {
            fputs("\(error.localizedDescription)\n", stderr)
            exit(1)
        }
    }

    private static func run() throws {
        let capability = WindowsQEMU.capability(arch: "arm64")
        guard capability["available"] as? Bool == true, capability["accelerator"] as? String == "hvf",
              capability["network"] as? Bool == false else {
            throw WorkerError(capability["reason"] as? String ?? "Requires offline ARM64 HVF.")
        }
        let profile = try QEMUProfile(arch: "arm64")
        let base = try BundleFile(target, flags: O_RDONLY | O_DIRECTORY)
        let fd = base.handle.fileDescriptor
        var parent = stat(), media = stat()
        guard getuid() == geteuid(), geteuid() != 0, fstat(fd, &parent) == 0,
              parent.st_uid == geteuid(), parent.st_mode & 0o022 == 0,
              fstatat(fd, installer, &media, AT_SYMLINK_NOFOLLOW) == 0,
              media.st_mode & S_IFMT == S_IFREG, media.st_nlink == 1,
              media.st_uid == geteuid(), media.st_mode & 0o022 == 0, media.st_dev == parent.st_dev else {
            throw WorkerError("Unsafe target or setup disk ownership, type or permissions.")
        }

        let id = UUID().uuidString.lowercased().replacingOccurrences(of: "-", with: "")
        let name = "qemu-setup-\(id)"
        guard mkdirat(fd, name, 0o700) == 0 else { throw WorkerError("Cannot create private probe directory.") }
        let dir = try BundleFile(target + "/" + name, flags: O_RDONLY | O_DIRECTORY)
        var info = stat()
        guard fstat(dir.handle.fileDescriptor, &info) == 0, info.st_dev == parent.st_dev,
              info.st_uid == geteuid(), info.st_mode & 0o777 == 0o700 else {
            throw WorkerError("Unsafe probe directory.")
        }
        print("Probe frames: \(dir.url.path)")
        defer {
            // Only remove an empty directory. Completed frames stay here for review.
            if (try? dir.check()) != nil { unlinkat(fd, name, AT_REMOVEDIR) }
        }
        let result = Result { try probe(profile, id: id, dir: dir, media: media) }
        try dir.check()
        for file in ["MachineID.bin", "EFI.bin", "Disk.raw", "machine.json"] {
            try dir.requireAbsent(file)
        }
        try result.get()
        print("Setup disk metadata unchanged. Guest display requires manual verification.")
    }

    private static func probe(_ profile: QEMUProfile, id: String, dir: BundleFile, media: stat) throws {
        let disk = try BundleFile("Disk.raw", in: dir, flags: create)
        defer { disk.discardNewFile() }
        guard ftruncate(disk.handle.fileDescriptor, 64 << 30) == 0 else {
            throw WorkerError("Cannot size disposable sparse disk.")
        }
        let metadata = try BundleFile("machine.json", in: dir, flags: create)
        defer { metadata.discardNewFile() }
        let spec: [String: Any] = ["version": 1, "id": id, "name": "Setup probe", "arch": profile.arch,
                                   "provider": profile.provider, "cpus": 2, "memory_mib": 4096,
                                   "disk_gib": 64, "installer": target + "/" + installer]
        try metadata.handle.write(contentsOf: JSONSerialization.data(withJSONObject: spec))
        let binding = try "\(dir.inode()):\(disk.inode())"
        guard setenv("COCOA_WAY_VM_STORAGE", binding, 1) == 0 else { throw WorkerError("Cannot bind storage.") }
        defer { unsetenv("COCOA_WAY_VM_STORAGE") }
        // Use the fresh, locked preparation directly, without reopening the VM.
        let vm = try QEMUMachine(bundle: dir.url.path, id: id, profile: profile, prepare: true, installer: true)
        defer {
            for (file, inode) in zip(["MachineID.bin", "EFI.bin"], vm.preparedInodes) {
                if let owned = try? BundleFile(file, in: dir), (try? owned.inode()) == inode {
                    owned.discardNewFile()
                }
            }
        }
        try dir.check()
        try disk.check()
        var info = stat()
        guard let raw = vm.rawInstaller, vm.attachments.count == 4, let input = vm.attachments[3].first,
              fstat(input.handle.fileDescriptor, &info) == 0, info.st_dev == media.st_dev,
              info.st_ino == media.st_ino, info.st_size == media.st_size,
              info.st_mtimespec.tv_sec == media.st_mtimespec.tv_sec,
              info.st_mtimespec.tv_nsec == media.st_mtimespec.tv_nsec,
              info.st_ctimespec.tv_sec == media.st_ctimespec.tv_sec,
              info.st_ctimespec.tv_nsec == media.st_ctimespec.tv_nsec else {
            throw WorkerError("Unexpected or replaced setup disk.")
        }
        try raw.check(excluding: disk)
        let result = Result { try capture(vm, in: dir) }
        try raw.check(excluding: disk)
        try result.get()
    }

    private static func capture(_ vm: QEMUMachine, in dir: BundleFile) throws {
        let args = vm.arguments(headless: true)
        let required = ["-accel": "hvf", "-display": "none", "-nic": "none", "-qmp": "stdio"]
        guard interrupted == 0, args.contains("-S"), required.allSatisfy({ option, value in
            zip(args, args.dropFirst()).contains { $0 == option && $1 == value }
        }) else { throw WorkerError("Refusing to launch without frozen, headless, offline HVF.") }
        let deadline = DispatchTime.now() + 80
        let child = try QEMUChild(vm, headless: true)
        var frame: BundleFile?
        defer {
            child.reap()
            frame?.discardNewFile()
        }
        let times: [Double] = [3, 10, 20, 35, 50, 68]
        var start: DispatchTime?
        var count = 0
        var pending = "greeting"
        var lines = QEMULines(limit: 64 * 1024)
        var buffer = [UInt8](repeating: 0, count: 4096)
        var diagnostic = Data()
        var pipes = [child.output, child.errors].map {
            pollfd(fd: $0.fileHandleForReading.fileDescriptor, events: Int16(POLLIN), revents: 0)
        }

        func receive(_ line: Data) throws {
            guard let reply = try JSONSerialization.jsonObject(with: line) as? [String: Any] else {
                throw WorkerError("Malformed QMP reply.")
            }
            if let event = reply["event"] as? String {
                if ["RESET", "STOP", "SHUTDOWN", "GUEST_PANICKED"].contains(event) { print("QMP: \(event)") }
                return
            }
            if pending == "greeting" {
                guard reply["QMP"] is [String: Any] else { throw WorkerError("Missing QMP greeting.") }
                try child.send("qmp_capabilities")
                pending = "qmp_capabilities"
                return
            }
            guard reply["id"] as? String == pending, let value = reply["return"], reply["error"] == nil else {
                let reason = (reply["error"] as? [String: Any])?["desc"] as? String ?? "unexpected reply"
                throw WorkerError("QMP \(pending): \(reason.prefix(256))")
            }
            switch pending {
            case "qmp_capabilities":
                try child.send("query-status")
                pending = "query-status"
            case "query-status":
                guard let status = value as? [String: Any], status["status"] as? String == "prelaunch",
                      status["running"] as? Bool == false else { throw WorkerError("QEMU is not frozen.") }
                try child.send("query-block")
                pending = "query-block"
            case "query-block":
                var expected = ["firmware": true, "variables": false, "system": false, "install": true]
                for block in value as? [[String: Any]] ?? [] {
                    guard let name = block["device"] as? String, let ro = expected.removeValue(forKey: name),
                          let disk = block["inserted"] as? [String: Any],
                          disk["drv"] as? String == "raw", disk["ro"] as? Bool == ro else {
                        throw WorkerError("Unexpected QEMU block device or access mode.")
                    }
                }
                guard expected.isEmpty, interrupted == 0, DispatchTime.now() < deadline else {
                    throw WorkerError("Incomplete or expired block admission.")
                }
                try vm.rawInstaller?.check()
                try child.resumeSetupProbe()
                pending = "cont"
            case "cont":
                start = .now()
                pending = "running"
                print("QMP cont acknowledged; firmware and installer read-only, disposable EFI and disk writable.")
            case "screendump":
                guard let file = frame, let start else { throw WorkerError("Unexpected frame.") }
                let (w, h, bytes) = try inspect(file, requireActive: count + 1 == times.count)
                print("+\((DispatchTime.now().uptimeNanoseconds - start.uptimeNanoseconds) / 1_000_000) ms: " +
                      "\(file.url.lastPathComponent) \(w)x\(h) (\(bytes) bytes)")
                frame = nil
                count += 1
                pending = "running"
                if count == times.count {
                    try child.send("quit")
                    pending = "quit"
                }
            case "quit": pending = "exiting"
            default: throw WorkerError("Unexpected QMP message.")
            }
        }

        while DispatchTime.now() < deadline && interrupted == 0 {
            if let start, pending == "running", count < times.count, DispatchTime.now() >= start + times[count] {
                try dir.check()
                let file = try BundleFile("frame-\(count + 1).ppm", in: dir, flags: create)
                frame = file
                try child.dumpSetupProbe(to: file.url)
                pending = "screendump"
            }
            let ready = poll(&pipes, nfds_t(pipes.count), 100)
            if ready < 0 && errno == EINTR { continue }
            guard ready >= 0 else { throw WorkerError("Cannot poll QEMU.") }
            for index in pipes.indices where pipes[index].revents != 0 {
                let n = read(pipes[index].fd, &buffer, buffer.count)
                if n < 0 && (errno == EAGAIN || errno == EINTR) { continue }
                if n <= 0 { pipes[index].fd = -1; continue }
                if index == 0 { try lines.feed(buffer.prefix(n), consume: receive) }
                else { diagnostic = Data((diagnostic + buffer.prefix(n)).suffix(512)) }
            }
            if let status = try child.exitStatus() {
                guard status == 0, count == times.count, pending == "quit" || pending == "exiting" else {
                    throw WorkerError("QEMU exited (\(status)) during \(pending): \(String(decoding: diagnostic, as: UTF8.self))")
                }
                return
            }
        }
        throw WorkerError("Probe interrupted or timed out during \(pending) after \(count) frames.")
    }
}
