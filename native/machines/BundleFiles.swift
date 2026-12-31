import Darwin
import Foundation

struct WorkerError: LocalizedError {
    let errorDescription: String?

    init(_ message: String) {
        errorDescription = message
    }
}

// Keep the descriptors (including the flock) alive for as long as VZ uses the URLs.
final class BundleFile {
    let url: URL
    let handle: FileHandle
    private let directory: BundleFile?
    private let name: String
    private var parentFD: Int32 { directory?.handle.fileDescriptor ?? AT_FDCWD }

    init(selectedMedia handle: FileHandle, path: String) throws {
        directory = nil
        name = path
        url = URL(fileURLWithPath: path)
        self.handle = handle
        try check()
    }

    init(_ path: String, in directory: BundleFile? = nil, flags: Int32 = O_RDONLY) throws {
        self.directory = directory
        name = path
        if let directory {
            url = directory.url.appendingPathComponent(path, isDirectory: false)
        } else {
            guard path.hasPrefix("/"), !path.utf8.contains(0) else {
                throw WorkerError("Expected an absolute file path.")
            }
            url = URL(fileURLWithPath: path, isDirectory: flags & O_DIRECTORY != 0)
        }
        let base = directory?.handle.fileDescriptor ?? AT_FDCWD
        let fd = openat(base, path, flags | O_CLOEXEC | O_NONBLOCK | O_NOFOLLOW_ANY, 0o600)
        guard fd >= 0 else {
            throw WorkerError("Cannot open \(path): \(String(cString: strerror(errno))).")
        }
        handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        _ = try check()
    }

    @discardableResult
    func check() throws -> Int64 {
        var opened = stat()
        var named = stat()
        guard fstat(handle.fileDescriptor, &opened) == 0,
              fstatat(parentFD, name, &named, AT_SYMLINK_NOFOLLOW) == 0,
              opened.st_dev == named.st_dev, opened.st_ino == named.st_ino else {
            throw WorkerError("\(name) was removed or replaced.")
        }
        if opened.st_mode & S_IFMT == S_IFDIR && directory == nil && url.hasDirectoryPath {
            return 0
        }
        guard opened.st_mode & S_IFMT == S_IFREG, opened.st_nlink == 1 else {
            throw WorkerError("\(name) must be a regular file without links.")
        }
        return opened.st_size
    }

    func lock() throws {
        guard flock(handle.fileDescriptor, LOCK_EX | LOCK_NB) == 0 else {
            throw WorkerError(errno == EWOULDBLOCK ? "This machine is already in use." :
                "Cannot lock \(name): \(String(cString: strerror(errno))).")
        }
        try directory?.check()
        try check()
    }

    func inode() throws -> UInt64 {
        var info = stat()
        guard fstat(handle.fileDescriptor, &info) == 0 else {
            throw WorkerError("Cannot verify a virtual machine file.")
        }
        return info.st_ino
    }

    func read(limit: Int) throws -> Data {
        let size = try check()
        guard size > 0, size <= limit,
              let data = try handle.read(upToCount: Int(size)), data.count == size else {
            throw WorkerError("Invalid or incomplete \(name).")
        }
        return data
    }

    func checkInstaller() throws {
        let size = try check()
        if size >= 64 * 1024 && size % 512 == 0 {
            for sector in 16...20 {
                try handle.seek(toOffset: UInt64(sector * 2048 + 1))
                let signature = try handle.read(upToCount: 5)
                if signature == Data("CD001".utf8) || signature == Data("BEA01".utf8) { return }
            }
        }
        throw WorkerError("The installer is incomplete or not a sector-aligned ISO image.")
    }

    func requireAbsent(_ child: String) throws {
        var info = stat()
        guard fstatat(handle.fileDescriptor, child, &info, AT_SYMLINK_NOFOLLOW) == -1,
              errno == ENOENT else {
            throw WorkerError("Cannot create \(child) without overwriting an existing file.")
        }
    }

    func discardNewFile() {
        guard directory != nil, (try? check()) != nil else { return }
        unlinkat(parentFD, name, 0)
    }
}
