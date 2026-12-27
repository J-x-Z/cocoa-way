import Foundation
import Darwin

enum G1PathError: Error { case unsafePath, unsafeFile, busy }

enum G1Paths {
    static let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent()

    static func contains(_ child: URL, in directory: URL) -> Bool {
        let base = directory.standardizedFileURL.pathComponents
        let parts = child.standardizedFileURL.pathComponents
        return parts.count > base.count && Array(parts.prefix(base.count)) == base
    }

    static func canonical(_ url: URL) throws -> URL {
        let normalized = url.standardizedFileURL
        guard normalized.path == normalized.resolvingSymlinksInPath().path else { throw G1PathError.unsafePath }
        return normalized
    }

    static func existing(_ url: URL, directory: Bool, privateMode: Bool = false) throws {
        var info = stat()
        guard lstat(url.path, &info) == 0,
              info.st_mode & S_IFMT == (directory ? S_IFDIR : S_IFREG),
              info.st_uid == getuid(), info.st_mode & 0o022 == 0,
              directory || info.st_nlink == 1,
              !privateMode || info.st_mode & 0o777 == (directory ? 0o700 : 0o600) else {
            throw G1PathError.unsafeFile
        }
    }

    static func validate(root supplied: URL, image: URL, receipt: URL) throws {
        guard try canonical(supplied).path == root.path,
              try canonical(image).path == root.appendingPathComponent(".build/root.ext4").path,
              contains(try canonical(receipt), in: root.appendingPathComponent("evidence")),
              receipt.deletingLastPathComponent().path == root.appendingPathComponent("evidence").path else {
            throw G1PathError.unsafePath
        }
        for folder in [root, root.appendingPathComponent(".build"), root.appendingPathComponent("evidence")] {
            try existing(folder, directory: true)
        }
        // A direct invocation of the host must pass the same worktree gate as the launcher.
        let policy = root.deletingLastPathComponent().appendingPathComponent("G2/Paths.py")
        try existing(try canonical(policy), directory: false)
        let check = Process()
        check.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        check.arguments = ["python3", "-I", "-B", "-S", policy.path, root.path]
        check.standardOutput = FileHandle.nullDevice
        try check.run()
        check.waitUntilExit()
        guard check.terminationStatus == 0 else { throw G1PathError.unsafePath }
        try existing(image, directory: false)
        try existing(receipt, directory: true, privateMode: true)
        guard try FileManager.default.contentsOfDirectory(atPath: receipt.path).isEmpty else {
            throw G1PathError.unsafeFile
        }
    }

    static func lock() throws -> Int32 {
        let path = root.appendingPathComponent(".build/vm.lock")
        var old = stat()
        if lstat(path.path, &old) == 0 { try existing(path, directory: false, privateMode: true) }
        else if errno != ENOENT { throw G1PathError.unsafeFile }
        let fd = open(path.path, O_CREAT | O_RDWR | O_NOFOLLOW | O_CLOEXEC, 0o600)
        guard fd >= 0 else { throw G1PathError.unsafeFile }
        var info = stat()
        guard fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG,
              info.st_uid == getuid(), info.st_nlink == 1, info.st_mode & 0o777 == 0o600,
              flock(fd, LOCK_EX | LOCK_NB) == 0 else {
            close(fd); throw G1PathError.busy
        }
        return fd
    }

    static func write(_ bytes: Data, to url: URL, in directory: URL) throws {
        guard url.deletingLastPathComponent().path == directory.path,
              contains(url, in: directory), try canonical(url).path == url.path else { throw G1PathError.unsafePath }
        var info = stat()
        if lstat(url.path, &info) == 0 { try existing(url, directory: false) }
        else if errno != ENOENT { throw G1PathError.unsafeFile }
        try bytes.write(to: url, options: .atomic)
        guard chmod(url.path, 0o600) == 0 else { throw G1PathError.unsafeFile }
    }
}
