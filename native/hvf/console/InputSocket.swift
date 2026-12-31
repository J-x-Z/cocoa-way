import Darwin
import Dispatch
import Foundation

/// Single writer for ConsoleInputPipe. On successful init the caller gives
/// up the inherited endpoint; never close it or write to it elsewhere.
final class InputSocket {
    private var fd: Int32

    static func prepare(_ fd: Int32, variable: String) throws {
        let parent = getppid()
        var uid = uid_t(), gid = gid_t()
        guard fd > STDERR_FILENO, parent > 1,
              let value = getenv(variable), String(cString: value) == String(fd),
              getenv("CW_INPUT_FD") == nil, getenv("BRIDGEVM_INPUT_CONTROL") == nil,
              fcntl(fd, F_GETFD) == 0,
              Self.option(fd, SOL_SOCKET, SO_TYPE) == SOCK_STREAM,
              Self.unnamed(fd, peer: false), Self.unnamed(fd, peer: true),
              getpeereid(fd, &uid, &gid) == 0, uid == geteuid(),
              Self.launchPeer(fd, parent: parent), getppid() == parent
        else { throw POSIXError(.EINVAL) }

        let flags = fcntl(fd, F_GETFL)
        var yes: Int32 = 1
        guard flags >= 0, fcntl(fd, F_SETFD, FD_CLOEXEC) == 0,
              setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &yes, socklen_t(MemoryLayout<Int32>.size)) == 0,
              fcntl(fd, F_SETFL, flags | O_NONBLOCK) == 0
        else { throw Self.failure(errno) }
    }

    init(fd: Int32) throws {
        try Self.prepare(fd, variable: "CW_CONSOLE_FD")
        self.fd = fd
    }

    deinit {
        if fd >= 0 { _ = Darwin.close(fd) }
    }

    private static func option(_ fd: Int32, _ level: Int32, _ name: Int32) -> Int32? {
        var value: Int32 = 0
        var length = socklen_t(MemoryLayout<Int32>.size)
        guard getsockopt(fd, level, name, &value, &length) == 0,
              length == MemoryLayout<Int32>.size else { return nil }
        return value
    }

    private static func launchPeer(_ fd: Int32, parent: pid_t) -> Bool {
        // LOCAL_PEERPID can change from the socketpair creator to the VMM
        // when it first reads. Only a sibling of this console can take over.
        guard let peer = option(fd, SOL_LOCAL, LOCAL_PEERPID), peer > 1, peer != getpid()
        else { return false }
        if peer == parent { return true }
        var info = proc_bsdshortinfo()
        let size = Int32(MemoryLayout.size(ofValue: info))
        return proc_pidinfo(peer, PROC_PIDT_SHORTBSDINFO, 0, &info, size) == size &&
            info.pbsi_pid == peer && info.pbsi_ppid == parent && info.pbsi_uid == geteuid()
    }

    private static func unnamed(_ fd: Int32, peer: Bool) -> Bool {
        var address = sockaddr_storage()
        var length = socklen_t(MemoryLayout<sockaddr_storage>.size)
        let status = withUnsafeMutablePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                peer ? getpeername(fd, $0, &length) : getsockname(fd, $0, &length)
            }
        }
        guard status == 0, address.ss_family == AF_UNIX else { return false }
        // Darwin returns a padded sockaddr even for an anonymous socketpair.
        return withUnsafeBytes(of: address) { bytes in
            (2...bytes.count).contains(Int(length)) &&
                bytes.prefix(Int(length)).dropFirst(2).allSatisfy { $0 == 0 }
        }
    }

    private static func failure(_ code: Int32) -> POSIXError {
        POSIXError(POSIXErrorCode(rawValue: code) ?? .EIO)
    }

    func send(_ lines: [String]) throws {
        guard fd >= 0 else { throw POSIXError(.EPIPE) }
        guard (1...16).contains(lines.count), lines.allSatisfy({
            ($0.hasPrefix("KEY ") || $0.hasPrefix("POINTER ")) && $0.utf8.count <= 128 &&
                $0.utf8.allSatisfy { (32...126).contains($0) }
        }) else { throw POSIXError(.EINVAL) }

        let bytes = Array((lines.joined(separator: "\n") + "\n").utf8)
        do {
            try bytes.withUnsafeBytes { try writeAll($0) }
        } catch {
            // A prefix may already have reached the reader. End the stream
            // rather than retrying a key or appending to an incomplete frame.
            _ = shutdown(fd, SHUT_WR)
            _ = Darwin.close(fd)
            fd = -1
            throw error
        }
    }

    private func writeAll(_ bytes: UnsafeRawBufferPointer) throws {
        // One absolute deadline for the entire batch, including EINTR and short writes.
        let deadline = DispatchTime.now().uptimeNanoseconds + 250_000_000
        var offset = 0
        while offset < bytes.count {
            guard DispatchTime.now().uptimeNanoseconds < deadline else { throw POSIXError(.ETIMEDOUT) }
            let n = Darwin.send(fd, bytes.baseAddress!.advanced(by: offset), bytes.count - offset, 0)
            if n > 0 {
                offset += n
                continue
            }
            guard n < 0 else { throw POSIXError(.EPIPE) }
            let error = errno
            if error == EINTR { continue }
            guard error == EAGAIN || error == EWOULDBLOCK else { throw Self.failure(error) }

            let now = DispatchTime.now().uptimeNanoseconds
            guard now < deadline else { throw POSIXError(.ETIMEDOUT) }
            let milliseconds = Int32((deadline - now + 999_999) / 1_000_000)
            var event = pollfd(fd: fd, events: Int16(POLLOUT), revents: 0)
            let ready = poll(&event, 1, milliseconds)
            if ready < 0 {
                if errno == EINTR { continue }
                throw Self.failure(errno)
            }
            guard ready > 0 else { throw POSIXError(.ETIMEDOUT) }
            guard event.revents == POLLOUT else { throw POSIXError(.EPIPE) }
        }
    }
}
