import Darwin
import Foundation
import Virtualization

/// The parent needs user-facing names, never the guest's process/session handles.
enum GuestCatalogState: Equatable, Sendable {
    case waiting, failed
    case ready(arch: String, names: [String], truncated: Bool)

    var event: [String: Any] {
        switch self {
        case .waiting: return ["phase": "waiting"]
        case .failed: return ["phase": "failed"]
        case let .ready(arch, names, truncated):
            return ["phase": "ready", "arch": arch, "names": names, "truncated": truncated]
        }
    }
}

enum GuestPort {
    static let name = "org.cocoaway.guest.v1"

    static func channel() throws -> GuestChannel {
        let port = try GuestChannel(name)
        try nonblocking(port.host.fileDescriptor)
        return port
    }

    /// Called only for an explicit, non-installer Linux boot. The conventional
    /// console and the worker's stdin/stdout are not endpoints of this device.
    static func attach(to config: VZVirtualMachineConfiguration) throws -> FileHandle {
        guard config.consoleDevices.isEmpty else { throw POSIXError(.EBUSY) }
        let channel = try Self.channel()
        let device = VZVirtioConsoleDeviceConfiguration()
        try channel.attach(device, at: 0)
        config.consoleDevices = [device]
        return channel.host
    }

    static func nonblocking(_ fd: Int32) throws {
        let flags = fcntl(fd, F_GETFL)
        var yes: Int32 = 1
        guard flags >= 0, fcntl(fd, F_SETFL, flags | O_NONBLOCK) == 0,
              setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &yes, socklen_t(MemoryLayout.size(ofValue: yes))) == 0
        else { throw syscallError() }
    }

    static func requireLocalStream(_ fd: Int32, anonymous: Bool = false) throws {
        func checkAddress(peer: Bool) throws {
            var addr = sockaddr_storage()
            var length = socklen_t(MemoryLayout.size(ofValue: addr))
            let rc = withUnsafeMutablePointer(to: &addr) {
                $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                    peer ? getpeername(fd, $0, &length) : getsockname(fd, $0, &length)
                }
            }
            guard rc == 0, addr.ss_family == AF_UNIX else { throw POSIXError(.EINVAL) }
            // Darwin may return a padded sockaddr for an unnamed socketpair.
            if anonymous {
                let empty = withUnsafeBytes(of: addr) { bytes in
                    (2...bytes.count).contains(Int(length)) &&
                        bytes.prefix(Int(length)).dropFirst(2).allSatisfy { $0 == 0 }
                }
                guard empty else { throw POSIXError(.EINVAL) }
            }
        }
        try checkAddress(peer: true)
        if anonymous { try checkAddress(peer: false) }
        var kind: Int32 = 0
        var length = socklen_t(MemoryLayout.size(ofValue: kind))
        guard getsockopt(fd, SOL_SOCKET, SO_TYPE, &kind, &length) == 0, kind == SOCK_STREAM
        else { throw POSIXError(.EINVAL) }
    }

    private static func syscallError() -> POSIXError { POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO) }
}

/// One instance per opted-in boot. An absent agent produces no retries, writes
/// or timers. A partial exchange is bounded, and failure never stops the VM.
@MainActor
final class GuestPublication {
    private let file: FileHandle
    private let client = GuestCatalogClient()
    private var listener: DispatchSourceRead?
    private var timeout: DispatchWorkItem?
    private var marker = Data("CW_APPS_V1\n".utf8)
    private let completion: (GuestCatalogState) -> Void

    init(port: FileHandle, completion: @escaping (GuestCatalogState) -> Void) {
        file = port
        self.completion = completion
        let source = DispatchSource.makeReadSource(fileDescriptor: port.fileDescriptor, queue: .main)
        listener = source
        source.setEventHandler { [weak self] in self?.readable() }
        source.activate()
    }

    func stop() {
        listener?.cancel()
        listener = nil
        timeout?.cancel()
        timeout = nil
    }

    private func complete(_ state: GuestCatalogState) {
        guard listener != nil else { return }
        stop()
        completion(state)
    }

    private func readable() {
        guard listener != nil else { return }
        var buffer = [UInt8](repeating: 0, count: 4096)
        let count = read(file.fileDescriptor, &buffer, buffer.count)
        if count < 0 && (errno == EAGAIN || errno == EINTR) { return }
        guard count > 0 else { return complete(.failed) }
        if timeout == nil {
            let deadline = DispatchWorkItem { [weak self] in self?.complete(.failed) }
            timeout = deadline
            DispatchQueue.main.asyncAfter(deadline: .now() + 8, execute: deadline)
        }
        do {
            let bytes = Data(buffer.prefix(count))
            if !marker.isEmpty {
                guard marker.starts(with: bytes) else { return complete(.failed) }
                marker.removeFirst(count)
                if marker.isEmpty { try send(client.start()) }
                return
            }
            switch try client.receive(bytes) {
            case .needMore: break
            case .send(let line): try send(line)
            case .complete(let snapshot):
                try client.finish()
                guard snapshot.status.os == .linux else { return complete(.failed) }
                try send(Data("CW_APPS_OK\n".utf8))
                complete(.ready(arch: snapshot.status.arch.rawValue,
                                names: snapshot.apps.map(\.name), truncated: snapshot.truncated))
            }
        } catch {
            complete(.failed)
        }
    }

    // These four fixed control lines are tiny. A partial or blocked write means
    // the exchange failed; never block AppKit or retry a half-written request.
    private func send(_ bytes: Data) throws {
        let count = bytes.withUnsafeBytes { write(file.fileDescriptor, $0.baseAddress, $0.count) }
        guard count == bytes.count else { throw POSIXError(.EIO) }
    }
}
