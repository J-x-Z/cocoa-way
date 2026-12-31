import Darwin
import Foundation

enum WindowsMedia {
    // Retain the inspected descriptor and its version through QEMU admission.
    struct RawInstaller {
        private let file: BundleFile
        private let initial: stat

        fileprivate init(_ file: BundleFile, size: Int64) throws {
            self.file = file
            var info = stat()
            let fd = file.handle.fileDescriptor
            guard fstat(fd, &info) == 0, info.st_size == size, fcntl(fd, F_GETFL) & O_ACCMODE == O_RDONLY,
                  ((256 << 20)...(Int64(32) << 30)).contains(size), size % 512 == 0 else {
                throw WorkerError("Expected a read-only, sector-aligned Windows setup disk of 256 MiB to 32 GiB.")
            }
            initial = info
            try check()
        }

        func check(excluding disk: BundleFile? = nil) throws {
            var info = stat()
            guard try file.check() == initial.st_size, fstat(file.handle.fileDescriptor, &info) == 0,
                  info.st_dev == initial.st_dev, info.st_ino == initial.st_ino, info.st_size == initial.st_size,
                  info.st_mtimespec.tv_sec == initial.st_mtimespec.tv_sec,
                  info.st_mtimespec.tv_nsec == initial.st_mtimespec.tv_nsec,
                  info.st_ctimespec.tv_sec == initial.st_ctimespec.tv_sec,
                  info.st_ctimespec.tv_nsec == initial.st_ctimespec.tv_nsec else {
                throw WorkerError("The setup disk changed during inspection.")
            }
            if let disk {
                guard fstat(disk.handle.fileDescriptor, &info) == 0,
                      info.st_dev != initial.st_dev || info.st_ino != initial.st_ino else {
                    throw WorkerError("The installer must be separate from the writable system disk.")
                }
            }
        }
    }

    @discardableResult
    static func rejectMismatch(_ file: BundleFile, expected: String) throws -> RawInstaller? {
        let (observed, raw) = try inspect(file)
        if let observed, observed != expected {
            throw WorkerError("The installer boots \(observed), but this machine requires \(expected) media.")
        }
        return raw
    }

    // Report only a single, observed boot architecture. This is not a Windows
    // authenticity check, nor proof that the installer can successfully boot.
    static func architecture(_ file: BundleFile) throws -> String? {
        try inspect(file).0
    }

    fileprivate static func inspect(_ file: BundleFile) throws -> (String?, RawInstaller?) {
        let size = try file.check()
        let disc = Disc(file: file, size: Int(size))
        if file.url.path.lowercased().hasSuffix(".raw") {
            let raw = try RawInstaller(file, size: size)
            do {
                let machine = try disc.setupDisk()
                try raw.check()
                return (machine, raw)
            } catch is MediaIssue {
                throw WorkerError("Expected a single MBR FAT32 Windows setup partition with one matching ARM64 or x64 EFI loader.")
            }
        }
        var machines = Set<String>()
        do {
            machines = try disc.architectures()
        } catch is MediaIssue {
            // Truncated, unsupported or over-budget media is not a mismatch.
        }
        guard try file.check() == size else {
            throw WorkerError("The installer changed during inspection.")
        }
        return (machines.count == 1 ? machines.first : nil, nil)
    }
}

private typealias Bytes = [UInt8]
private enum MediaIssue: Error { case invalid, limit }
private let block = 2048
private let directoryLimit = 256 * 1024
private let headerLimit = 64 * 1024

// All on-disc offsets used below are at most 32-bit block numbers scaled
// by a checked sector size, in 64-bit Int on both supported platforms.
private extension Array where Element == UInt8 {
    func le16(_ i: Int) -> Int { Int(self[i]) | Int(self[i + 1]) << 8 }
    func le32(_ i: Int) -> Int { le16(i) | le16(i + 2) << 16 }
    func be16(_ i: Int) -> Int { Int(self[i]) << 8 | Int(self[i + 1]) }
    func be32(_ i: Int) -> Int { be16(i) << 16 | be16(i + 2) }

    func both16(_ i: Int) throws -> Int {
        guard le16(i) == be16(i + 2) else { throw MediaIssue.invalid }
        return le16(i)
    }

    func both32(_ i: Int) throws -> Int {
        guard le32(i) == be32(i + 4) else { throw MediaIssue.invalid }
        return le32(i)
    }

    func ascii(_ range: Range<Int>) -> String {
        String(decoding: self[range].map { (97...122).contains($0) ? $0 - 32 : $0 }, as: UTF8.self)
    }

