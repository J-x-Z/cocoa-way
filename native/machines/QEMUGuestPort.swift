import Darwin
import Foundation

/// The worker receives only the device end of a dedicated socketpair. The
/// caller retains the other end for GuestDiagnostics outside the QMP loop.
final class QEMUGuestPort {
    private let device: FileHandle
    private var used = false

    init(device: FileHandle) throws {
        let fd = device.fileDescriptor
        guard fd > STDERR_FILENO else { throw POSIXError(.EINVAL) }
        try GuestPort.requireLocalStream(fd, anonymous: true)
        guard fcntl(fd, F_SETFD, FD_CLOEXEC) == 0 else { throw POSIXError(.EBADF) }
        self.device = device
    }

    func close() { try? device.close() }

    func attach(to actions: inout posix_spawn_file_actions_t?, arm: Bool, diskBoot: Bool,
                headless: Bool) throws -> [String] {
        guard arm, diskBoot, !headless, !used else { throw POSIXError(.ENOTSUP) }
        let fd = device.fileDescriptor
        guard fd > STDERR_FILENO else { throw POSIXError(.EBADF) }
        try GuestPort.requireLocalStream(fd, anonymous: true)
        let rc = posix_spawn_file_actions_addinherit_np(&actions, fd)
        guard rc == 0 else { throw POSIXError(POSIXErrorCode(rawValue: rc) ?? .EIO) }
        used = true
        // This is a connected chardev FD, not a block fdset or a listening socket.
        return ["-chardev", "socket,id=cwguest,fd=\(fd),server=off",
                "-device", "virtio-serial-pci,id=cwserial",
                "-device", "virtserialport,bus=cwserial.0,chardev=cwguest,name=\(GuestPort.name)"]
    }
}
