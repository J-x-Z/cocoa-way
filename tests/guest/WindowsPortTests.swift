import Darwin
import Foundation

extension GuestCatalogTests {
    private static func monitorProbe() throws {
        let statusOnly = hello.replacingOccurrences(of: #","apps.list""#, with: "")
        func exchange(_ response: String, _ expected: WindowsPortProbe.Result,
                      extended: Bool = false, d3d12: String? = nil) throws {
            let marker = extended ? "CW_WINDOWS_D3D12_V1" : "CW_WINDOWS_V1"
            let third = extended ? d3d12Request : graphicsRequest
            let pair = try GuestPort.channel()
            let probe = try WindowsPortProbe(host: pair.host)
            let now = DispatchTime.now() + 600
            try check(!probe.advance(readable: false, now: now))
            for (reply, request) in [(marker, helloRequest), (statusOnly, statusRequest), (armWindows, third)] {
                try check(probe.result == nil && probe.d3d12Result == nil)
                try pair.device.write(contentsOf: Data(reply.utf8))
                try check(!probe.advance(readable: true, now: now))
                var bytes = [UInt8](repeating: 0, count: 128)
                try check(recv(pair.device.fileDescriptor, &bytes, bytes.count, MSG_DONTWAIT) < 0 && errno == EAGAIN)
                try pair.device.write(contentsOf: Data([10]))
                try check(!probe.advance(readable: true, now: now))
                let n = recv(pair.device.fileDescriptor, &bytes, bytes.count, MSG_DONTWAIT)
                try check(n == request.count && Data(bytes.prefix(n)) == request)
            }
            try pair.device.write(contentsOf: line(response))
            try check(probe.advance(readable: true, now: now))
            try check(probe.result == expected && probe.fd == -1 && !probe.advance(readable: true))
            try check(probe.d3d12Result?.rawValue == d3d12)
            if expected == .unavailable || expected == .unsupported { try check(probe.graphics == nil) }
        }
        let unsupported = #"{"v":1,"id":4,"error":"unsupported_method"}"#
        try exchange(queried, .level11_1)
        try exchange(queried.replacingOccurrences(of: "11_1", with: "11_0"), .level11_0)
        try exchange(queried.replacingOccurrences(of: adapter, with: ""), .noCandidate)
        try exchange(queried.replacingOccurrences(of: "candidate", with: "software"), .unavailable)
        try exchange(unsupported, .unsupported)
        try exchange(queried12, .unavailable)
        try exchange(queried, .unavailable, extended: true)
        try exchange(unsupported, .unsupported, extended: true)
        try exchange(queried12.replacingOccurrences(of: "created", with: "failed"), .unavailable, extended: true)
        let missing = queried12.replacingOccurrences(of: #""d3d12":true"#, with: #""d3d12":false"#)
            .replacingOccurrences(of: "created", with: "not_tested")
        try exchange(missing, .level11_1, extended: true, d3d12: "missing_runtime")
        try exchange(queried12.replacingOccurrences(of: adapter12, with: ""), .noCandidate,
                     extended: true, d3d12: "no_candidate")
        let emulated = queried12.replacingOccurrences(of: "native", with: "emulated")
            .replacingOccurrences(of: "11_1", with: "not_tested")
            .replacingOccurrences(of: "created", with: "not_tested")
        try exchange(emulated, .untested, extended: true, d3d12: "untested")
        try exchange(queried12.replacingOccurrences(of: "created", with: "invalid_result"), .level11_1,
                     extended: true, d3d12: "failed")
        let failed = adapter12.replacingOccurrences(of: #""created""#, with: #""failed","d3d12_hresult":"0x887a0004""#)
        try exchange(queried12.replacingOccurrences(of: adapter12, with: failed), .level11_1,
                     extended: true, d3d12: "failed")
        let created = adapter12.replacingOccurrences(of: "11_1", with: "invalid_result")
        try exchange(queried12.replacingOccurrences(of: adapter12, with: created), .failed,
                     extended: true, d3d12: "created")
        let second = created.replacingOccurrences(of: #""index":0"#, with: #""index":1"#)
        try exchange(queried12.replacingOccurrences(of: adapter12, with: failed + "," + second), .level11_1,
                     extended: true, d3d12: "created")
        for bad in ["CW_APPS_V1\n", "CW_WINDOWS_V1\njunk", "CW_WINDOWS_D3D12_V2\n", "CW_WIND"] {
            let pair = try GuestPort.channel()
            let probe = try WindowsPortProbe(host: pair.host)
            try pair.device.write(contentsOf: Data(bad.utf8))
            let now = DispatchTime.now()
            let closed = probe.advance(readable: true, now: now)
            try check(closed || probe.advance(readable: false, now: now + 8))
            try check(probe.result == .unavailable)
        }
    }

    @MainActor
    static func windowsPort() async throws {
        try monitorProbe()
        // Absent driver/agent or an old transport must not cause blind writes.
        for marker in ["", "CW_APPS_V1\n", "CW_WINDOWS_V2\n"] {
            let pair = try GuestPort.channel()
            let session = try GuestDiagnostics(reading: pair.host, writing: pair.host,
                                               timeoutMS: 100, windowsVirtio: true)
            if !marker.isEmpty { try pair.device.write(contentsOf: Data(marker.utf8)) }
            do { _ = try await session.status(); throw Mismatch(line: #line) }
            catch GuestDiagnostics.WindowsPortError.unavailable {}
            var byte: UInt8 = 0
            try check(recv(pair.device.fileDescriptor, &byte, 1, MSG_DONTWAIT) < 0 && errno == EAGAIN)
            if marker.isEmpty {
                // An explicit retry after complete silence may now send hello.
                try pair.device.write(contentsOf: line("CW_WINDOWS_V1"))
                try check(shutdown(pair.device.fileDescriptor, SHUT_WR) == 0)
                do { _ = try await session.status(); throw Mismatch(line: #line) }
                catch GuestDiagnostics.WindowsPortError.unavailable {}
                var bytes = [UInt8](repeating: 0, count: 256)
                let n = recv(pair.device.fileDescriptor, &bytes, bytes.count, MSG_DONTWAIT)
                try check(n == helloRequest.count && Data(bytes.prefix(n)) == helloRequest)
                try await rejectsAfterHandshake(session)
            }
            session.stop()
        }
        do { _ = try QEMUGuestPort(device: Pipe().fileHandleForWriting); throw Mismatch(line: #line) }
        catch is POSIXError {}

        let channel = try GuestPort.channel()
        let endpoint = try QEMUGuestPort(device: channel.device)
        let fd = channel.device.fileDescriptor
        try check(fcntl(fd, F_GETFD) & FD_CLOEXEC != 0 && fcntl(channel.host.fileDescriptor, F_GETFD) & FD_CLOEXEC != 0)
        var actions: posix_spawn_file_actions_t?
        var attributes: posix_spawnattr_t?
        try check(posix_spawn_file_actions_init(&actions) == 0)
        defer { posix_spawn_file_actions_destroy(&actions) }
        try check(posix_spawnattr_init(&attributes) == 0)
        defer { posix_spawnattr_destroy(&attributes) }
        try check(posix_spawnattr_setflags(&attributes, Int16(POSIX_SPAWN_CLOEXEC_DEFAULT)) == 0)
        for (arm, disk, headless) in [(false, true, false), (true, false, false), (true, true, true)] {
            do {
                _ = try endpoint.attach(to: &actions, arm: arm, diskBoot: disk, headless: headless)
                throw Mismatch(line: #line)
            } catch let e as POSIXError where e.code == .ENOTSUP {}
        }
        let options = try endpoint.attach(to: &actions, arm: true, diskBoot: true, headless: false)
        try check(options == ["-chardev", "socket,id=cwguest,fd=\(fd),server=off",
                              "-device", "virtio-serial-pci,id=cwserial",
                              "-device", "virtserialport,bus=cwserial.0,chardev=cwguest,name=org.cocoaway.guest.v1"])
        do {
            _ = try endpoint.attach(to: &actions, arm: true, diskBoot: true, headless: false)
            throw Mismatch(line: #line)
        } catch let e as POSIXError where e.code == .ENOTSUP {}

        // Run only a local Go test binary. Exercise the same spawn actions
        // as QEMU with independent stdin/stdout and an inherited guest FD.
        let input = Pipe(), output = Pipe()
        try check(posix_spawn_file_actions_adddup2(&actions, input.fileHandleForReading.fileDescriptor, 0) == 0)
        try check(posix_spawn_file_actions_adddup2(&actions, output.fileHandleForWriting.fileDescriptor, 1) == 0)
        try check(posix_spawn_file_actions_addinherit_np(&actions, STDERR_FILENO) == 0)
        let program = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent()
            .appendingPathComponent("guest-fixture.test").path
        let argv = [program, "-test.run=^TestVirtioInheritedPort$", "-test.timeout=8s"].map { strdup($0) } + [nil]
        let env = [strdup("CW_GUEST_FIXTURE_FD=\(fd)"), nil]
        defer { for p in argv + env { free(p) } }
        var pid: pid_t = 0
        try check(posix_spawn(&pid, program, &actions, &attributes, argv, env) == 0)
        defer {
            if pid > 0 {
                kill(pid, SIGKILL)
                while waitpid(pid, nil, 0) < 0 && errno == EINTR {}
            }
        }
        endpoint.close()
        try input.fileHandleForReading.close()
        try output.fileHandleForWriting.close()
        try input.fileHandleForWriting.write(contentsOf: Data("ping".utf8))
        let session = try GuestDiagnostics(windowsVirtioPort: channel.host)
        let baseline = try await session.status()
        try check(baseline.os == .windows && baseline.arch == .arm64)
        let g = try await session.graphics()
        try check(g?.enumeration == .unavailable && g?.adapters.isEmpty == true)
        session.stop()
        try channel.host.close()
        var status: Int32 = 0
        let deadline = DispatchTime.now() + 3
        while pid > 0 {
            let result = waitpid(pid, &status, WNOHANG)
            if result == pid { pid = 0; break }
            try check((result == 0 || errno == EINTR) && DispatchTime.now() < deadline)
            try await Task.sleep(nanoseconds: 1_000_000)
        }
        try check(status == 0)
        let reply = try output.fileHandleForReading.readToEnd() ?? Data()
        try check(reply == Data("pong\nPASS\n".utf8))
    }

    @MainActor
    private static func rejectsAfterHandshake(_ session: GuestDiagnostics) async throws {
        do { _ = try await session.status(); throw Mismatch(line: #line) }
        catch Client.Failure.invalidState {}
    }
}