    // PE/COFF: MZ stub, PE signature, executable image, PE32+ optional
    // header, EFI application subsystem and space for the section table.
    func efiMachine(fileSize: Int) -> String? {
        guard count >= 64, le16(0) == 0x5a4d else { return nil }
        let pe = le32(60)
        guard pe >= 64, pe + 24 + 112 <= count, le32(pe) == 0x4550,
              le16(pe + 22) & 2 != 0, le16(pe + 24) == 0x20b,
              le16(pe + 24 + 68) == 10 else { return nil }
        let optional = le16(pe + 20)
        let sections = le16(pe + 6)
        guard optional >= 112, (1...96).contains(sections),
              pe + 24 + optional + 40 * sections <= fileSize else { return nil }
        switch le16(pe + 4) {
        case 0xaa64: return "arm64"
        case 0x8664: return "x86_64"
        default: return nil
        }
    }
}

// Names locate the removable-media loaders, never infer their machine type.
private func bootMachines<Node>(root: Node, strict: Bool = false, child: (Node, String, Bool) throws -> Node?,
                                probe: (Node) throws -> String?) throws -> Set<String> {
    guard let efi = try child(root, "EFI", true),
          let boot = try child(efi, "BOOT", true) else { return [] }
    var machines = Set<String>()
    for (name, expected) in [("BOOTAA64.EFI", "arm64"), ("BOOTX64.EFI", "x86_64")] {
        guard let file = try child(boot, name, false) else { continue }
        let machine = try probe(file)
        if strict && (machine != expected || !machines.isEmpty) { throw MediaIssue.invalid }
        if let machine { machines.insert(machine) }
    }
    return machines
}

private final class Disc {
    let file: BundleFile
    let size: Int
    private var remaining = 8 * 1024 * 1024
    private var reads = 4096

    init(file: BundleFile, size: Int) {
        self.file = file
        self.size = size
    }

    func read(_ offset: Int, _ length: Int) throws -> Bytes {
        guard offset >= 0, length > 0, length <= size - offset else { throw MediaIssue.invalid }
        guard length <= 1024 * 1024, length <= remaining else { throw MediaIssue.limit }
        remaining -= length
        var bytes = Bytes(repeating: 0, count: length)
        try bytes.withUnsafeMutableBytes { buffer in
            var done = 0
            while done < length {
                guard reads > 0 else { throw MediaIssue.limit }
                reads -= 1
                let n = pread(file.handle.fileDescriptor, buffer.baseAddress!.advanced(by: done),
                              length - done, off_t(offset + done))
                if n < 0 {
                    if errno == EINTR { continue }
                    throw WorkerError("Cannot inspect the installer: \(String(cString: strerror(errno))).")
                }
                guard n > 0 else { throw MediaIssue.invalid }
                done += n
            }
        }
        return bytes
    }

    func setupDisk() throws -> String {
        // setup_disk.py leaves the bootstrap and pre-partition gap empty.
        // Exclude overlapping volume headers, GPT and ISO/UDF hybrid media.
        let start = 2048 * 512
        let mbr = try read(0, start)
        guard mbr[..<440].allSatisfy({ $0 == 0 }), mbr.le16(444) == 0,
              mbr.le16(510) == 0xaa55, mbr[446] == 0x80, mbr[450] == 0x0c,
              mbr.le32(454) == 2048, mbr.le32(458) * 512 == size - start,
              mbr[462..<510].allSatisfy({ $0 == 0 }), mbr[512...].allSatisfy({ $0 == 0 }),
              try !read(size - 512, 8).elementsEqual("EFI PART".utf8) else { throw MediaIssue.invalid }
        let fat = try FAT(disc: self, start: start, length: size - start, setupDisk: true)
        guard let machine = try fat.machines().first else { throw MediaIssue.invalid }
        return machine
    }

    func architectures() throws -> Set<String> {
        guard size >= 17 * block else { return [] }
        var machines = Set<String>()
        var primary: Bytes?
        var catalog: Int?
        var ended = false
        var extended = false
        var udf = false
        // ECMA-119 volume descriptors and ECMA-167 recognition sequence.
        for lba in 16..<min(48, size / block) {
            let descriptor = try read(lba * block, block)
            guard descriptor[6] == 1 else { break }
            let id = descriptor.ascii(1..<6)
            if id == "CD001", !ended, !extended {
                switch descriptor[0] {
                case 1: primary = descriptor
                case 0 where descriptor[7..<30].elementsEqual("EL TORITO SPECIFICATION".utf8)
                    && descriptor[30..<39].allSatisfy({ $0 == 0 || $0 == 32 }):
                    guard catalog == nil else { throw MediaIssue.invalid }
                    catalog = descriptor.le32(71)
                case 255: ended = true
                default: break
                }
            } else if id == "BEA01" {
                extended = true
            } else if extended && (id == "NSR02" || id == "NSR03") {
                udf = true
            } else {
                break
            }
        }
        // A bridge disc can have a stub ISO tree and a separate UDF tree.
        // Isolate unsupported layouts, but never keep a partial budget-limited result.
        if let catalog {
            do { machines.formUnion(try elTorito(catalog)) } catch MediaIssue.invalid {}
        }
        if let primary {
            do { machines.formUnion(try iso9660(primary)) } catch MediaIssue.invalid {}
        }
        if udf {
            do { machines.formUnion(try udfMachines()) } catch MediaIssue.invalid {}
        }
        return machines
    }

