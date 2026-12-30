import Darwin
import Foundation

private extension GuestGraphics {
    var noCandidate: Bool {
        enumeration == .complete && !adapters.contains { $0.kind == .candidate || $0.kind == .descriptorFailed }
    }
}

/// One status-only exchange alongside QMP. Waiting for the signed driver and
/// agent costs no probes or timer; once a frame starts its deadline is fixed.
final class WindowsPortProbe {
    enum Result: String {
        case unavailable, unsupported, untested, failed
        case noCandidate = "no_candidate", level11_0 = "11_0", level11_1 = "11_1"

        init(_ report: GuestGraphics?) {
            guard let report else { self = .unsupported; return }
            let tests = report.adapters.map(\.deviceTest)
            if tests.contains(.level11_1) { self = .level11_1 }
            else if tests.contains(.level11_0) { self = .level11_0 }
            else if tests.contains(.failed) || tests.contains(.invalidResult) { self = .failed }
            else if report.noCandidate { self = .noCandidate }
            else { self = .untested }
        }
    }

    enum D3D12Result: String {
        case missingRuntime = "missing_runtime", noCandidate = "no_candidate", untested, failed, created

        init?(_ report: GuestGraphics?) {
            guard let report, let runtime = report.d3d12 else { return nil }
            if !runtime { self = .missingRuntime }
            else if report.adapters.contains(where: { $0.d3d12Test == .created }) { self = .created }
            else if report.adapters.contains(where: { $0.d3d12Test == .failed || $0.d3d12Test == .invalidResult }) {
                self = .failed
            } else if report.noCandidate { self = .noCandidate }
            else { self = .untested }
        }
    }

    private typealias Client = GuestCatalogClient
    private enum Step {
        case marker, hello(GuestGraphics.Query), status(GuestGraphics.Query), graphics(Client.Status, GuestGraphics.Query)
    }
    private var step = Step.marker
    private var frame = Client.Frame()
    private var deadline: DispatchTime?
    private let host: FileHandle
    private(set) var graphics: GuestGraphics?
    private(set) var result: Result?
    private(set) var d3d12Result: D3D12Result?
    var fd: Int32 { result == nil ? host.fileDescriptor : -1 }

    init(host: FileHandle) throws {
        try GuestPort.requireLocalStream(host.fileDescriptor, anonymous: true)
        try GuestPort.nonblocking(host.fileDescriptor)
        self.host = host
    }

    private func accept(_ data: Data) throws -> Data? {
        switch step {
        case .marker:
            step = .hello(try GuestGraphics.Query(windowsMarker: data))
            return Client.helloRequest
        case .hello(let query):
            try Client.checkHello(data, requireCatalog: false, statusOnly: true)
            step = .status(query)
            return Client.statusRequest
        case .status(let query):
            let state = try Client.decodeStatus(data)
            guard state.os == .windows && state.arch == .arm64 else { throw Client.Failure.invalidReply }
            step = .graphics(state, query)
            return query.request
        case .graphics(let state, let query):
            graphics = try GuestGraphics.decode(data, matching: state, query: query)
            result = Result(graphics)
            d3d12Result = D3D12Result(graphics)
            return nil
        }
    }

    // One bounded read per QMP turn. A protocol failure retires only this fd.
    func advance(readable: Bool, now: DispatchTime = .now()) -> Bool {
        guard result == nil else { return false }
        do {
            if let deadline, now >= deadline { throw POSIXError(.ETIMEDOUT) }
            guard readable else { return false }
            var bytes = [UInt8](repeating: 0, count: 4096)
            let n = read(fd, &bytes, bytes.count)
            if n < 0 && (errno == EAGAIN || errno == EINTR) { return false }
            guard n > 0 else { throw Client.Failure.unexpectedEOF }
            if deadline == nil { deadline = now + 8 }
            guard let data = try frame.append(Data(bytes.prefix(n))) else { return false }
            if let request = try accept(data) {
                let sent = request.withUnsafeBytes { write(fd, $0.baseAddress, $0.count) }
                guard sent == request.count else { throw POSIXError(.EIO) }
                deadline = now + 8
                return false
            }
        } catch {
            result = .unavailable
        }
        try? host.close()
        return true
    }
}
