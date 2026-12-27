import Darwin
import Foundation

// Build into a private target/ directory with all native/machines Swift sources except Entry.swift.
// --smoke additionally opens the installed QEMU profiles paused, headless and offline.
@main
enum QEMUChecks {
    static func check(_ condition: @autoclosure () throws -> Bool, _ context: String) throws {
        if try !condition() { throw WorkerError("QEMU check failed: \(context)") }
    }

    static func rejects(_ context: String, _ action: () throws -> Void) throws {
        do { try action() } catch { return }
        throw WorkerError("Unexpectedly accepted \(context)")
    }

    static func main() {
        do { try run() }
        catch {
            fputs("\(error.localizedDescription)\n", stderr)
            exit(1)
        }
    }

    static func run() throws {
        signal(SIGPIPE, SIG_IGN)
        try check(WindowsQEMU.capability(arch: "native")["available"] as? Bool == false, "implicit arch")
        try protocolChecks()
        let scratch = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent()
            .appendingPathComponent("qemu-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: scratch, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: scratch) }
        for arch in ["arm64", "x86_64"] {
            let capability = WindowsQEMU.capability(arch: arch)
            try check(JSONSerialization.isValidJSONObject(capability), "capability is JSON")
            guard capability["available"] as? Bool == true else {
                print("Skipped \(arch): \(capability["reason"] ?? "unavailable")")
                continue
            }
            try storage(profile: QEMUProfile(arch: arch), scratch: scratch)
            print("Passed \(arch) storage and launch checks")
        }
    }

    static func protocolChecks() throws {
        var control = QEMUControl()
        func receive(_ json: String) throws -> String? { try control.receive(Data(json.utf8)) }
        try check(try receive(#"{"QMP":{}}"#) == "qmp_capabilities", "QMP handshake")
        try check(try receive(#"{"id":"qmp_capabilities","return":{}}"#) == "cont", "start")
        try check(try receive(#"{"id":"cont","return":{}}"#) == nil && control.state == "running", "running")
        try check(control.command("pause") == "stop" && control.state == "pausing", "pause")
        try check(control.command("pause") == nil, "duplicate pause")
        _ = try receive(#"{"id":"stop","error":{"desc":"busy"}}"#)
        try check(control.message == "busy" && control.state == "running", "QMP rejection")
        try check(control.command("pause") == "stop", "pause retry")
        _ = try receive(#"{"event":"STOP"}"#)
        _ = try receive(#"{"id":"stop","return":{}}"#)
        try check(control.state == "paused" && control.command("resume") == "cont", "resume")
        _ = try receive(#"{"id":"cont","return":{}}"#)
        try check(control.command("shutdown") == "system_powerdown", "power button")
        _ = try receive(#"{"id":"system_powerdown","return":{}}"#)
        try check(control.shutdownRequested && control.state == "running", "request is not shutdown")
        try check(control.command("show") == nil && control.message != nil, "external console")
        try check(control.command("force") == "quit" && control.state == "stopping", "explicit force")
        control = QEMUControl()
        _ = control.command("force")
        _ = try receive(#"{"QMP":{}}"#)
        try check(try receive(#"{"id":"qmp_capabilities","return":{}}"#) == "quit", "force before start")

        var commands = QEMULines(limit: 32)
        var messages = [String]()
        for fragment in ["status\r", "\nforce" + String(repeating: " ", count: 5000), "\npause\n"] {
            try commands.feed(Array(fragment.utf8)[...], discardOversize: true) {
                messages.append(String(decoding: $0, as: UTF8.self))
            }
        }
        try check(messages == ["status", "pause"], "bounded command framing")
        try rejects("excessive QMP response") {
            try commands.feed([UInt8](repeating: 65, count: 100)[...]) { _ in }
        }
        print("Passed QMP and parent protocol checks")
    }

    static func storage(profile: QEMUProfile, scratch: URL) throws {
        let fm = FileManager.default
        let root = scratch.appendingPathComponent(profile.arch + ",format=qcow2")
        try fm.createDirectory(at: root, withIntermediateDirectories: false)
        let id = String(repeating: "a", count: 32)
        let disk = root.appendingPathComponent("Disk.raw")
        let iso = scratch.appendingPathComponent(profile.arch + ",snapshot=on.iso")
        let metadata = root.appendingPathComponent("machine.json")
        let efi = root.appendingPathComponent("EFI.bin")
        let identity = root.appendingPathComponent("MachineID.bin")
        try Data().write(to: disk)
        try check(truncate(disk.path, 1 << 30) == 0, "sparse disk")
        var spec: [String: Any] = ["version": 1, "id": id, "arch": profile.arch, "provider": "linux",
                                   "name": "VM,process=evil", "cpus": 1, "memory_mib": 512,
                                   "disk_gib": 1, "installer": iso.path]
        func save() throws { try JSONSerialization.data(withJSONObject: spec).write(to: metadata) }
        func open(_ prepare: Bool, installer: Bool = false) throws -> QEMUMachine {
            try QEMUMachine(bundle: root.path, id: id, profile: profile, prepare: prepare, installer: installer)
        }
        func inode(_ url: URL) throws -> UInt64 {
            var info = stat()
            try check(lstat(url.path, &info) == 0, "file missing")
            return info.st_ino
        }
        var image = Data(count: 64 * 1024)
        image.replaceSubrange(32769..<32774, with: "CD001".utf8)
        try image.write(to: iso)
        try save()
        try rejects("provider mismatch") { _ = try open(true) }
        spec["provider"] = profile.provider
        spec["cpus"] = true
        try save()
        try rejects("boolean CPU count") { _ = try open(true) }
        spec["cpus"] = 1
        try save()
        let binding = try "\(inode(root)):\(inode(disk))"
        setenv("COCOA_WAY_VM_STORAGE", "0:0", 1)
        defer { unsetenv("COCOA_WAY_VM_STORAGE") }
        try rejects("replaced storage") { _ = try open(true) }
        setenv("COCOA_WAY_VM_STORAGE", binding, 1)
        try fm.createSymbolicLink(at: efi, withDestinationURL: disk)
        try rejects("linked EFI") { _ = try open(true) }
        try check(!fm.fileExists(atPath: identity.path), "no partial preparation")
        try fm.removeItem(at: efi)
        let uuid = try autoreleasepool {
            let prepared = try open(true)
            try check(try prepared.preparedInodes == [inode(identity), inode(efi)], "inode order")
            try check(fm.contentsEqual(atPath: efi.path, andPath: profile.template.url.path), "variable seed")
            try check(try fm.contentsOfDirectory(atPath: root.path).count == 4, "layout")
            try rejects("concurrent admission") { _ = try open(false) }
            return prepared.uuid
        }
        try rejects("repeat preparation") { _ = try open(true) }
        try autoreleasepool {
            let install = try open(false, installer: true)
            let args = install.arguments(headless: false)
            try check(args.contains("cocoa") && args.contains("-S") && args.contains("exit-with-parent=on"),
                      "console and lifetime")
            try check(zip(args, args.dropFirst()).contains { $0 == "-nic" && $1 == "none" }, "offline startup")
            try check(!args.joined().contains("evil") && !args.joined().contains(iso.path), "no path injection")
            try check(install.uuid == uuid && install.attachments.count == 4, "installation")
            try check(args.contains(profile.arm ? "ramfb" : "VGA"), "firmware framebuffer")
            if CommandLine.arguments.contains("--smoke") { try smoke(install) }
        }
        try fm.removeItem(at: iso)
        try rejects("missing installer") { _ = try open(false, installer: true) }
        try autoreleasepool {
            let raw = try open(false)
            try check(raw.attachments.count == 3, "raw disk only after install")
            if CommandLine.arguments.contains("--smoke") {
                let eof = Pipe()
                try eof.fileHandleForWriting.close()
                let child = try QEMUChild(raw, headless: true)
                defer { child.reap() }
                try QEMUSession.monitor(child, parent: getppid(), input: eof.fileHandleForReading.fileDescriptor)
                try check(child.pid == 0, "reaped after parent EOF")
                print("Passed \(profile.arch) raw disk and parent EOF check")
            }
        }
        try Data(count: 512).write(to: efi)
        try rejects("truncated variable store") { _ = try open(false) }
    }

    // Exercise real firmware, fdsets and QMP with CPUs frozen. Never send cont.
    static func smoke(_ machine: QEMUMachine) throws {
        let child = try QEMUChild(machine, headless: true)
        defer { child.reap() }
        let deadline = DispatchTime.now() + 8
        var lines = QEMULines(limit: 64 * 1024)
        var prelaunch = false
        var devices = [String: Bool]()
        var buffer = [UInt8](repeating: 0, count: 4096)
        let fd = child.output.fileHandleForReading.fileDescriptor
        var poller = pollfd(fd: fd, events: Int16(POLLIN), revents: 0)
        while DispatchTime.now() < deadline {
            if poll(&poller, 1, 100) > 0 {
                let count = read(fd, &buffer, buffer.count)
                if count > 0 {
                    try lines.feed(buffer.prefix(count)) { line in
                        let reply = try JSONSerialization.jsonObject(with: line) as? [String: Any]
                        if reply?["QMP"] != nil { try child.send("qmp_capabilities") }
                        if reply?["id"] as? String == "qmp_capabilities" { try child.send("query-status") }
                        if reply?["id"] as? String == "query-status" {
                            let result = reply?["return"] as? [String: Any]
                            prelaunch = result?["status"] as? String == "prelaunch" && result?["running"] as? Bool == false
                            try child.send("query-block")
                        }
                        if reply?["id"] as? String == "query-block" {
                            for block in reply?["return"] as? [[String: Any]] ?? [] {
                                guard let name = block["device"] as? String,
                                      let media = block["inserted"] as? [String: Any] else { continue }
                                try check(media["drv"] as? String == "raw", "non-raw QEMU device \(name)")
                                devices[name] = media["ro"] as? Bool
                            }
                            try child.send("quit")
                        }
                    }
                }
            }
            if let status = try child.exitStatus() {
                let count = read(child.errors.fileHandleForReading.fileDescriptor, &buffer, buffer.count)
                let detail = String(decoding: buffer.prefix(max(count, 0)), as: UTF8.self)
                try check(status == 0 && prelaunch, "QEMU \(machine.profile.arch) admission: \(detail)")
                try check(devices == ["firmware": true, "variables": false, "system": false, "install": true],
                          "QEMU block read-only flags: \(devices)")
                print("Passed \(machine.profile.arch) QMP prelaunch, block modes, quit and waitpid")
                return
            }
        }
        throw WorkerError("Timed out waiting for frozen QEMU.")
    }
}