    // El Torito 1.0, validation/default and section entries; UEFI 13.3.2.1.
    private func elTorito(_ lba: Int) throws -> Set<String> {
        guard lba > 16 else { throw MediaIssue.invalid }
        let entries = try read(lba * block, block)
        let sum = stride(from: 0, to: 32, by: 2).reduce(0) { $0 + entries.le16($1) }
        guard entries[0] == 1, entries.le16(30) == 0xaa55, sum & 0xffff == 0 else {
            throw MediaIssue.invalid
        }
        var machines = Set<String>()
        func bootEntry(_ i: Int, platform: UInt8) throws {
            guard platform == 0xef, entries[i] == 0x88, entries[i + 1] & 0x0f == 0 else { return }
            let start = entries.le32(i + 8) * block
            let count = entries.le16(i + 6)
            let length = count <= 1 ? size - start : count * 512
            guard start > 16 * block, length >= 512, length <= size - start else {
                throw MediaIssue.invalid
            }
            let fat = try FAT(disc: self, start: start, length: length)
            machines.formUnion(try fat.machines())
        }
        try bootEntry(32, platform: entries[1])
        var i = 64
        while i < entries.count, entries[i] == 0x90 || entries[i] == 0x91 {
            let last = entries[i] == 0x91
            let platform = entries[i + 1]
            let count = entries.le16(i + 2)
            i += 32
            guard count > 0, i + count * 32 <= entries.count else { throw MediaIssue.invalid }
            for _ in 0..<count {
                try bootEntry(i, platform: platform)
                i += 32
            }
            if last { break }
            // 0x90 promises another section. Do not report just the first
            // architecture when a catalog is truncated or exceeds our window.
            guard i < entries.count, entries[i] == 0x90 || entries[i] == 0x91 else {
                throw MediaIssue.invalid
            }
        }
        return machines
    }

    private func iso9660(_ primary: Bytes) throws -> Set<String> {
        struct Extent { let start: Int; let length: Int }
        let volume = primary.le32(80) * block
        guard primary.le16(128) == block, volume <= size, primary[156] >= 34 else {
            throw MediaIssue.invalid
        }
        func extent(_ bytes: Bytes, _ i: Int, directory: Bool) throws -> Extent {
            let start = (bytes.le32(i + 2) + Int(bytes[i + 1])) * block
            let length = bytes.le32(i + 10)
            guard bytes[i + 25] & 0x86 == (directory ? 2 : 0), bytes.le16(i + 26) == 0,
                  length > 0, length <= volume - start else { throw MediaIssue.invalid }
            return Extent(start: start, length: length)
        }
        func child(_ parent: Extent, _ name: String, _ directory: Bool) throws -> Extent? {
            guard parent.length <= directoryLimit else { throw MediaIssue.invalid }
            let data = try read(parent.start, parent.length)
            var i = 0
            while i < data.count {
                let length = Int(data[i])
                if length == 0 { i += block - i % block; continue }
                guard length >= 34, length <= block - i % block, i + length <= data.count,
                      33 + Int(data[i + 32]) <= length else { throw MediaIssue.invalid }
                let id = data.ascii(i + 33..<i + 33 + Int(data[i + 32]))
                if id == name || id == name + ";1" {
                    return try extent(data, i, directory: directory)
                }
                i += length
            }
            return nil
        }
        return try bootMachines(root: extent(primary, 156, directory: true), child: child) { file in
            try read(file.start, min(file.length, headerLimit)).efiMachine(fileSize: file.length)
        }
    }
}

// The sole file grant is a descriptor inherited from the chooser. The argument
// carries only its number and the version observed before queueing the request.
struct SelectedMedia {
    enum Mode: Sendable {
        case dataISO, windowsDiagnosticsISO, installerOnce

        var isDataISO: Bool { self == .dataISO || self == .windowsDiagnosticsISO }
    }

    struct Grant: Sendable {
        let mode: Mode
        let token: String

        // Only the dedicated HVF verb authorizes both the ISO and the port.
        // Validate before opening VM files can reuse a lost fd.
        static func parse(_ args: [String]) throws -> Grant? {
            let mode: Mode
            switch args.first {
            case "--run-data-iso-v1": mode = .dataISO
            case "--run-windows-diagnostics-iso-v1":
                guard args.count == 5, args[3] == "--windows-hvf" else {
                    throw WorkerError("Windows Guest Tools with a data ISO require an ARM64 disk boot.")
                }
                mode = .windowsDiagnosticsISO
            case "--run-installer-once-v1": mode = .installerOnce
            default: return nil
            }
            guard args.count == 4 || (args.count == 5 &&
                ["--linux-rosetta", "--windows-hvf", "--windows-tcg"].contains(args[3])),
                  let token = args.last else { throw WorkerError("Invalid one-time media boot mode.") }
            _ = try SelectedMedia.descriptor(token, mode: mode)
            return Grant(mode: mode, token: token)
        }
    }

