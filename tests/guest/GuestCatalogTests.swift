import Darwin
import Foundation

// Standalone byte fixtures and local socketpairs, no running guest required.
@main
enum GuestCatalogTests {
    typealias Client = GuestCatalogClient

    static let session = "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
    static let appID = "ZYXWVUTSRQPONMLKJIHGFEDCBA"
    static let hello = #"{"v":1,"id":1,"result":{"protocol":"cocoa-way.guest","session":"\#(session)","capabilities":["status","apps.list"]}}"#
    static let linux = #"{"v":1,"id":2,"result":{"os":"linux","arch":"arm64"}}"#
    static let windows = #"{"v":1,"id":2,"result":{"os":"windows","arch":"amd64"}}"#
    static let helloRequest = line(#"{"v":1,"id":1,"method":"hello"}"#)
    static let statusRequest = line(#"{"v":1,"id":2,"method":"status"}"#)
    static let listRequest = line(#"{"v":1,"id":3,"method":"apps.list"}"#)
    static let graphicsRequest = line(#"{"v":1,"id":4,"method":"status","diagnostics":"graphics"}"#)
    static let d3d12Request = line(#"{"v":1,"id":4,"method":"status","diagnostics":"graphics_d3d12"}"#)
    static let armWindows = windows.replacingOccurrences(of: "amd64", with: "arm64")
    static let adapter = #"{"index":0,"kind":"candidate","vendor_id":65535,"device_id":4294967295,"driver_version":"32.0.1.65535","device_test":"11_1"}"#
    static let graphics = #"{"execution":"native","dxgi":true,"d3d11":true,"compiler_47":true,"enumeration":"complete","adapters":[\#(adapter)]}"#
    static let queried = #"{"v":1,"id":4,"result":{"os":"windows","arch":"arm64","graphics":\#(graphics)}}"#
    static let adapter12 = adapter.replacingOccurrences(of: #""11_1""#, with: #""11_1","d3d12_test":"created""#)
    static let queried12 = queried.replacingOccurrences(of: adapter, with: adapter12)
        .replacingOccurrences(of: #""d3d11":true"#, with: #""d3d11":true,"d3d12":true"#)
    static let oldAgent = #"{"v":1,"id":0,"error":"invalid_request"}"#

    static func line(_ text: String) -> Data { Data((text + "\n").utf8) }

    static func entry(_ name: String, id: String = appID) -> String {
        #"{"id":"\#(id)","name":"\#(name)","launchable":false}"#
    }

    static func list(_ entries: String, truncated: Bool = false) -> String {
        #"{"v":1,"id":3,"result":{"apps":[\#(entries)],"truncated":\#(truncated)}}"#
    }

    struct Mismatch: Error { let line: Int }

    static func check(_ ok: @autoclosure () throws -> Bool, line: Int = #line) throws {
        guard try ok() else { throw Mismatch(line: line) }
    }

    static func rejects<T>(_ expected: Client.Failure, _ operation: @autoclosure () throws -> T,
                           line: Int = #line) throws {
        do { _ = try operation() }
        catch let failure as Client.Failure where failure == expected { return }
        throw Mismatch(line: line)
    }

    static func started() throws -> Client {
        let client = Client()
        try check(client.start() == helloRequest)
        return client
    }

    static func listing(_ status: String = linux) throws -> Client {
        let client = try started()
        try check(client.receive(line(hello)) == .send(statusRequest))
        try check(client.receive(line(status)) == .send(listRequest))
        return client
    }

    static func exchange() throws {
        let client = try started()
        try rejects(.invalidState, client.start())
        let optIn = hello.replacingOccurrences(of: #""apps.list""#, with: #""apps.list","apps.launch""#)
        try check(client.receive(line(optIn)) == .send(statusRequest))
        try check(client.receive(line(linux)) == .send(listRequest))
        let calculator = entry("Calculator").replacingOccurrences(of: "false", with: "true")
        let label = #"Caf\u0065\u0301 \u0026 计算器 (2.0)"#
        let bytes = line(list(calculator + "," + entry(label, id: String(repeating: "7", count: 26)), truncated: true))
        for byte in bytes.dropLast() { try check(client.receive(Data([byte])) == .needMore) }
        let expected = Client.Snapshot(status: .init(os: .linux, arch: .arm64), apps: [
            .init(id: appID, name: "Calculator"),
            .init(id: String(repeating: "7", count: 26), name: "Cafe\u{301} & 计算器 (2.0)")
        ], truncated: true)
        try check(client.receive(bytes.suffix(1)) == .complete(expected))
        try client.finish()
        try rejects(.invalidState, client.receive(bytes))
        try rejects(.invalidState, client.start())

        let empty = Client.Snapshot(status: .init(os: .windows, arch: .amd64), apps: [], truncated: false)
        try check(listing(windows).receive(line(list(""))) == .complete(empty))
    }

    static func framing() throws {
        try rejects(.invalidState, Client().receive(line(hello)))
        let client = try started()
        let full = hello + String(repeating: " ", count: 65_536 - hello.utf8.count)
        try check(client.receive(Data(full.utf8)) == .needMore)
        try check(client.receive(Data([13])) == .needMore)
        try check(client.receive(Data([10])) == .send(statusRequest))
        try check(client.receive(Data(linux.utf8)) == .needMore)
        try rejects(.unexpectedEOF, client.finish())
        try rejects(.invalidState, client.receive(Data([10])))
        try rejects(.frameTooLarge, started().receive(line(full + " ")))
        try rejects(.frameTooLarge, started().receive(Data(repeating: 32, count: 65_537)))
        try rejects(.invalidReply, started().receive(line(hello) + line(linux)))
        try rejects(.invalidReply, started().receive(line(hello) + Data([32])))
        try rejects(.invalidReply, started().receive(Data([0xff, 10])))
    }

    static func schema() throws {
        let client = try started()
        try rejects(.invalidReply, client.receive(line(linux)))
        try rejects(.invalidState, client.receive(line(hello)))
        try rejects(.missingCapability, started().receive(line(hello.replacingOccurrences(of: #","apps.list""#, with: ""))))
        try rejects(.guestRejected, listing().receive(line(#"{"v":1,"id":3,"error":"catalog_unavailable"}"#)))
        for (key, replacement) in [
            (#""v":1"#, #""v":2"#), (#""v":1"#, #""v":1.0"#), (#""id":1"#, #""id":1e0"#),
            (#""id":1"#, #""id":true"#), (#""id":1"#, #""id":1,"\u0069d":1"#),
            ("cocoa-way.guest", "unknown"), (session, ""), (session, String(repeating: "0", count: 26)),
            (#""status""#, #""status","status""#), (#""status""#, #""status","other""#),
            (#""result":"#, #""error":"x","result":"#), (#""result":"#, #""extra":[[[[]]]],"result":"#),
            ("}}", "},}")
        ] {
            try rejects(.invalidReply, started().receive(line(hello.replacingOccurrences(of: key, with: replacement))))
        }
        for status in [hello, list(""), linux.replacingOccurrences(of: "linux", with: "darwin"),
                       linux.replacingOccurrences(of: "arm64", with: "x86_64"),
                       linux.replacingOccurrences(of: #""os":"#, with: #""os":"linux","os":"#)] {
            let peer = try started()
            try check(peer.receive(line(hello)) == .send(statusRequest))
            try rejects(.invalidReply, peer.receive(line(status)))
        }
    }

    static func catalog() throws {
        let label = String(repeating: "界", count: 32)
        let alphabet = Array("ABCDEFGHIJKLMNOPQRSTUVWXYZ234567")
        let entries = (0...64).map { index in
            entry(label, id: String(session.prefix(24)) + String(alphabet[index / 32]) + String(alphabet[index % 32]))
        }
        let full = list(entries.prefix(64).joined(separator: ","), truncated: true)
        guard case .complete(let snapshot) = try listing().receive(line(full)) else { throw Mismatch(line: #line) }
        try check(snapshot.apps.count == 64 && snapshot.apps.last?.name == label && snapshot.truncated)
        try rejects(.invalidReply, listing().receive(line(list(entries.joined(separator: ",")))))
        for name in ["", " ", " + ", "X ", " X", "-X", "A -B", "A..B", "A/B", "A;B", label + "A",
                     #"X\u202e"#, #"X\n"#, #"X\u0000"#, #"X\\Y"#, #"X\"Y"#, "-\u{301}X"] {
            try rejects(.invalidReply, listing().receive(line(list(entry(name)))))
        }
        let item = entry("Editor")
        for invalid in [list(item + "," + item), list(entry("Editor", id: "../file")),
                        list(item.replacingOccurrences(of: "false", with: "1")),
                        list(item.replacingOccurrences(of: #","launchable":false"#, with: "")),
                        list(item.replacingOccurrences(of: #""name":"#, with: #""name":"X","name":"#)),
                        list(item.replacingOccurrences(of: #""name":"#, with: #""path":"X","name":"#)),
                        list("").replacingOccurrences(of: "false", with: "0")] {
            try rejects(.invalidReply, listing().receive(line(invalid)))
        }
    }

    static func graphicsSchema() throws {
        let baseline = Client.Status(os: .windows, arch: .arm64)
        func decode(_ reply: String) throws -> GuestGraphics? {
            try GuestGraphics.decode(Data(reply.utf8), matching: baseline)
        }
        let good = try decode(queried)
        try check(good?.execution == .native && good?.adapters.count == 1)
        try check(good?.adapters.first?.deviceTest == .level11_1 && good?.adapters.first?.deviceID == .max)
        for unsupported in [oldAgent, #"{"v":1,"id":4,"error":"diagnostics_unavailable"}"#,
                            #"{"v":1,"id":4,"error":"unsupported_method"}"#,
                            armWindows.replacingOccurrences(of: #""id":2"#, with: #""id":4"#)] {
            try check(decode(unsupported) == nil)
        }
        let missing = #"{"execution":"unknown","dxgi":false,"d3d11":false,"compiler_47":false,"enumeration":"unavailable","adapters":[]}"#
        try check(decode(queried.replacingOccurrences(of: graphics, with: missing))?.enumeration == .unavailable)
        let failed = adapter.replacingOccurrences(of: #""11_1""#, with: #""failed","hresult":"0x887a0004""#)
        let entries = (0...8).map { failed.replacingOccurrences(of: #""index":0"#, with: #""index":\#($0)"#) }
        let limited = queried.replacingOccurrences(of: "complete", with: "limited")
        let full = limited.replacingOccurrences(of: adapter, with: entries.prefix(8).joined(separator: ","))
        try check(decode(full)?.adapters.last?.hresult == "0x887a0004")
        try rejects(.invalidReply, decode(limited.replacingOccurrences(of: adapter, with: entries.joined(separator: ","))))
        try rejects(.invalidReply, decode(full.replacingOccurrences(of: "0x887a0004", with: "untrusted")))
        try rejects(.invalidReply, decode(oldAgent.replacingOccurrences(of: #""id":0"#, with: #""id":4"#)))
        try rejects(.frameTooLarge, decode(queried + String(repeating: " ", count: 65_537)))
        for (key, replacement) in [
            (#""v":1"#, #""v":2"#), (#""id":4"#, #""id":2"#), ("windows", "linux"), ("arm64", "amd64"),
            (#""index":0"#, #""index":1"#), (#""index":0"#, #""index":0,"\u0069ndex":0"#),
            (#""dxgi":true"#, #""dxgi":true,"extra":false"#), ("4294967295", "4294967296"),
            ("65535,", "1e0,"), ("65535,", "1.0,"), ("32.0.1.65535", "32.0.1.65536"),
            ("32.0.1.65535", "private-path"), ("complete", "limited"), ("candidate", "software"),
            ("candidate", "warp"), ("native", "emulated"), ("11_1", "12_0"), ("11_1", "failed"),
            (#""d3d11":true"#, #""d3d11":false"#), (#""compiler_47":true"#, #""compiler_47":1"#),
            (#""index":0"#, #""index":0,"name":"private""#), ("}]}}}", "},]}}}")
        ] {
            let bad = queried.replacingOccurrences(of: key, with: replacement)
            do {
                try check(bad != queried)
                try rejects(.invalidReply, decode(bad))
            } catch {
                fputs("Unexpected graphics result for \(key) -> \(replacement)\n", stderr)
                throw error
            }
        }
        let client = try started()
        try check(client.receive(line(hello)) == .send(statusRequest))
        try rejects(.invalidReply, client.receive(line(queried.replacingOccurrences(of: #""id":4"#, with: #""id":2"#))))
    }

    static func d3d12Schema() throws {
        let baseline = Client.Status(os: .windows, arch: .arm64)
        func decode(_ reply: String) throws -> GuestGraphics? {
            try GuestGraphics.decode(Data(reply.utf8), matching: baseline, query: .graphicsD3D12)
        }
        let good = try decode(queried12)
        try check(good?.d3d12 == true && good?.adapters.first?.d3d12Test == .created)
        try check(decode(oldAgent) == nil)
        try rejects(.invalidReply, decode(queried))
        for mixed in [queried12, queried12.replacingOccurrences(of: adapter12, with: adapter),
                      queried.replacingOccurrences(of: adapter, with: adapter12),
                      queried.replacingOccurrences(of: #""11_1""#, with: #""11_1","d3d12_hresult":"0x80004005""#)] {
            try rejects(.invalidReply, GuestGraphics.decode(Data(mixed.utf8), matching: baseline))
        }
        try rejects(.invalidReply, Client.decodeStatus(Data(queried12.replacingOccurrences(
            of: #""id":4"#, with: #""id":2"#).utf8)))
        for (key, replacement) in [
            (#","d3d12":true"#, ""), (#""d3d12":true"#, #""d3d12":1"#),
            (#""d3d12":true"#, #""d3d12":true,"d3d12":true"#),
            (#","d3d12_test":"created""#, ""), ("created", "11_1"), ("created", "not_tested"),
            ("created", "failed"), (#""created""#, #""created","d3d12_hresult":"0x80004005""#),
            (#""created""#, #""invalid_result","d3d12_hresult":"0x80004005""#),
            (#""created""#, #""failed","hresult":"0x80004005""#),
            (#""d3d12":true"#, #""d3d12":false"#), ("11_1", "not_tested")
        ] {
            try rejects(.invalidReply, decode(queried12.replacingOccurrences(of: key, with: replacement)))
        }
        let only12 = queried12.replacingOccurrences(of: #""d3d11":true"#, with: #""d3d11":false"#)
            .replacingOccurrences(of: "11_1", with: "not_tested")
        try check(decode(only12)?.adapters.first?.d3d12Test == .created)
        for (key, replacement) in [("native", "emulated"), ("native", "unknown"), ("candidate", "software")] {
            let skipped = only12.replacingOccurrences(of: key, with: replacement)
            try rejects(.invalidReply, decode(skipped))
            try check(decode(skipped.replacingOccurrences(of: "created", with: "not_tested")) != nil)
        }

        let failed = adapter12.replacingOccurrences(of: #""11_1""#, with: #""failed","hresult":"0x887a0004""#)
            .replacingOccurrences(of: #""created""#, with: #""failed","d3d12_hresult":"0x80004005""#)
        let single = queried12.replacingOccurrences(of: adapter12, with: failed)
        for code in ["0x00000000", "0x7fffffff", "0x8000FFFF", "0X80004005", "0x8004005", "0x100000000"] {
            try rejects(.invalidReply, decode(single.replacingOccurrences(of: "0x80004005", with: code)))
        }
        let entries = (0...7).map { failed.replacingOccurrences(of: #""index":0"#, with: #""index":\#($0)"#) }
        let limited = queried12.replacingOccurrences(of: "complete", with: "limited")
        let full = limited.replacingOccurrences(of: adapter12, with: entries.joined(separator: ","))
        let data = Data(full.utf8)
        try check(Client.memberCount(data, graphics: true, d3d12: true) == 85)
        try rejects(.invalidReply, Client.memberCount(data, graphics: true))
        let overflow = full.replacingOccurrences(of: #""v":1"#, with: #""v":1,"extra":true"#)
        try rejects(.invalidReply, Client.memberCount(Data(overflow.utf8), graphics: true, d3d12: true))
        let last = try decode(full)?.adapters.last
        try check(last?.index == 7 && last?.hresult == "0x887a0004" && last?.d3d12HResult == "0x80004005")
        try rejects(.invalidReply, decode(full.replacingOccurrences(of: "limited", with: "complete")))
        let nine = (0...8).map { adapter12.replacingOccurrences(of: #""index":0"#, with: #""index":\#($0)"#) }
        try rejects(.invalidReply, decode(limited.replacingOccurrences(of: adapter12, with: nine.joined(separator: ","))))
    }

    enum PublicationCase: CaseIterable {
        case badMarker, malformed, extra, wrongOS, stopped, success
    }

    @MainActor
    static func publication(_ scenario: PublicationCase) async throws {
        var fds: [Int32] = [-1, -1]
        try check(socketpair(AF_UNIX, SOCK_STREAM, 0, &fds) == 0)
        let host = FileHandle(fileDescriptor: fds[0], closeOnDealloc: true)
        let peer = FileHandle(fileDescriptor: fds[1], closeOnDealloc: true)
        try GuestPort.nonblocking(host.fileDescriptor)
        try GuestPort.nonblocking(peer.fileDescriptor)
        var states: [GuestCatalogState] = []
        let reader = GuestPublication(port: host) { states.append($0) }
        defer { reader.stop() }

        func send(_ bytes: Data) throws {
            let n = bytes.withUnsafeBytes { write(peer.fileDescriptor, $0.baseAddress, $0.count) }
            try check(n == bytes.count)
        }

        func available(_ file: FileHandle, peek: Bool = false) throws -> Data {
            var buffer = [UInt8](repeating: 0, count: 4096)
            let n = recv(file.fileDescriptor, &buffer, buffer.count, peek ? MSG_PEEK : 0)
            if n < 0 && errno == EAGAIN { return Data() }
            try check(n > 0)
            return Data(buffer.prefix(n))
        }

        @MainActor
        func deliver(_ input: Data, reply: Data = Data(), terminal: GuestCatalogState? = nil,
                     at: Int = #line) async throws {
            try send(input)
            // The read handler runs on this same queue. Wait for it to consume
            // the fragment before asserting silence or sending another one.
            let deadline = DispatchTime.now() + 2
            while try !available(host, peek: true).isEmpty {
                try check(DispatchTime.now() < deadline, line: at)
                try await Task.sleep(nanoseconds: 1_000_000)
            }
            try check(available(peer) == reply, line: at)
            try check(states == (terminal.map { [$0] } ?? []), line: at)
        }

        let catalog = line(list(entry("Editor"), truncated: true))
        try check(available(peer).isEmpty && states.isEmpty)
        try await deliver(Data("CW_APPS_".utf8))
        if scenario != .badMarker {
            try await deliver(Data("V1".utf8))
            try await deliver(line(""), reply: helloRequest)
            try await deliver(line(hello), reply: statusRequest)
            try await deliver(line(scenario == .wrongOS ? windows : linux), reply: listRequest)
        }
        switch scenario {
        case .badMarker: try await deliver(line("V2"), terminal: .failed)
        case .malformed: try await deliver(line("{"), terminal: .failed)
        case .extra: try await deliver(catalog + catalog, terminal: .failed)
        case .wrongOS: try await deliver(catalog, terminal: .failed)
        case .stopped:
            // Queue a valid final reply, then cancel before the handler can run.
            try send(catalog)
            reader.stop()
        case .success:
            try await deliver(catalog.dropLast())
            try await deliver(catalog.suffix(1), reply: line("CW_APPS_OK"),
                              terminal: .ready(arch: "arm64", names: ["Editor"], truncated: true))
        }

        // Keep the reader alive through late data and EOF, even after stop().
        let expected = scenario == .stopped ? [] : states
        if scenario != .stopped { try send(catalog) }
        try check(shutdown(peer.fileDescriptor, SHUT_WR) == 0)
        try await Task.sleep(nanoseconds: 30_000_000)
        try check(states == expected && available(peer).isEmpty)
    }

    enum DiagnosticCase: CaseIterable {
        case ordinary, linux, success, d3d12, legacy, malformed, timeout, cancelled, eof
    }

    @MainActor
    static func diagnostics(_ scenario: DiagnosticCase) async throws {
        // Cover both split stdio pipes and the project's existing duplex socket.
        let channel = try GuestPort.channel()
        let toAgent = Pipe(), fromAgent = Pipe()
        let split = scenario == .success || scenario == .eof
        let requests = split ? toAgent.fileHandleForReading : channel.device
        let replies = split ? fromAgent.fileHandleForWriting : channel.device
        let reader = split ? fromAgent.fileHandleForReading : channel.host
        let writer = split ? toAgent.fileHandleForWriting : channel.host
        let extended = scenario == .d3d12
        let session = try GuestDiagnostics(reading: reader, writing: writer,
                                           timeoutMS: scenario == .timeout ? 150 : 2_000, windowsVirtio: extended)
        defer { session.stop() }
        let fd = requests.fileDescriptor
        try check(fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK) == 0)

        func readRequest() throws -> Data {
            var bytes = [UInt8](repeating: 0, count: 512)
            let n = read(fd, &bytes, bytes.count)
            if n < 0 && errno == EAGAIN { return Data() }
            try check(n > 0)
            return Data(bytes.prefix(n))
        }
        func expect(_ request: Data) async throws {
            let deadline = DispatchTime.now() + 2
            var seen = Data()
            while seen.count < request.count {
                try check(DispatchTime.now() < deadline)
                seen.append(try readRequest())
                if seen.count < request.count { try await Task.sleep(nanoseconds: 1_000_000) }
            }
            try check(seen == request)
        }

        try check(readRequest().isEmpty)
        let initial = Task { try await session.status() }
        if extended { try replies.write(contentsOf: line("CW_WINDOWS_D3D12_V1")) }
        try await expect(helloRequest)
        try replies.write(contentsOf: line(hello.replacingOccurrences(of: #","apps.list""#, with: "")))
        try await expect(statusRequest)
        try replies.write(contentsOf: line(scenario == .linux ? linux : armWindows))
        let baseline = try await initial.value
        try check(baseline.os == (scenario == .linux ? .linux : .windows) && baseline.arch == .arm64)
        try check(readRequest().isEmpty)
        if scenario == .ordinary { return }
        if scenario == .linux {
            let result = try await session.graphics()
            try check(result == nil && readRequest().isEmpty)
            return
        }

        let probe = Task { try await session.graphics() }
        try await expect(extended ? d3d12Request : graphicsRequest)
        switch scenario {
        case .success, .d3d12:
            try replies.write(contentsOf: Data((extended ? queried12 : queried).utf8))
            try replies.write(contentsOf: Data([13, 10]))
            let value = try await probe.value
            let cached = try await session.graphics()
            try check(value?.adapters.first?.vendorID == 65535 && value == cached)
            try check(value?.d3d12 == (extended ? true : nil))
        case .legacy:
            try replies.write(contentsOf: line(oldAgent))
            let value = try await probe.value
            try check(value == nil)
        case .malformed:
            try replies.write(contentsOf: line("{"))
            do { _ = try await probe.value; throw Mismatch(line: #line) }
            catch Client.Failure.invalidReply {}
        case .timeout:
            try replies.write(contentsOf: Data(queried.prefix(8).utf8))
            do { _ = try await probe.value; throw Mismatch(line: #line) }
            catch let error as POSIXError where error.code == .ETIMEDOUT {}
        case .cancelled:
            probe.cancel()
            do { _ = try await probe.value; throw Mismatch(line: #line) }
            catch is CancellationError {}
        case .eof:
            try replies.close()
            do { _ = try await probe.value; throw Mismatch(line: #line) }
            catch Client.Failure.unexpectedEOF {}
        default: throw Mismatch(line: #line)
        }
        let saved = try await session.status()
        try check(saved == baseline && readRequest().isEmpty)
    }

    struct LocalReport: Encodable {
        let os: String
        let arch: String
        let diagnostic: String
        let graphics: GuestGraphics?
    }

    @MainActor
    static func localReport(windowsVirtio: Bool) async throws {
        if windowsVirtio {
            // Drive the same incremental reader as the panel worker. The
            // standalone tester has no QMP loop, so also bound initial silence.
            let probe = try WindowsPortProbe(host: .standardInput)
            var endpoint = pollfd(fd: probe.fd, events: Int16(POLLIN), revents: 0)
            let end = DispatchTime.now() + 30
            while DispatchTime.now() < end {
                let count = poll(&endpoint, 1, 100)
                if count < 0 && errno == EINTR { continue }
                guard count >= 0 else { break }
                if probe.advance(readable: count > 0) { break }
            }
            guard let result = probe.result, result != .unavailable else {
                throw GuestDiagnostics.WindowsPortError.unavailable
            }
            let report = LocalReport(os: "windows", arch: "arm64",
                                     diagnostic: probe.graphics == nil ? "unavailable" : "reported",
                                     graphics: probe.graphics)
            print(String(decoding: try JSONEncoder().encode(report), as: UTF8.self))
            return
        }
        let session = try GuestDiagnostics(port: .standardInput)
        defer { session.stop() }
        let status = try await session.status()
        let graphics: GuestGraphics?
        let diagnostic: String
        do {
            graphics = try await session.graphics()
            diagnostic = graphics == nil ? "unavailable" : "reported"
        } catch {
            graphics = nil
            diagnostic = "failed"
        }
        let report = LocalReport(os: status.os.rawValue, arch: status.arch.rawValue,
                                 diagnostic: diagnostic, graphics: graphics)
        print(String(decoding: try JSONEncoder().encode(report), as: UTF8.self))
    }

    @MainActor
    static func main() async throws {
        if CommandLine.arguments.count == 2 &&
            ["--graphics-stdin", "--windows-graphics-stdin"].contains(CommandLine.arguments[1]) {
            do { try await localReport(windowsVirtio: CommandLine.arguments[1] == "--windows-graphics-stdin") }
            catch let error as GuestDiagnostics.WindowsPortError {
                fputs(error.localizedDescription + "\n", stderr)
                exit(1)
            }
            catch { fputs("Guest status unavailable\n", stderr); exit(1) }
            return
        }
        guard CommandLine.arguments.count == 1 else { exit(2) }
        try exchange()
        try framing()
        try schema()
        try catalog()
        print("PASS GuestCatalog: read-only exchange, framing, schema, status and catalog bounds")
        try graphicsSchema()
        try d3d12Schema()
        for scenario in DiagnosticCase.allCases { try await diagnostics(scenario) }
        print("PASS GuestDiagnostics: explicit graphics, schema, pipes, legacy, timeout, cancellation and EOF")
        try await windowsPort()
        print("PASS Windows port: opt-in, inherited local FD, separate stdio, simulated Windows status and graphics")
        for scenario in PublicationCase.allCases { try await publication(scenario) }
        print("PASS GuestPublication: marker gating, failures, cancellation and single publication")
    }
}
