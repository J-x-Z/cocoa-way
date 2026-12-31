import Darwin
import Foundation

// Build into a private target/ directory with all native/machines Swift sources except Entry.swift.
// --smoke additionally opens the installed QEMU profiles paused, headless and offline.
// --smoke-port checks the actual ARM64 Cocoa configuration paused, with no OS or network.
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
        try probeChecks()
        try protocolChecks()
        let uuid = UUID()
        let data = QEMUMachine.drives(uuid: uuid, media: .data)
        try check(data.contains("if=none,id=dataiso,media=cdrom,file=/dev/fdset/3,format=raw,readonly=on") &&
                  data.contains("usb-storage,drive=dataiso,bootindex=3") &&
                  data.contains { $0.hasPrefix("nvme,drive=system,") && $0.hasSuffix("bootindex=2") } &&
                  !data.joined().contains("bootindex=1"), "data CD must not preempt the system disk")
        try check(!QEMUMachine.drives(uuid: uuid, media: .none).joined().contains("/dev/fdset/3"),
                  "ordinary start must not retain data media")
        try check(QEMUMachine.drives(uuid: uuid, media: .installer(raw: false))
            .contains("usb-storage,drive=install,bootindex=1"), "installer priority changed")
        let allowsPort = QEMUMachine.diagnosticsDiskBoot(media:attachmentCount:prepared:)
        try check(allowsPort(nil, 3, false) && allowsPort(.windowsDiagnosticsISO, 4, false),
                  "diagnostics disk boot rejected")
        try check(!allowsPort(nil, 4, false) && !allowsPort(.installerOnce, 4, false) &&
                  !allowsPort(.dataISO, 4, false) && !allowsPort(.windowsDiagnosticsISO, 3, false) &&
                  !allowsPort(.windowsDiagnosticsISO, 4, true), "unauthorized diagnostics disk boot")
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

    static func probeChecks() throws {
        let off = ["available": false]
        let on = ["available": true]
        for refusal in [Host.Unavailable.signing, .translated, .unsupported] {
            for (hvf, tcg) in [(on, off), (off, on), (on, on), (off, off)] {
                let event = ProtocolIO.probeEvent(vz: .failure(refusal), hvf: hvf, tcg: tcg)
                try check(JSONSerialization.isValidJSONObject(event), "probe JSON")
                for key in ["vz", "macos", "rosetta"] {
                    let status = event[key] as? [String: Any]
                    try check(status?["available"] as? Bool == false &&
                              status?["reason"] as? String == refusal.rawValue, "unexpected \(key) access")
                }
                try check(event["surface_viewer"] == nil && event["bridge_media"] == nil,
                          "VZ-only tools advertised without VZ")
                try check(event["windows_hvf"] as? [String: Bool] == hvf &&
                          event["windows_tcg"] as? [String: Bool] == tcg, "Windows backend changed")
                if hvf == off && tcg == off {
                    try check(event["state"] as? String == "failed" &&
                              event["message"] as? String == refusal.rawValue &&
                              event["min_cpus"] == nil, "no usable backend")
                } else {
                    let system = ProcessInfo.processInfo
                    try check(event["windows_diagnostics_iso"] as? Bool == (Host.arch == "arm64" && hvf == on),
                              "diagnostics ISO must require ARM64 HVF")
                    try check(event["state"] as? String == "ready" &&
                              event["min_cpus"] as? Int == 1 &&
                              event["max_cpus"] as? Int == system.processorCount &&
                              event["min_memory_mib"] as? Int == 512 &&
                              event["max_memory_mib"] as? Int == Int(system.physicalMemory >> 20) &&
                              event["installer_once"] as? Bool == true &&
                              event["data_iso"] as? Bool == true, "QEMU-only limits or media")
                }
            }
        }
        let unknown = ProtocolIO.probeEvent(vz: .failure(WorkerError("/private/path")),
                                            hvf: off, tcg: off)
        try check(unknown["message"] as? String == Host.Unavailable.unsupported.rawValue,
                  "raw probe error escaped")
    }

    static func protocolChecks() throws {
        var control = QEMUControl()
        func receive(_ json: String) throws -> String? { try control.receive(Data(json.utf8)) }
        try check(try receive(#"{"QMP":{}}"#) == "qmp_capabilities", "QMP handshake")
        try check(try receive(#"{"id":"qmp_capabilities","return":{}}"#) == "cont", "start")
        try check(try receive(#"{"id":"cont","return":{}}"#) == nil && control.state == "running", "running")
        try lifecycleChecks(control)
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

    static func lifecycleChecks(_ running: QEMUControl) throws {
        var control = running
        func receive(_ json: String) throws -> String? { try control.receive(Data(json.utf8)) }

        _ = control.command("pause")
        _ = try receive(#"{"event":"STOP"}"#)
        _ = try receive(#"{"event":"RESUME"}"#)
        try check(try receive(#"{"id":"stop","return":{}}"#) == "query-status", "competing resume")
        try check(control.state == "pausing" && control.command("resume") == nil, "no premature resume")
        _ = try receive(#"{"id":"query-status","return":{"running":true,"status":"running"}}"#)
        try check(control.state == "running" && control.command("pause") == "stop", "pause remains available")
        _ = try receive(#"{"id":"stop","return":{}}"#)
        try check(control.command("resume") == "cont", "resume after pause")
        _ = try receive(#"{"event":"RESUME"}"#)
        _ = try receive(#"{"event":"STOP"}"#)
        try check(try receive(#"{"id":"cont","return":{}}"#) == "query-status", "competing stop")
        let checking = control
        _ = try receive(#"{"id":"query-status","return":{"running":false,"status":"paused"}}"#)
        try check(control.state == "paused" && control.command("resume") == "cont", "resume remains available")
        try check(control.parentDisconnected() == nil && !control.quit, "EOF during resume")
        _ = try receive(#"{"id":"cont","return":{}}"#)
        try check(control.parentDisconnected() == "system_powerdown", "graceful stop after resume")
        _ = try receive(#"{"id":"system_powerdown","error":{"desc":"busy"}}"#)
        try check(control.parentDisconnected() == nil && !control.quit, "no power button loop")

        control = checking
        _ = try receive(#"{"event":"RESUME"}"#)
        _ = try receive(#"{"id":"query-status","error":{"desc":"busy"}}"#)
        try check(control.state == "running" && control.message != nil, "latest event on query error")
        control = checking
        try check(control.expireConfirmation(at: .distantFuture) && control.state == "paused", "lost query reply")
        try check(control.command("resume") == "cont", "resume after query timeout")
        _ = try receive(#"{"event":"STOP"}"#)
        try check(try receive(#"{"id":"cont","return":{}}"#) == nil && control.state == "paused",
                  "do not reuse outstanding query ID")
        _ = try receive(#"{"id":"query-status","return":{"running":true}}"#)
        try check(control.state == "paused", "ignore expired reply")
        control = checking
        try check(control.command("force") == "quit", "force supersedes reconciliation")
        _ = try receive(#"{"id":"query-status","return":{"running":true}}"#)
        try check(control.state == "stopping", "late query cannot undo force")

        control = running
        _ = control.command("shutdown")
        _ = try receive(#"{"id":"system_powerdown","return":{}}"#)
        try check(control.command("pause") == "stop" && !control.shutdownRequested, "pausing wire state")
        _ = try receive(#"{"id":"stop","error":{"desc":"busy"}}"#)
        try check(control.shutdownRequested && control.parentDisconnected() == nil, "power button retained")

        control = running
        _ = control.command("pause")
        _ = try receive(#"{"event":"STOP"}"#)
        _ = try receive(#"{"id":"stop","error":{"desc":"already stopped"}}"#)
        try check(control.state == "paused" && control.parentDisconnected() == "quit", "never resume on EOF")

        control = running
        _ = control.command("shutdown")
        _ = try receive(#"{"event":"SHUTDOWN"}"#)
        _ = try receive(#"{"id":"system_powerdown","error":{"desc":"already shutting down"}}"#)
        _ = try receive(#"{"event":"RESUME"}"#)
        try check(control.state == "stopping" && control.parentDisconnected() == nil && !control.quit,
                  "guest shutdown wins over late replies and EOF")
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
        // Like a real worker, drop the parent's fdset and its open-file
        // description locks between QEMU processes, not just the child.
        if profile.arm && CommandLine.arguments.contains("--smoke-port") {
            for enabled in [false, true] {
                try autoreleasepool { try smoke(open(false), diagnostics: enabled) }
            }
        }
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
    static func smoke(_ machine: QEMUMachine, diagnostics: Bool? = nil) throws {
        let channel = diagnostics == true ? try GuestPort.channel() : nil
        let port = try channel.map { try QEMUGuestPort(device: $0.device) }
        let child = try QEMUChild(machine, headless: diagnostics == nil, guestPort: port)
        defer { child.reap() }
        defer { withExtendedLifetime(channel) {} }
        let deadline = DispatchTime.now() + 8
        var lines = QEMULines(limit: 64 * 1024)
        var prelaunch = false
        var portVerified = false
        var serialVerified = false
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
                            try child.send("query-chardev")
                        }
                        if reply?["id"] as? String == "query-chardev" {
                            let all = reply?["return"] as? [[String: Any]]
                            let channels = all?.filter { $0["label"] as? String == "cwguest" }
                            if diagnostics == true {
                                // -S means no guest driver can have opened the
                                // port. The anonymous chardev must already exist.
                                portVerified = channels?.count == 1
                                    && channels?.first?["filename"] as? String == "unix:"
                                    && channels?.first?["frontend-open"] as? Bool == false
                            } else {
                                portVerified = channels?.isEmpty == true
                            }
                            try child.send("query-pci")
                        }
                        if reply?["id"] as? String == "query-pci" {
                            if let buses = reply?["return"] as? [[String: Any]], !buses.isEmpty {
                                let serial = buses.flatMap { $0["devices"] as? [[String: Any]] ?? [] }.filter {
                                    guard let id = $0["id"] as? [String: Any],
                                          let device = id["device"] as? Int else { return false }
                                    return id["vendor"] as? Int == 0x1af4 && [0x1003, 0x1043].contains(device)
                                        && $0["qdev_id"] as? String == "cwserial"
                                }
                                serialVerified = serial.count == (diagnostics == true ? 1 : 0)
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
                var expected = ["firmware": true, "variables": false, "system": false]
                if diagnostics == nil { expected["install"] = true }
                try check(devices == expected, "QEMU block read-only flags: \(devices)")
                try check(portVerified, "unexpected QEMU diagnostic device state")
                try check(serialVerified, "unexpected VirtIO serial controller")
                print("Passed \(machine.profile.arch) QMP prelaunch, block modes, guest serial=\(port != nil), quit and waitpid")
                return
            }
        }
        throw WorkerError("Timed out waiting for frozen QEMU.")
    }
}