    static let invalid = WorkerError("Choose a local, unlinked image suitable for the selected boot mode.")
    static let changed = WorkerError("The selected image changed. Choose it again.")
    let file: BundleFile
    let mode: Mode
    let rawInstaller: WindowsMedia.RawInstaller?
    private let stamp: String

    static func version(_ fd: Int32, mode: Mode = .dataISO) throws -> String {
        var info = stat()
        var volume = statfs()
        let flags = fcntl(fd, F_GETFL)
        guard fd >= 3, flags >= 0, flags & O_ACCMODE == O_RDONLY,
              fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG, info.st_nlink == 1,
              info.st_flags & UInt32(SF_DATALESS) == 0,
              fstatfs(fd, &volume) == 0, volume.f_flags & UInt32(MNT_LOCAL) != 0,
              (65536...(Int64(mode.isDataISO ? 8 : 32) << 30)).contains(info.st_size),
              info.st_size % (mode.isDataISO ? 2048 : 512) == 0 else {
            throw invalid
        }
        return "\(fd):\(UInt32(bitPattern: info.st_dev)):\(info.st_ino):\(info.st_size):" +
            "\(info.st_mtimespec.tv_sec):\(info.st_mtimespec.tv_nsec):" +
            "\(info.st_ctimespec.tv_sec):\(info.st_ctimespec.tv_nsec)"
    }

    static func descriptor(_ token: String, mode: Mode = .dataISO) throws -> Int32 {
        guard token.utf8.count <= 192, let number = token.split(separator: ":").first,
              let fd = Int32(number), fd >= 3 else {
            throw Self.invalid
        }
        guard try version(fd, mode: mode) == token, fcntl(fd, F_SETFD, FD_CLOEXEC) == 0 else { throw Self.changed }
        return fd
    }

    init(grant: Grant, excluding disk: BundleFile, installer: String?, arch: String, windows: Bool) throws {
        mode = grant.mode
        let fd = try Self.descriptor(grant.token, mode: grant.mode)
        let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        var bytes = [CChar](repeating: 0, count: Int(MAXPATHLEN))
        guard grant.mode != .windowsDiagnosticsISO || (windows && arch == "arm64"),
              bytes.withUnsafeMutableBufferPointer({ fcntl(fd, F_GETPATH, $0.baseAddress!) }) == 0,
              let path = bytes.withUnsafeBufferPointer({ String(validatingCString: $0.baseAddress!) }),
              path.hasPrefix("/"), path != installer || grant.mode == .installerOnce,
              path.lowercased().hasSuffix(".iso") ||
                (grant.mode == .installerOnce && windows && path.lowercased().hasSuffix(".raw")) else {
            throw Self.invalid
        }
        let selected = try BundleFile(selectedMedia: handle, path: path)
        var system = stat(), media = stat()
        guard fstat(disk.handle.fileDescriptor, &system) == 0, fstat(fd, &media) == 0,
              system.st_dev != media.st_dev || system.st_ino != media.st_ino,
              flock(fd, LOCK_SH | LOCK_NB) == 0 else { throw Self.invalid }
        let values = try selected.url.resourceValues(forKeys: [.isAliasFileKey, .isUbiquitousItemKey])
        guard values.isAliasFile == false, values.isUbiquitousItem != true else { throw Self.invalid }
        file = selected
        stamp = grant.token
        try Self.check(selected, stamp: grant.token, mode: grant.mode)
        switch grant.mode {
        case .dataISO, .windowsDiagnosticsISO:
            rawInstaller = nil
            try checkLayout()
        case .installerOnce:
            if path.lowercased().hasSuffix(".iso") {
                guard try selected.check() % 2048 == 0 else { throw Self.invalid }
                try selected.checkInstaller()
            }
            // The ordinary installer check rejects a known mismatch. A replacement
            // must positively identify the target EFI loader, not just an ISO marker.
            let (observed, raw) = try WindowsMedia.inspect(selected)
            guard observed == arch else {
                throw WorkerError("Choose a bootable installer with a matching EFI loader for this guest.")
            }
            try raw?.check(excluding: disk)
            rawInstaller = raw
        }
        try check()
    }

    func check() throws {
        try Self.check(file, stamp: stamp, mode: mode)
    }

