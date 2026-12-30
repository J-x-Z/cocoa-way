import Foundation

/// One explicitly initiated exchange per pipe. Serialize calls and write each
/// request in full before reading again. Nothing here authenticates the peer.
final class GuestCatalogClient {
    struct Status: Decodable, Equatable, Sendable {
        enum OS: String, Decodable, Sendable { case linux, windows }
        enum Arch: String, Decodable, Sendable { case arm64, amd64 }
        let os: OS
        let arch: Arch
    }

    struct App: Equatable {
        let id: String
        let name: String
    }

    struct Snapshot: Equatable {
        let status: Status
        let apps: [App]
        let truncated: Bool
    }

    enum Event: Equatable {
        case needMore
        case send(Data)
        case complete(Snapshot)
    }

    enum Failure: Error, Equatable {
        case invalidState, unexpectedEOF, frameTooLarge, invalidReply, guestRejected, missingCapability
    }

    private enum Phase { case idle, hello, status, list(Status), complete, failed }
    private var phase = Phase.idle
    private var frame = Frame()
    private static let frameLimit = 65_536
    private static let maxApps = 64
    static let helloRequest = Data((#"{"v":1,"id":1,"method":"hello"}"# + "\n").utf8)
    static let statusRequest = Data((#"{"v":1,"id":2,"method":"status"}"# + "\n").utf8)

    func start() throws -> Data {
        guard case .idle = phase else { throw Failure.invalidState }
        phase = .hello
        return Self.helloRequest
    }

    func receive(_ bytes: Data) throws -> Event {
        switch phase {
        case .idle, .complete, .failed: throw Failure.invalidState
        case .hello, .status, .list: break
        }
        do {
            guard let data = try frame.append(bytes) else { return .needMore }
            return try advance(data)
        } catch {
            phase = .failed
            frame = Frame()
            throw (error as? Failure) ?? Failure.invalidReply
        }
    }

    struct Frame {
        private var frame = Data()

        mutating func append(_ bytes: Data) throws -> Data? {
            // Permit one extra byte only for a CR split from its LF.
            guard bytes.count <= frameLimit + 2 - frame.count else { throw Failure.frameTooLarge }
            let lf = bytes.firstIndex(of: 10)
            if let lf, lf != bytes.index(before: bytes.endIndex) { throw Failure.invalidReply }
            frame.append(bytes.prefix(upTo: lf ?? bytes.endIndex))
            guard frame.count <= frameLimit || (frame.count == frameLimit + 1 && frame.last == 13)
            else { throw Failure.frameTooLarge }
            guard lf != nil else { return nil }
            if frame.last == 13 { frame.removeLast() }
            defer { frame.removeAll() }
            return frame
        }
    }

    /// Call on EOF, not on a temporary lack of readable bytes.
    func finish() throws {
        guard case .complete = phase else {
            phase = .failed
            frame = Frame()
            throw Failure.unexpectedEOF
        }
    }

    struct Reply<Result: Decodable>: Decodable {
        let v: Int
        let id: Int
        let result: Result?
        let error: String?
    }

    private struct Hello: Decodable {
        let `protocol`: String
        let session: String
        let capabilities: [String]
    }

    private struct ListResult: Decodable {
        struct Entry: Decodable {
            let id: String
            let name: String
            let launchable: Bool // Required wire field, deliberately not exported.
        }
        let apps: [Entry]
        let truncated: Bool
    }

    private static func result<T: Decodable>(_ type: T.Type, from frame: Data, id: Int,
                                             fields: (T) -> Int) throws -> T {
        let members = try memberCount(frame)
        guard let reply = try? JSONDecoder().decode(Reply<T>.self, from: frame),
              reply.v == 1, reply.id == id else { throw Failure.invalidReply }
        if reply.error != nil && members == 3 { throw Failure.guestRejected }
        guard let value = reply.result, reply.error == nil, members == 3 + fields(value)
        else { throw Failure.invalidReply }
        return value
    }

    static func checkHello(_ frame: Data, requireCatalog: Bool, statusOnly: Bool = false) throws {
        let hello = try result(Hello.self, from: frame, id: 1) { _ in 3 }
        guard hello.protocol == "cocoa-way.guest", validID(hello.session),
              hello.capabilities.count <= 3 else { throw Failure.invalidReply }
        let capabilities = Set(hello.capabilities)
        guard capabilities.count == hello.capabilities.count,
              capabilities.isSubset(of: ["status", "apps.list", "apps.launch"])
        else { throw Failure.invalidReply }
        guard capabilities.contains("status"), !requireCatalog || capabilities.contains("apps.list")
        else { throw Failure.missingCapability }
        if statusOnly && capabilities != ["status"] { throw Failure.invalidReply }
    }

    static func decodeStatus(_ frame: Data) throws -> Status {
        try result(Status.self, from: frame, id: 2) { _ in 2 }
    }

    private func advance(_ frame: Data) throws -> Event {
        switch phase {
        case .hello:
            try Self.checkHello(frame, requireCatalog: true)
            phase = .status
            return .send(Self.statusRequest)
        case .status:
            let status = try Self.decodeStatus(frame)
            phase = .list(status)
            return .send(Data((#"{"v":1,"id":3,"method":"apps.list"}"# + "\n").utf8))
        case .list(let status):
            let list = try Self.result(ListResult.self, from: frame, id: 3) { 2 + 3 * $0.apps.count }
            guard list.apps.count <= Self.maxApps else { throw Failure.invalidReply }
            var ids = Set<String>()
            let apps = try list.apps.map { entry -> App in
                guard Self.validID(entry.id), ids.insert(entry.id).inserted, Self.safeName(entry.name)
                else { throw Failure.invalidReply }
                return App(id: entry.id, name: entry.name)
            }
            phase = .complete
            return .complete(Snapshot(status: status, apps: apps, truncated: list.truncated))
        default: throw Failure.invalidState
        }
    }

    // Go's crypto/rand.Text() emits 26 unpadded base32 characters in v1.
    private static func validID(_ id: String) -> Bool {
        id.utf8.count == 26 && id.utf8.allSatisfy { (65...90).contains($0) || (50...55).contains($0) }
    }

    // Mirror guest-tools/catalog.go safeName by scalar, not grapheme cluster.
    private static func safeName(_ name: String) -> Bool {
        guard name.utf8.count <= 96, name.utf8.last != 32 else { return false }
        var word = false
        var previous: Unicode.Scalar?
        for scalar in name.unicodeScalars {
            switch scalar.properties.generalCategory {
            case .uppercaseLetter, .lowercaseLetter, .titlecaseLetter, .modifierLetter, .otherLetter, .decimalNumber:
                word = true
            case .nonspacingMark, .spacingMark, .enclosingMark: break
            default:
                guard " .-+()&_".unicodeScalars.contains(scalar),
                      !(previous == nil && scalar == " "),
                      !(scalar == "-" && (previous == nil || previous == " ")),
                      !(scalar == "." && previous == ".") else { return false }
            }
            previous = scalar
        }
        return word
    }

    // JSONDecoder ignores duplicate/extra keys. Count members against the
    // required schema, bound nesting and collection work before decoding,
    // Graphics alone has one extra level (adapter records) and uint32 IDs.
    static func memberCount(_ frame: Data, graphics: Bool = false, d3d12: Bool = false) throws -> Int {
        guard frame.count <= frameLimit else { throw Failure.frameTooLarge }
        guard let text = String(data: frame, encoding: .utf8) else { throw Failure.invalidReply }
        // Eight adapters require "limited" (no enumeration HRESULT). Only the
        // extended reply can contain nine fields per adapter. Keep v1 at 69/65.
        let graphicsLimit = d3d12 ? 13 + 8 * 9 : 69
        var quoted = false, escaped = false
        var depth = 0, members = 0, commas = 0
        var digits = 0
        var previous: Unicode.Scalar?
        for scalar in text.unicodeScalars {
            if quoted {
                if escaped { escaped = false }
                else if scalar == "\\" { escaped = true }
                else if scalar == "\"" { quoted = false }
                continue
            }
            switch scalar {
            case " ", "\t", "\r": continue
            case "\"": quoted = true
            case "[", "{":
                depth += 1
                guard depth <= (graphics ? 5 : 4) else { throw Failure.invalidReply }
            case "]", "}":
                depth -= 1
                guard previous != "," else { throw Failure.invalidReply }
            case ":":
                members += 1
                guard members <= (graphics ? graphicsLimit : 5 + 3 * maxApps) else { throw Failure.invalidReply }
            case ",":
                commas += 1
                guard commas <= (graphics ? graphicsLimit - 4 : 3 + 3 * maxApps) else { throw Failure.invalidReply }
            case "0"..."9" where graphics:
                if previous == ":" {
                    digits = 1
                } else {
                    // JSONDecoder will coerce 1e0 to UInt32. Only accept
                    // consecutive decimal digits following the member colon.
                    guard let previous, ("0"..."9").contains(previous) else { throw Failure.invalidReply }
                    digits += 1
                }
                guard digits <= 10 else { throw Failure.invalidReply }
            case "1", "2", "3":
                guard previous == ":" else { throw Failure.invalidReply }
            case "t", "r", "u", "e", "f", "a", "l", "s": break
            default: throw Failure.invalidReply
            }
            previous = scalar
        }
        return members
    }
}
