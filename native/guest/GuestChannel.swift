import Darwin
import Foundation
import Virtualization

/// One named, private, bidirectional VirtIO port. The guest never receives
/// a host path. The read and write ends of the VZ attachment own distinct FDs.
final class GuestChannel {
    let name: String
    let device: FileHandle
    let host: FileHandle

    init(_ name: String) throws {
        self.name = name
        var pair: [Int32] = [-1, -1]
        guard socketpair(AF_UNIX, SOCK_STREAM, 0, &pair) == 0 else { throw Self.error() }
        device = FileHandle(fileDescriptor: pair[0], closeOnDealloc: true)
        host = FileHandle(fileDescriptor: pair[1], closeOnDealloc: true)
        for fd in pair {
            guard fcntl(fd, F_SETFD, FD_CLOEXEC) == 0 else { throw Self.error() }
        }
    }

    func attachment() throws -> VZFileHandleSerialPortAttachment {
        let fd = fcntl(device.fileDescriptor, F_DUPFD_CLOEXEC, 0)
        guard fd >= 0 else { throw Self.error() }
        return VZFileHandleSerialPortAttachment(
            fileHandleForReading: device, fileHandleForWriting: FileHandle(fileDescriptor: fd, closeOnDealloc: true))
    }

    func attach(_ console: VZVirtioConsoleDeviceConfiguration, at index: Int) throws {
        let port = VZVirtioConsolePortConfiguration()
        port.name = name
        port.attachment = try attachment()
        console.ports[index] = port
    }

    private static func error() -> POSIXError { POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO) }
}