    private static func check(_ file: BundleFile, stamp: String, mode: Mode) throws {
        // VZ takes a URL. Check every component again, and bind the name to the
        // same open file and version on both sides of attachment/configuration.
        let named = open(file.url.path, O_RDONLY | O_CLOEXEC | O_NONBLOCK | O_NOFOLLOW_ANY | O_NOCTTY)
        guard named >= 0 else { throw Self.changed }
        defer { close(named) }
        var info = stat(), other = stat()
        let fd = file.handle.fileDescriptor
        guard fstat(named, &other) == 0, fstat(fd, &info) == 0,
              info.st_dev == other.st_dev, info.st_ino == other.st_ino,
              try Self.version(fd, mode: mode) == stamp else { throw Self.changed }
    }
}

// Unlike installer architecture detection, data media must positively match
// a plain, non-bootable ISO 9660 layout. Both backends use the same pread budget.
private extension SelectedMedia {
    func checkLayout() throws {
        do {
            try Disc(file: file, size: Int(file.check())).dataLayout()
        } catch {
            throw WorkerError("Use a complete, non-bootable ISO 9660 data image, not an installer or hybrid disk.")
        }
    }
}

private extension Disc {
    func dataLayout() throws {
        // No boot sector, partition map, El Torito catalog or UDF bridge.
        guard try read(0, 16 * block).allSatisfy({ $0 == 0 }),
              try !read(size - 512, 8).elementsEqual("EFI PART".utf8) else { throw MediaIssue.invalid }
        var volumes: [Bytes] = []
        for lba in 16...18 {
            let d = try read(lba * block, block)
            guard d[1..<6].elementsEqual("CD001".utf8), d[6] == 1 else { throw MediaIssue.invalid }
            switch (lba, d[0]) {
            case (16, 1) where d[7] == 0: volumes.append(d)
            case (17, 2) where d[88] == 37 && d[89] == 47 && [64, 67, 69].contains(d[90]):
                volumes.append(d) // Joliet
            case (17...18, 255):
                let blocks = try volumes[0].both32(80)
                let padding = size - blocks * block
                guard (0...150 * block).contains(padding) else { throw MediaIssue.invalid }
                if padding > 0 {
                    guard try read(blocks * block, padding).allSatisfy({ $0 == 0 }) else { throw MediaIssue.invalid }
                }
                for sector in (lba + 1)..<min(32, size / block) {
                    let id = try read(sector * block + 1, 5).ascii(0..<5)
                    if ["BEA01", "NSR02", "NSR03", "CD001"].contains(id) { throw MediaIssue.invalid }
                }
                for volume in volumes {
                    try dataTree(volume, first: lba + 1, blocks: blocks)
                }
                return
            default: throw MediaIssue.invalid
            }
        }
        throw MediaIssue.invalid
    }

    func dataTree(_ v: Bytes, first: Int, blocks: Int) throws {
        guard try v.both32(80) == blocks, try v.both16(120) == 1, try v.both16(124) == 1,
              try v.both16(128) == block, v[881] == 1, v[156] == 34,
              v[188] == 1, v[189] == 0 else { throw MediaIssue.invalid }
        let length = try v.both32(132)
        guard (10...directoryLimit).contains(length) else { throw MediaIssue.invalid }
        func table(_ lba: Int) throws -> Bytes {
            guard lba >= first, length <= (blocks - lba) * block else { throw MediaIssue.invalid }
            return try read(lba * block, length)
        }
        let little = try table(v.le32(140)), big = try table(v.be32(148))
        if v.le32(144) != 0, try table(v.le32(144)) != little { throw MediaIssue.invalid }
        if v.be32(152) != 0, try table(v.be32(152)) != big { throw MediaIssue.invalid }
        var paths = [Int: (parent: Int, name: ArraySlice<UInt8>)]()
        var order = [Int]()
        var pos = 0
        while pos < length {
            let n = Int(little[pos])
            let next = pos + 8 + n + n % 2
            guard n > 0, next <= length, little[pos + 1] == 0, big[pos + 1] == 0,
                  little[pos] == big[pos], little[pos + 8..<next] == big[pos + 8..<next],
                  order.count < 4096 else { throw MediaIssue.invalid }
            let sector = little.le32(pos + 2), parent = little.le16(pos + 6)
            guard sector == big.be32(pos + 2), parent == big.be16(pos + 6),
                  sector >= first, sector < blocks, paths[sector] == nil,
                  parent >= 1, parent <= max(1, order.count) else { throw MediaIssue.invalid }
            if pos == 0 && (n != 1 || little[8] != 0) { throw MediaIssue.invalid }
            order.append(sector)
            paths[sector] = (order[parent - 1], little[pos + 8..<pos + 8 + n])
            pos = next
        }

        struct Directory: Equatable { let sector: Int; let bytes: Int }
        func extent(_ bytes: Bytes, _ i: Int) throws -> Directory {
            let sector = try bytes.both32(i + 2), count = try bytes.both32(i + 10)
            guard bytes[i + 1] == 0, bytes[i + 25] & 0xfc == 0, bytes.le16(i + 26) == 0,
                  try bytes.both16(i + 28) == 1, sector <= blocks, sector >= first || count == 0,
                  count <= (blocks - sector) * block else { throw MediaIssue.invalid }
            return Directory(sector: sector, bytes: count)
        }
        let root = try extent(v, 156)
        guard root.sector == order.first, v[181] & 2 != 0 else { throw MediaIssue.invalid }
        var pending = [(root, root)]
        var seen = Set([root.sector])
        while let (dir, parent) = pending.popLast() {
            guard (block...directoryLimit).contains(dir.bytes), dir.bytes % block == 0 else {
                throw MediaIssue.invalid
            }
            let bytes = try read(dir.sector * block, dir.bytes)
            var i = 0, records = 0
            while i < bytes.count {
                let n = Int(bytes[i])
                if n == 0 {
                    let next = i + block - i % block
                    guard records >= 2, bytes[i..<next].allSatisfy({ $0 == 0 }) else { throw MediaIssue.invalid }
                    i = next
                    continue
                }
                guard n >= 34, n % 2 == 0, n <= block - i % block, i + n <= bytes.count,
                      bytes[i + 32] > 0, 33 + Int(bytes[i + 32]) <= n else { throw MediaIssue.invalid }
                let child = try extent(bytes, i)
                let isDir = bytes[i + 25] & 2 != 0
                if records < 2 {
                    guard isDir, bytes[i + 32] == 1, Int(bytes[i + 33]) == records,
                          child == (records == 0 ? dir : parent) else { throw MediaIssue.invalid }
                } else if isDir {
                    let name = i + 33..<i + 33 + Int(bytes[i + 32])
                    guard let path = paths[child.sector], path.parent == dir.sector, path.name == bytes[name],
                          !(dir == root && ["EFI", "\0E\0F\0I"].contains(bytes.ascii(name))),
                          seen.insert(child.sector).inserted else {
                        throw MediaIssue.invalid
                    }
                    pending.append((child, dir))
                }
                records += 1
                i += n
            }
            guard records >= 2 else { throw MediaIssue.invalid }
        }
        guard seen.count == paths.count else { throw MediaIssue.invalid }
    }
}

