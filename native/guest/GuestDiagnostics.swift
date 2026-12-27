import Darwin
import Foundation

/// Exclusive access to a fresh local v1 agent stream, not QMP or CW_APPS_V1.
/// The caller owns the handles and discards them after this session.
@MainActor
final class GuestDiagnostics {
    enum WindowsPortError: LocalizedError {
        case unavailable
        var errorDescription: String? {
            "Windows Guest Tools unavailable. Check the signed ARM64 vioser driver, port access and --virtio-serial agent."
        }
    }

    private typealias Client = GuestCatalogClient
    private let reader: FileHandle
    private let writer: FileHandle
    private let timeoutMS: Int
    private let windowsVirtio: Bool
    private var listener: DispatchSourceRead?
    private var timeout: DispatchWorkItem?
    private var pending: CheckedContinuation<Data, Error>?
    private var frame = Client.Frame()
    private var started = false
    private var receivedBytes = false
    private var probed = false
    private var stopped = false
    private var baseline: Client.Status?
    private var report: GuestGraphics?

    convenience init(port: FileHandle) throws {
        try self.init(reading: port, writing: port)
    }

    convenience init(windowsVirtioPort port: FileHandle) throws {
        try GuestPort.requireLocalStream(port.fileDescriptor, anonymous: true)
        try self.init(reading: port, writing: port, windowsVirtio: true)
    }

    init(reading: FileHandle, writing: FileHandle, timeoutMS: Int = 8_000, windowsVirtio: Bool = false) throws {
        reader = reading
        writer = writing
        self.timeoutMS = min(8_000, max(1, timeoutMS))
        self.windowsVirtio = windowsVirtio
        for fd in Set([reading.fileDescriptor, writing.fileDescriptor]) {
            var info = stat()
            guard fstat(fd, &info) == 0 else { throw POSIXError(.EBADF) }
            switch info.st_mode & S_IFMT {
            case S_IFSOCK:
                try GuestPort.requireLocalStream(fd)
                try GuestPort.nonblocking(fd)
            case S_IFIFO:
                let flags = fcntl(fd, F_GETFL)
                guard flags >= 0, fcntl(fd, F_SETFL, flags | O_NONBLOCK) == 0,
                      fd != writing.fileDescriptor || fcntl(fd, F_SETNOSIGPIPE, 1) == 0
                else { throw POSIXError(.EIO) }
            default: throw POSIXError(.EINVAL)
            }
        }
    }

    /// Only hello and ordinary status. No app catalog or graphics work.
    func status() async throws -> GuestCatalogClient.Status {
        if let baseline { return baseline }
        guard !started else { throw Client.Failure.invalidState }
        started = true
        do {
            // Do not send a hello into a disconnected virtserialport. There
            // may be no signed driver, or the agent may not have started yet.
            if windowsVirtio {
                guard try await exchange(nil) == Data("CW_WINDOWS_V1".utf8) else {
                    throw WindowsPortError.unavailable
                }
            }
            try Client.checkHello(await exchange(Client.helloRequest), requireCatalog: false, statusOnly: windowsVirtio)
            let status = try Client.decodeStatus(await exchange(Client.statusRequest))
            if windowsVirtio && (status.os != .windows || status.arch != .arm64) {
                throw WindowsPortError.unavailable
            }
            baseline = status
            return status
        } catch is CancellationError {
            throw CancellationError()
        } catch {
            guard windowsVirtio else { throw error }
            // A silent port has not consumed or sent a single byte. Only in
            // that case may a later explicit status() wait for a late agent.
            if !receivedBytes && (error as? POSIXError)?.code == .ETIMEDOUT { started = false }
            throw WindowsPortError.unavailable
        }
    }

    /// Explicit Windows-only action, at most once per pipe. Never retry on
    /// errors or substitute a software device. The baseline survives failure.
    func graphics() async throws -> GuestGraphics? {
        guard let baseline else { throw Client.Failure.invalidState }
        guard baseline.os == .windows else { return nil }
        if let report { return report }
        guard !probed else { throw Client.Failure.invalidState }
        probed = true
        let request = Data((#"{"v":1,"id":4,"method":"status","diagnostics":"graphics"}"# + "\n").utf8)
        let result = try GuestGraphics.decode(await exchange(request), matching: baseline)
        report = result
        return result
    }

    func stop() {
        stopped = true
        complete(.failure(CancellationError()))
    }

    private func exchange(_ request: Data?) async throws -> Data {
        try Task.checkCancellation()
        guard !stopped, pending == nil else { throw Client.Failure.invalidState }
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                pending = continuation
                if let request {
                    let n = request.withUnsafeBytes { write(writer.fileDescriptor, $0.baseAddress, $0.count) }
                    guard n == request.count else { return complete(.failure(POSIXError(.EIO))) }
                }
                let source = DispatchSource.makeReadSource(fileDescriptor: reader.fileDescriptor, queue: .main)
                listener = source
                source.setEventHandler { [weak self] in self?.readable() }
                let deadline = DispatchWorkItem { [weak self] in self?.complete(.failure(POSIXError(.ETIMEDOUT))) }
                timeout = deadline
                DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(timeoutMS), execute: deadline)
                source.activate()
            }
        } onCancel: {
            Task { @MainActor in self.stop() }
        }
    }

    private func readable() {
        guard pending != nil else { return }
        var buffer = [UInt8](repeating: 0, count: 4096)
        let count = read(reader.fileDescriptor, &buffer, buffer.count)
        if count < 0 && (errno == EAGAIN || errno == EINTR) { return }
        guard count > 0 else { return complete(.failure(Client.Failure.unexpectedEOF)) }
        receivedBytes = true
        do {
            if let data = try frame.append(Data(buffer.prefix(count))) { complete(.success(data)) }
        } catch {
            complete(.failure(error))
        }
    }

    private func complete(_ result: Result<Data, Error>) {
        guard let continuation = pending else { return }
        pending = nil
        listener?.cancel()
        listener = nil
        timeout?.cancel()
        timeout = nil
        frame = Client.Frame()
        continuation.resume(with: result)
    }
}