// ECMA-167 parts 3 and 4: the common read-only UDF layout with one physical
// partition, short/long single extents or data embedded in the file entry.
private extension Disc {
    func udfMachines() throws -> Set<String> {
        func descriptor(_ lba: Int, base: Int = 0) throws -> Bytes {
            let data = try read((base + lba) * block, block)
            try data.checkTag(at: 0, length: block, location: lba)
            return data
        }
        let anchor = try descriptor(256)
        let start = anchor.le32(20)
        let length = anchor.le32(16)
        guard anchor.le16(0) == 2, length % block == 0, (1...64).contains(length / block),
              start * block + length <= size else { throw MediaIssue.invalid }
        var partition: Bytes?
        var logical: Bytes?
        for i in 0..<(length / block) {
            let data = try descriptor(start + i)
            if data.le16(0) == 8 { break }
            if data.le16(0) == 5 { partition = data }
            if data.le16(0) == 6 { logical = data }
        }
        guard let pd = partition, let lv = logical, lv.le32(212) == block,
              lv[217..<236].elementsEqual("*OSTA UDF Compliant".utf8),
              lv.le32(264) == 6, lv.le32(268) == 1, lv[440] == 1, lv[441] == 6,
              lv.le16(444) == pd.le16(22) else { throw MediaIssue.invalid }
        let base = pd.le32(188)
        let blocks = pd.le32(192)
        guard (base + blocks) * block <= size else { throw MediaIssue.invalid }

        func referencedBlock(_ data: Bytes, _ i: Int) throws -> Int {
            let lba = data.le32(i + 4)
            guard data.le32(i) == block, data.le16(i + 8) == 0, lba < blocks else {
                throw MediaIssue.invalid
            }
            return lba
        }
        let fs = try descriptor(referencedBlock(lv, 248), base: base)
        guard fs.le16(0) == 256 else { throw MediaIssue.invalid }
        struct FileData { let position: Int; let size: Int }
        func contents(_ lba: Int, directory: Bool) throws -> FileData {
            let data = try descriptor(lba, base: base)
            let type = data.le16(0)
            let size = data.le32(56)
            guard type == 261 || type == 266, data[27] == (directory ? 4 : 5),
                  size > 0, data.le32(60) == 0 else { throw MediaIssue.invalid }
            let fixed = type == 261 ? 176 : 216
            let offset = fixed + data.le32(fixed - 8)
            let count = data.le32(fixed - 4)
            let kind = data.le16(34) & 7
            guard offset + count <= block else { throw MediaIssue.invalid }
            if kind == 3, size <= count {
                return FileData(position: lba * block + offset, size: size)
            }
            guard (kind == 0 && count == 8) || (kind == 1 && count == 16 && data.le16(offset + 8) == 0),
                  data.le32(offset) < 1 << 30, size <= data.le32(offset) else { throw MediaIssue.invalid }
            let position = data.le32(offset + 4) * block
            guard position + data.le32(offset) <= blocks * block else { throw MediaIssue.invalid }
            return FileData(position: position, size: size)
        }
        func child(_ lba: Int, _ name: String, _ directory: Bool) throws -> Int? {
            let parent = try contents(lba, directory: true)
            guard parent.size <= directoryLimit else { throw MediaIssue.invalid }
            let data = try read(base * block + parent.position, parent.size)
            var i = 0
            while i < data.count {
                guard i + 38 <= data.count, data.le16(i) == 257 else { throw MediaIssue.invalid }
                let first = i + 38 + data.le16(i + 36)
                let end = first + Int(data[i + 19])
                let next = (end + 3) & ~3
                guard next <= data.count else { throw MediaIssue.invalid }
                try data.checkTag(at: i, length: next - i, location: (parent.position + i) / block)
                if first < end, data[i + 18] & 0x0e == (directory ? 2 : 0) {
                    // OSTA compressed Unicode, only the ASCII boot path is relevant.
                    let bytes = data[(first + 1)..<end]
                    let id: String?
                    switch data[first] {
                    case 8: id = String(bytes: bytes, encoding: .ascii)
                    case 16: id = String(bytes: bytes, encoding: .utf16BigEndian)
                    default: id = nil
                    }
                    if id?.uppercased() == name { return try referencedBlock(data, i + 20) }
                }
                i = next
            }
            return nil
        }
        return try bootMachines(root: referencedBlock(fs, 400), child: child) { lba in
            let file = try contents(lba, directory: false)
            return try read(base * block + file.position, min(file.size, headerLimit)).efiMachine(fileSize: file.size)
        }
    }
}

private extension Array where Element == UInt8 {
    func checkTag(at i: Int, length: Int, location: Int) throws {
        let sum = self[i..<i + 16].reduce(UInt8(0), &+) &- self[i + 4]
        let count = le16(i + 10)
        guard (2...3).contains(le16(i + 2)), sum == self[i + 4],
              le32(i + 12) == location, count <= length - 16 else { throw MediaIssue.invalid }
        var crc: UInt16 = 0
        for byte in self[i + 16..<i + 16 + count] {
            crc ^= UInt16(byte) << 8
            for _ in 0..<8 { crc = (crc << 1) ^ (crc & 0x8000 != 0 ? 0x1021 : 0) }
        }
        guard crc == le16(i + 8) else { throw MediaIssue.invalid }
    }
}

// Both the El Torito no-emulation image and the setup disk partition are FAT volumes.
private struct FAT {
    let disc: Disc
    let setupDisk: Bool
    let nextCluster: (Int) throws -> Int
    let bits: Int
    let clusters: Int
    let clusterBytes: Int
    let dataStart: Int
    let fixedRoot: Bytes?
    let rootCluster: Int

    init(disc: Disc, start: Int, length: Int, setupDisk: Bool = false) throws {
        self.disc = disc
        self.setupDisk = setupDisk
        let bpb = try disc.read(start, 512)
        let sector = bpb.le16(11)
        let unit = Int(bpb[13])
        let reserved = bpb.le16(14)
        let copies = Int(bpb[16])
        let rootBytes = bpb.le16(17) * 32
        let sectors = bpb.le16(19) == 0 ? bpb.le32(32) : bpb.le16(19)
        let fatSectors = bpb.le16(22) == 0 ? bpb.le32(36) : bpb.le16(22)
        guard bpb.le16(510) == 0xaa55, [512, 1024, 2048, 4096].contains(sector),
              unit.nonzeroBitCount == 1, unit * sector <= 65536, reserved > 0,
              (1...2).contains(copies), sectors * sector <= length else { throw MediaIssue.invalid }
        let root = reserved + copies * fatSectors
        let data = root + (rootBytes + sector - 1) / sector
        clusters = (sectors - data) / unit
        bits = clusters < 4085 ? 12 : (clusters < 65525 ? 16 : 32)
        let tableBytes = ((clusters + 2) * bits + 7) / 8
        guard clusters > 0, tableBytes <= fatSectors * sector, setupDisk || tableBytes <= 1024 * 1024,
              rootBytes <= directoryLimit else { throw MediaIssue.invalid }
        if setupDisk {
            guard bits == 32, sector == 512, unit == 8, copies == 2, bpb.le16(19) == 0,
                  bpb.le32(28) * sector == start, sectors * sector == length,
                  bpb.le32(40) == 0, bpb[82..<90].elementsEqual("FAT32   ".utf8) else {
                throw MediaIssue.invalid
            }
        }
        var active = 0
        if bits == 32 {
            guard rootBytes == 0, bpb.le16(22) == 0 else { throw MediaIssue.invalid }
            if bpb[40] & 0x80 != 0 { active = Int(bpb[40] & 15) }
            guard active < copies else { throw MediaIssue.invalid }
            rootCluster = bpb.le32(44)
            fixedRoot = nil
        } else {
            guard rootBytes > 0, bpb.le16(22) != 0 else { throw MediaIssue.invalid }
            rootCluster = 0
            fixedRoot = try disc.read(start + root * sector, rootBytes)
        }
        let tableStart = start + (reserved + active * fatSectors) * sector
        if setupDisk {
            // The lab FATs can be tens of MiB. Compare only the mirrored pages
            // touched by the boot path, charged to the same Disc read budget.
            var base = -1
            var page = Bytes()
            nextCluster = { cluster in
                let index = cluster * 4
                let offset = index & ~4095
                if offset != base {
                    let count = min(4096, tableBytes - offset)
                    page = try disc.read(tableStart + offset, count)
                    guard try page == disc.read(tableStart + fatSectors * sector + offset, count) else {
                        throw MediaIssue.invalid
                    }
                    base = offset
                }
                return page.le32(index - base) & 0x0fffffff
            }
        } else {
            let table = try disc.read(tableStart, tableBytes)
            nextCluster = { [bits] cluster in
                let index = cluster * bits / 8
                switch bits {
                case 12: return (table.le16(index) >> ((cluster & 1) * 4)) & 0xfff
                case 16: return table.le16(index)
                default: return table.le32(index) & 0x0fffffff
                }
            }
        }
        clusterBytes = unit * sector
        dataStart = start + data * sector
    }

    // Follow even fragmented files, validating the chain through EOF but
    // fetching only the header prefix. A cyclic chain cannot reach a valid EOF.
    private func contents(_ first: Int, size: Int?) throws -> Bytes {
        let limit = size ?? directoryLimit
        guard limit > 0, limit <= 32 * 1024 * 1024 else { throw MediaIssue.invalid }
        var bytes = Bytes()
        var cluster = first
        var length = 0
        while length < limit {
            guard (2..<(clusters + 2)).contains(cluster) else { throw MediaIssue.invalid }
            let count = min(clusterBytes, (size == nil ? limit : min(limit, headerLimit)) - bytes.count)
            if count > 0 {
                bytes += try disc.read(dataStart + (cluster - 2) * clusterBytes, count)
            }
            length += clusterBytes
            cluster = try nextCluster(cluster)
            let end = bits == 32 ? 0x0ffffff8 : (1 << bits) - 8
            if cluster >= end {
                guard size == nil || length >= limit else { throw MediaIssue.invalid }
                return bytes
            }
            guard cluster < end - 8 else { throw MediaIssue.invalid }
        }
        throw MediaIssue.invalid
    }

    func machines() throws -> Set<String> {
        struct Entry { let cluster: Int; let size: Int }
        func child(_ parent: Entry, _ name: String, _ directory: Bool) throws -> Entry? {
            let data: Bytes
            if parent.cluster == 0, let fixedRoot { data = fixedRoot }
            else { data = try contents(parent.cluster, size: nil) }
            let parts = name.split(separator: ".")
            let shortName = String(parts[0]).padding(toLength: 8, withPad: " ", startingAt: 0)
                + (parts.count == 2 ? String(parts[1]) : "   ")
            var found: Entry?
            for i in stride(from: 0, to: data.count, by: 32) {
                if data[i] == 0 { break }
                let flags = data[i + 11]
                if data[i] == 0xe5 || flags & 0x08 != 0 { continue }
                let matches = data.ascii(i..<i + 11) == shortName
                let previous = i - 32
                if setupDisk, previous >= 0, data[previous + 11] == 0x0f, data[previous] != 0xe5 {
                    // Every boot-path component fits one VFAT slot. A long
                    // name must neither hide nor redirect a matching 8.3 name.
                    let units = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30]
                        .map { UInt16(data.le16(previous + $0)) }.prefix { $0 != 0 }
                    let longMatches = data[previous] == 0x41 && String(decoding: units, as: UTF16.self).uppercased() == name
                    guard longMatches == matches else { throw MediaIssue.invalid }
                }
                guard matches else { continue }
                if (flags & 0x10 != 0) != directory {
                    if setupDisk { throw MediaIssue.invalid }
                    continue
                }
                let high = bits == 32 ? data.le16(i + 20) << 16 : 0
                let cluster = high | data.le16(i + 26)
                guard cluster >= 2, found == nil else { throw MediaIssue.invalid }
                found = Entry(cluster: cluster, size: data.le32(i + 28))
                if !setupDisk { return found }
            }
            return found
        }
        return try bootMachines(root: Entry(cluster: rootCluster, size: 0), strict: setupDisk, child: child) { file in
            try contents(file.cluster, size: file.size).efiMachine(fileSize: file.size)
        }
    }
}
