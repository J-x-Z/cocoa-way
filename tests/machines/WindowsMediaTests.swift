import Darwin
import Foundation

private let sector = 2048
private let catalog = 20 * sector
private let image = 24 * sector
private let arm = 0xaa64
private let x64 = 0x8664

private extension Data {
    mutating func put(_ offset: Int, _ value: Int, _ bytes: Int = 2) {
        for i in 0..<bytes { self[offset + i] = UInt8(truncatingIfNeeded: value >> (8 * i)) }
    }

    mutating func text(_ offset: Int, _ string: String) {
        replaceSubrange(offset..<offset + string.utf8.count, with: string.utf8)
    }

    mutating func descriptor(_ lba: Int, _ type: UInt8, _ id: String = "CD001") {
        self[lba * sector] = type
        text(lba * sector + 1, id)
        self[lba * sector + 6] = 1
    }

    mutating func loader(_ start: Int, machine: Int, secondCluster: Int? = nil) {
        text(start, "MZ")
        put(start + 60, secondCluster == nil ? 128 : 512, 4)
        let pe = secondCluster ?? start + 128
        text(pe, "PE")
        put(pe + 4, machine)
        put(pe + 6, 1)
        put(pe + 20, 240)
        put(pe + 22, 0x22)
        put(pe + 24, 0x20b)
        put(pe + 24 + 68, 10)
        text(pe + 24 + 240, ".text")
    }

    mutating func tag(_ i: Int, _ id: Int, _ location: Int) {
        put(i, id)
        put(i + 2, 2)
        put(i + 12, location, 4)
        self[i + 4] = self[i..<i + 16].reduce(UInt8(0), &+)
    }
}

// Small, deterministic on-disc structures, not bootable Windows images.
private func dataDisc() -> Data {
    var iso = Data(count: 32 * sector)
    func big(_ i: Int, _ value: Int, _ width: Int) {
        for j in 0..<width { iso[i + width - 1 - j] = UInt8(truncatingIfNeeded: value >> (8 * j)) }
    }
    func both(_ i: Int, _ value: Int, _ width: Int = 2) {
        iso.put(i, value, width)
        big(i + width, value, width)
    }
    let p = 16 * sector, root = 20 * sector
    iso.descriptor(16, 1)
    iso.descriptor(17, 255)
    both(p + 80, 32, 4)
    both(p + 120, 1)
    both(p + 124, 1)
    both(p + 128, sector)
    both(p + 132, 10, 4)
    iso.put(p + 140, 18, 4)
    big(p + 148, 19, 4)
    iso[p + 881] = 1
    iso[18 * sector] = 1
    iso.put(18 * sector + 2, 20, 4)
    iso.put(18 * sector + 6, 1)
    iso[19 * sector] = 1
    big(19 * sector + 2, 20, 4)
    big(19 * sector + 6, 1, 2)
    for i in [p + 156, root, root + 34] {
        iso[i] = 34
        both(i + 2, 20, 4)
        both(i + 10, sector, 4)
        iso[i + 25] = 2
        both(i + 28, 1)
        iso[i + 32] = 1
    }
    iso[root + 67] = 1
    let file = root + 68
    iso[file] = 40
    both(file + 2, 21, 4)
    both(file + 10, 3, 4)
    both(file + 28, 1)
    iso[file + 32] = 7
    iso.text(file + 33, "A.BIN;1")
    iso.text(21 * sector, "ABC")
    return iso
}

private func torito(_ machine: Int, section: Bool = false, bits: Int = 12) -> Data {
    let sectors = bits == 12 ? 64 : (bits == 16 ? 5000 : 66080)
    var data = Data(count: image + sectors * 512)
    data.descriptor(16, 1)
    data.descriptor(17, 0)
    data.descriptor(18, 255)
    data.text(17 * sector + 7, "EL TORITO SPECIFICATION")
    data.put(17 * sector + 71, catalog / sector, 4)
    let platform = section ? 0 : 0xef
    data.put(catalog, 1 + (platform << 8))
    data.put(catalog + 28, -(1 + (platform << 8) + 0xaa55))
    data.put(catalog + 30, 0xaa55)
    if section {
        data[catalog + 32] = 0x88
        data.put(catalog + 40, 21, 4)
        data[catalog + 64] = 0x91
        data[catalog + 65] = 0xef
        data.put(catalog + 66, 1)
    }
    let entry = catalog + (section ? 96 : 32)
    data[entry] = 0x88
    data.put(entry + 6, sectors > 65535 ? 0 : sectors)
    data.put(entry + 8, image / sector, 4)

    let reserved = bits == 32 ? 32 : 1
    let fatSectors = bits == 12 ? 1 : (bits == 16 ? 20 : 520)
    data.put(image + 11, 512)
    data[image + 13] = 1
    data.put(image + 14, reserved)
    data[image + 16] = 1
    data[image + 21] = 0xf8
    if bits == 32 {
        data.put(image + 32, sectors, 4)
        data.put(image + 36, fatSectors, 4)
        data.put(image + 44, 7, 4)
    } else {
        data.put(image + 17, 16)
        data.put(image + 19, sectors)
        data.put(image + 22, fatSectors)
    }
    data.put(image + 510, 0xaa55)
    let fat = image + reserved * 512
    let fixedRoot = fat + fatSectors * 512
    let first = fixedRoot + (bits == 32 ? 0 : 512)
    let root = bits == 32 ? first + 5 * 512 : fixedRoot
    // Cluster 4 -> 6, not the adjacent cluster containing a decoy.
    let end = (1 << bits) - 1
    for (n, value) in [end - 7, end, end, end, 6, end, end, end].enumerated() {
        let offset = fat + n * bits / 8
        if bits == 12 && n % 2 == 1 {
            data.put(offset, (value << 4) | Int(data[offset]))
        } else {
            data.put(offset, value, bits == 32 ? 4 : 2)
        }
    }
    data.text(root, "EFI        ")
    data[root + 11] = 0x10
    data.put(root + 26, 2)
    data.text(first, "BOOT       ")
    data[first + 11] = 0x10
    data.put(first + 26, 3)
    let file = first + 512
    data.text(file, machine == arm ? "BOOTAA64EFI" : "BOOTX64 EFI")
    data[file + 11] = 0x20
    data.put(file + 26, 4)
    data.put(file + 28, 1024, 4)
    data.loader(first + 1024, machine: machine == arm ? x64 : arm, secondCluster: first + 1536)
    data.loader(first + 1024, machine: machine, secondCluster: first + 2048)
    return data
}

private func isoTree(_ machine: Int, both: Bool = false) -> Data {
    var data = Data(count: 32 * sector)
    data.descriptor(16, 1)
    data.descriptor(17, 255)
    let primary = 16 * sector
    data.put(primary + 80, 32, 4)
    data[primary + 87] = 32
    data.put(primary + 128, sector)
    data[primary + 130] = 8
    func record(_ i: Int, _ name: String, _ lba: Int, directory: Bool) {
        data[i] = UInt8((34 + name.utf8.count) & ~1)
        data.put(i + 2, lba, 4)
        data[i + 9] = UInt8(lba)
        data.put(i + 10, sector, 4)
        data[i + 16] = 8
        data[i + 25] = directory ? 2 : 0
        data[i + 32] = UInt8(name.utf8.count)
        data.text(i + 33, name)
    }
    record(primary + 156, "\0", 20, directory: true)
    record(20 * sector, "EFI", 21, directory: true)
    record(21 * sector, "BOOT", 22, directory: true)
    record(22 * sector, "BOOTAA64.EFI;1", 23, directory: false)
    data.loader(23 * sector, machine: machine)
    if both {
        record(22 * sector + 48, "BOOTX64.EFI;1", 24, directory: false)
        data.loader(24 * sector, machine: x64)
    }
    return data
}

private func udfTree() -> Data {
    let base = 272
    var data = Data(count: (base + 16) * sector)
    data.descriptor(16, 0, "BEA01")
    data.descriptor(17, 0, "NSR02")
    data.descriptor(18, 0, "TEA01")
    // ECMA-167 CRC-ITU-T for the following 496-byte anchor payload.
    data.put(256 * sector + 8, 0x2086)
    data.put(256 * sector + 10, 496)
    data.tag(256 * sector, 2, 256)
    data.put(256 * sector + 16, 3 * sector, 4)
    data.put(256 * sector + 20, 257, 4)
    data.tag(257 * sector, 5, 257)
    data.put(257 * sector + 188, base, 4)
    data.put(257 * sector + 192, 16, 4)
    let lv = 258 * sector
    data.tag(lv, 6, 258)
    data.put(lv + 212, sector, 4)
    data.text(lv + 217, "*OSTA UDF Compliant")
    data.put(lv + 248, sector, 4)
    data.put(lv + 264, 6, 4)
    data.put(lv + 268, 1, 4)
    data[lv + 440] = 1
    data[lv + 441] = 6
    data.put(lv + 442, 1)
    data.tag(259 * sector, 8, 259)
    data.tag(base * sector, 256, 0)
    data.put(base * sector + 400, sector, 4)
    data.put(base * sector + 404, 1, 4)
    for n in 1...4 {
        let entry = (base + n) * sector
        let content = (base + n + 4) * sector
        let size: Int
        if n < 4 {
            let name = ["efi", "boot", "bootx64.efi"][n - 1]
            let encoded = name.data(using: n == 3 ? .utf16BigEndian : .ascii)!
            size = (39 + encoded.count + 3) & ~3
            data.tag(content, 257, n + 4)
            data[content + 18] = n == 3 ? 0 : 2
            data[content + 19] = UInt8(encoded.count + 1)
            data.put(content + 20, sector, 4)
            data.put(content + 24, n + 1, 4)
            data[content + 38] = n == 3 ? 16 : 8
            data.replaceSubrange(content + 39..<content + 39 + encoded.count, with: encoded)
        } else {
            size = 1024
            data.loader(content, machine: x64)
        }
        let fixed = n == 4 ? 216 : 176
        data.tag(entry, n == 4 ? 266 : 261, n)
        data[entry + 27] = n == 4 ? 5 : 4
        data.put(entry + 34, n == 4 ? 1 : 0)
        data.put(entry + 56, size, 4)
        data.put(entry + fixed - 4, n == 4 ? 16 : 8, 4)
        data.put(entry + fixed, size, 4)
        data.put(entry + fixed + 4, n + 4, 4)
    }
    return data
}

@main
enum WindowsMediaTests {
    static func main() {
        do {
            let args = CommandLine.arguments
            if args.count == 3, args[1] == "--inspect" {
                let path = URL(fileURLWithPath: args[2], isDirectory: false).path
                let file = try BundleFile(path)
                print(try WindowsMedia.architecture(file) ?? "unknown")
            } else if args.count == 1 || (args.count == 2 && args[1] == "--selected-media") {
                try fixtures(selectionOnly: args.count == 2)
            } else {
                throw WorkerError("Usage: WindowsMediaTests [--inspect PATH | --selected-media]")
            }
        } catch {
            FileHandle.standardError.write(Data((error.localizedDescription + "\n").utf8))
            exit(1)
        }
    }

    #if WINDOWS_MEDIA_QEMU_TESTS
    // Opt-in with installed profiles. Construct only the argument vector, never a QEMUChild.
    private static func checkArguments(_ arch: String, installer: URL) throws {
        let profile = try QEMUProfile(arch: arch)
        let folder = installer.deletingLastPathComponent().appendingPathComponent(arch)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
        let id = String(repeating: "a", count: 32)
        var uuid = UUID().uuid
        try withUnsafeBytes(of: &uuid) { try Data($0).write(to: folder.appendingPathComponent("MachineID.bin")) }
        for (name, size) in [("Disk.raw", Int64(1 << 30)), ("EFI.bin", try profile.template.check())] {
            let file = try BundleFile(folder.appendingPathComponent(name).path, flags: O_RDWR | O_CREAT | O_EXCL)
            try file.handle.truncate(atOffset: UInt64(size))
        }
        let iso = folder.appendingPathComponent("test.iso")
        try torito(arch == "arm64" ? arm : x64).write(to: iso)
        for (url, media) in [(installer, "disk"), (iso, "cdrom")] {
            let spec: [String: Any] = ["version": 1, "id": id, "arch": arch, "provider": profile.provider,
                                       "name": "Test", "cpus": 1, "memory_mib": 512,
                                       "disk_gib": 1, "installer": url.path]
            try JSONSerialization.data(withJSONObject: spec).write(to: folder.appendingPathComponent("machine.json"))
            let machine = try QEMUMachine(bundle: folder.path, id: id, profile: profile, prepare: false, installer: true)
            let args = machine.arguments(headless: true)
            guard machine.attachments.count == 4, machine.attachments[3].count == 1,
                  let file = machine.attachments[3].first, file.url.path == url.path,
                  fcntl(file.handle.fileDescriptor, F_GETFL) & O_ACCMODE == O_RDONLY,
                  args.contains("fd=\(file.handle.fileDescriptor),set=3"),
                  args.contains("if=none,id=install,media=\(media),file=/dev/fdset/3,format=raw,readonly=on"),
                  args.contains("usb-storage,drive=install,bootindex=1"), !args.joined().contains(url.path) else {
                throw WorkerError("Wrong \(arch) \(media) installer arguments.")
            }
        }
        print("WindowsMedia: passed \(arch) USB disk and CD-ROM argument checks (no launch).")
    }
    #endif

    private static func rawFixtures(in folder: URL, disk: BundleFile) throws -> Int {
        let url = folder.appendingPathComponent("Windows,snapshot=on.RAW")
        let writer = try BundleFile(url.path, flags: O_RDWR | O_CREAT | O_EXCL)
        let start = 2048 * 512
        let fat = start + 32 * 512
        let size = 2 << 30
        var count = 0
        func write(_ offset: Int, _ data: Data) throws {
            try writer.handle.seek(toOffset: UInt64(offset))
            try writer.handle.write(contentsOf: data)
        }
        func put(_ offset: Int, _ value: Int, _ bytes: Int = 1) throws {
            var data = Data(count: bytes)
            data.put(0, value, bytes)
            try write(offset, data)
        }

        // Sparse MBR + mirrored FAT32. The loader starts in the final cluster
        // (beyond the old 1 MiB FAT limit) and continues in cluster 5.
        func make(_ machine: Int, bytes: Int = size) throws -> (mirror: Int, root: Int, loader: Int) {
            try writer.handle.truncate(atOffset: 0)
            try writer.handle.truncate(atOffset: UInt64(bytes))
            let sectors = (bytes - start) / 512
            let fatSectors = (sectors / 8 + 127) / 128
            let mirror = fat + fatSectors * 512
            let root = mirror + fatSectors * 512
            let last = (bytes - root) / 4096 + 1
            let loader = root + (last - 2) * 4096
            var mbr = Data(count: 512)
            mbr[446] = 0x80
            mbr[450] = 0x0c
            mbr.put(454, 2048, 4)
            mbr.put(458, sectors, 4)
            mbr.put(510, 0xaa55)
            try write(0, mbr)
            var bpb = Data(count: 512)
            bpb.put(11, 512)
            bpb[13] = 8
            bpb.put(14, 32)
            bpb[16] = 2
            bpb[21] = 0xf8
            bpb.put(28, 2048, 4)
            bpb.put(32, sectors, 4)
            bpb.put(36, fatSectors, 4)
            bpb.put(44, 2, 4)
            bpb.text(82, "FAT32   ")
            bpb.put(510, 0xaa55)
            try write(start, bpb)
            for table in [fat, mirror] {
                var page = Data(count: 24)
                for i in 0...5 { page.put(i * 4, i == 0 ? 0x0ffffff8 : 0x0fffffff, 4) }
                try write(table, page)
                try put(table + last * 4, 5, 4)
            }
            var tree = Data(count: 4 * 4096)
            tree.text(0, "EFI        ")
            tree[11] = 0x10
            tree.put(26, 3)
            tree.text(4096, "BOOT       ")
            tree[4096 + 11] = 0x10
            tree.put(4096 + 26, 4)
            tree.text(8192, machine == arm ? "BOOTAA64EFI" : "BOOTX64 EFI")
            tree[8192 + 11] = 0x20
            tree.put(8192 + 20, last >> 16)
            tree.put(8192 + 26, last)
            tree.put(8192 + 28, 8192, 4)
            var pe = Data(count: 8192)
            pe.loader(0, machine: machine, secondCluster: 4096)
            pe.put(60, 4096, 4)
            tree.replaceSubrange(12288..<16384, with: pe.suffix(4096))
            try write(root, tree)
            try write(loader, pe.prefix(4096))
            return (mirror, root, loader)
        }

        func rejects(_ name: String, _ action: () throws -> Void) throws {
            do { try action() } catch is WorkerError { count += 1; return }
            throw WorkerError("Unexpectedly accepted raw \(name).")
        }
        func invalid(_ name: String) throws {
            try rejects(name) { _ = try WindowsMedia.architecture(BundleFile(url.path)) }
        }
        for (machine, expected, other, bytes) in [(arm, "arm64", "x86_64", size),
                                                   (x64, "x86_64", "arm64", 32 << 30)] {
            _ = try make(machine, bytes: bytes)
            #if WINDOWS_MEDIA_QEMU_TESTS
            try checkArguments(expected, installer: url)
            #endif
            let file = try BundleFile(url.path)
            try file.handle.seek(toOffset: 37)
            guard try WindowsMedia.architecture(file) == expected,
                  let raw = try WindowsMedia.rejectMismatch(file, expected: expected),
                  try file.handle.offset() == 37 else { throw WorkerError("Invalid raw \(expected) probe.") }
            count += 1
            func select(windows: Bool) throws -> SelectedMedia {
                let token = try SelectedMedia.version(dup(file.handle.fileDescriptor), mode: .installerOnce)
                return try SelectedMedia(grant: .init(mode: .installerOnce, token: token),
                                         excluding: disk, installer: nil, arch: expected, windows: windows)
            }
            try rejects("Linux raw installer") { _ = try select(windows: false) }
            let once = try select(windows: true)
            guard once.rawInstaller != nil else { throw WorkerError("Missing one-time setup disk.") }
            try rejects("wrong profile \(other)") { try WindowsMedia.rejectMismatch(file, expected: other) }
            try rejects("system disk alias") { try raw.check(excluding: writer) }
            try rejects("writable descriptor") { _ = try WindowsMedia.architecture(writer) }
            try put(440, 1)
            try rejects("same-size modification") { try raw.check() }
            try rejects("one-time setup disk changed") { try once.check() }
            try writer.handle.truncate(atOffset: UInt64(bytes - 512))
            try rejects("size change") { try raw.check() }
            try invalid("truncated partition")
        }
        for bytes in [(256 << 20) - 512, (32 << 30) + 512] {
            _ = try make(arm, bytes: bytes)
            try invalid("out-of-range size \(bytes)")
        }
        let layout = try make(arm)
        let boot = layout.root + 8192
        let pe = layout.root + 12288
        let corruptions: [(String, Int, Int, Int)] = [
            ("overlapping BPB", 11, 512, 2), ("MBR trailer", 510, 0, 2),
            ("not bootable", 446, 0, 1), ("wrong type", 450, 0x0b, 1),
            ("wrong start", 454, 2049, 4), ("short extent", 458, 1234, 4),
            ("second partition", 466, 0xee, 1), ("unused entry residue", 509, 1, 1),
            ("sector size", start + 11, 4096, 2), ("cluster size", start + 13, 4, 1),
            ("single FAT", start + 16, 1, 1), ("hidden sectors", start + 28, 0, 4),
            ("wrong volume size", start + 32, 2000000, 4), ("short FAT", start + 36, 1, 4),
            ("active FAT override", start + 40, 0x81, 1), ("FAT label", start + 82, 0, 1),
            ("boot trailer", start + 510, 0, 2), ("mirror disagreement", layout.mirror + 8, 0, 4),
            ("missing loader", boot, 0xe5, 1), ("short chain", boot + 28, 12288, 4),
            ("invalid loader", layout.loader, 0, 1), ("unsupported PE", pe + 4, 0x14c, 2),
            ("x64 PE under AA64 name", pe + 4, x64, 2), ("non-EFI subsystem", pe + 24 + 68, 3, 2)
        ]
        for (name, offset, value, width) in corruptions {
            _ = try make(arm)
            try put(offset, value, width)
            try invalid(name)
        }
        for (offset, text) in [(512, "EFI PART"), (size - 512, "EFI PART"),
                               (32769, "CD001"), (40961, "BEA01"), (boot, "BOOTX64 EFI")] {
            _ = try make(arm)
            try write(offset, Data(text.utf8))
            try invalid("\(text) at \(offset)")
        }
        _ = try make(arm)
        var extra = Data(count: 32)
        extra.text(0, "BOOTAA64EFI")
        extra[11] = 0x20
        extra.put(26, 6)
        extra.put(28, 1024, 4)
        try write(boot + 32, extra)
        try invalid("duplicate loader")
        extra.text(0, "BOOTX64 EFI")
        try write(boot + 32, extra)
        try invalid("unreadable second loader")
        for table in [fat, layout.mirror] { try put(table + 24, 0x0fffffff, 4) }
        var second = Data(count: 1024)
        second.loader(0, machine: x64)
        try write(layout.root + 16384, second)
        try invalid("both boot architectures")
        extra.text(0, "LOADER~1EFI")
        var long = Data(repeating: 0xff, count: 32)
        long[0] = 0x41
        long[11] = 0x0f
        long[12] = 0
        long[13] = extra.prefix(11).reduce(UInt8(0)) { (($0 >> 1) | ($0 << 7)) &+ $1 }
        long.put(26, 0)
        for (offset, unit) in zip([1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28], "bootx64.efi\0".utf16) {
            long.put(offset, Int(unit))
        }
        try write(boot + 32, long)
        try write(boot + 64, extra)
        try invalid("second architecture under a VFAT alias")
        _ = try make(arm)
        try writer.handle.truncate(atOffset: UInt64(size - 1))
        try invalid("unaligned length")
        _ = try make(arm)
        let original = try BundleFile(url.path)
        try FileManager.default.moveItem(at: url, to: folder.appendingPathComponent("original.raw"))
        try Data().write(to: url)
        try rejects("replaced binding") { _ = try WindowsMedia.architecture(original) }
        return count
    }

    private static func fixtures(selectionOnly: Bool) throws {
        let fm = FileManager.default
        let folder = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent()
            .appendingPathComponent("fixtures-" + UUID().uuidString)
        try fm.createDirectory(at: folder, withIntermediateDirectories: false)
        defer { try? fm.removeItem(at: folder) }
        let url = folder.appendingPathComponent("Windows11_arm64_x64.iso")
        let diskURL = folder.appendingPathComponent("system.raw")
        try Data(count: sector).write(to: diskURL)
        let disk = try BundleFile(diskURL.path, flags: O_RDWR)
        func mount(_ data: Data, sameDisk: Bool = false, sameInstaller: Bool = false,
                   mode: SelectedMedia.Mode = .dataISO, arch: String = "arm64",
                   windows: Bool = false) throws -> SelectedMedia {
            try data.write(to: url)
            let source = try BundleFile(url.path)
            let fd = dup(source.handle.fileDescriptor)
            guard fd >= 3 else { throw WorkerError("Missing test descriptor.") }
            let token = try SelectedMedia.version(fd, mode: mode)
            let verb: String
            switch mode {
            case .dataISO: verb = "--run-data-iso-v1"
            case .windowsDiagnosticsISO: verb = "--run-windows-diagnostics-iso-v1"
            case .installerOnce: verb = "--run-installer-once-v1"
            }
            let options = windows ? [arch == "arm64" ? "--windows-hvf" : "--windows-tcg"] : []
            guard let grant = try SelectedMedia.Grant.parse([verb, "bundle", "id"] + options + [token]),
                  grant.mode == mode else { throw WorkerError("Missing media grant.") }
            return try SelectedMedia(grant: grant, excluding: sameDisk ? source : disk,
                                     installer: sameInstaller ? url.path : nil, arch: arch, windows: windows)
        }
        func reject(_ name: String, _ test: () throws -> Void) throws {
            do { try test() } catch is WorkerError { return }
            throw WorkerError("Unexpectedly accepted media: \(name)")
        }
        let plain = dataDisc()
        try reject("same system disk") { _ = try mount(plain, sameDisk: true) }
        try reject("configured installer") { _ = try mount(plain, sameInstaller: true) }
        do {
            let attached = try mount(plain)
            try attached.check()
            let fd = attached.file.handle.fileDescriptor
            let stale = try SelectedMedia.version(fd)
            guard fcntl(fd, F_GETFD) & FD_CLOEXEC != 0 else { throw WorkerError("Inheritable ISO descriptor.") }
            let writer = try BundleFile(url.path, flags: O_RDWR)
            try reject("writable descriptor") { _ = try SelectedMedia.version(writer.handle.fileDescriptor) }
            try writer.handle.truncate(atOffset: 4096)
            try reject("length changed") { try attached.check() }
            try reject("stale grant") { _ = try SelectedMedia.descriptor(stale) }
        }
        for (offset, byte) in [(510, 85), (16 * sector + 87, 33), (17 * sector, 0),
                               (18 * sector + 2, 22), (20 * sector, 33), (20 * sector + 70, 33)] {
            var malformed = plain
            malformed[offset] = UInt8(byte)
            try reject("malformed at \(offset)") { _ = try mount(malformed) }
        }
        var outside = plain
        outside[20 * sector + 70] = 32
        outside[20 * sector + 77] = 32
        try reject("file beyond volume") { _ = try mount(outside) }
        try reject("boot disc") { _ = try mount(torito(arm)) }
        try reject("diagnostics with boot disc") {
            _ = try mount(torito(arm), mode: .windowsDiagnosticsISO, windows: true)
        }
        try reject("diagnostics with configured installer") {
            _ = try mount(plain, sameInstaller: true, mode: .windowsDiagnosticsISO, windows: true)
        }
        do {
            let attached = try mount(plain, mode: .windowsDiagnosticsISO, windows: true)
            try attached.check()
            let token = try SelectedMedia.version(attached.file.handle.fileDescriptor)
            let prefix = ["--run-windows-diagnostics-iso-v1", "bundle", "id"]
            let invalidOptions: [[String]] = [
                [], ["--windows-tcg"], ["--linux-rosetta"], ["--windows-hvf", "--installer"],
                ["--windows-hvf", "--windows-diagnostics"], ["--windows-hvf", "--guest-tools"],
            ]
            for options in invalidOptions {
                try reject("mixed diagnostics ISO") {
                    _ = try SelectedMedia.Grant.parse(prefix + options + [token])
                }
            }
            try reject("plain ISO with diagnostics flag") {
                _ = try SelectedMedia.Grant.parse(["--run-data-iso-v1", "bundle", "id",
                                                   "--windows-hvf", "--windows-diagnostics", token])
            }
        }
        try reject("data as installer") { _ = try mount(plain, mode: .installerOnce) }
        try reject("installer is system disk") { _ = try mount(torito(arm), sameDisk: true, mode: .installerOnce) }
        try reject("wrong EFI") { _ = try mount(torito(x64), mode: .installerOnce) }
        try mount(torito(x64), mode: .installerOnce, arch: "x86_64", windows: true).check()
        do {
            let once = try mount(torito(arm), sameInstaller: true, mode: .installerOnce)
            let token = try SelectedMedia.version(once.file.handle.fileDescriptor, mode: .installerOnce)
            for flag in ["--macos", "--installer", "--guest-tools", "--surface-viewer", "--windows-diagnostics"] {
                try reject(flag) {
                    _ = try SelectedMedia.Grant.parse(["--run-installer-once-v1", "bundle", "id", flag, token])
                }
            }
            try plain.write(to: url, options: .atomic)
            try reject("replaced one-time installer") { try once.check() }
        }
        if selectionOnly {
            print("One-time installer and data ISO checks passed.")
            return
        }
        let rawCount = try rawFixtures(in: folder, disk: disk)
        var count = 0
        func expect(_ name: String, _ data: Data, _ expected: String? = nil) throws {
            try data.write(to: url)
            let file = try BundleFile(url.path)
            try file.handle.seek(toOffset: 37)
            let result = try WindowsMedia.architecture(file)
            guard result == expected else {
                throw WorkerError("\(name): got \(result ?? "unknown"), expected \(expected ?? "unknown").")
            }
            guard try file.handle.offset() == 37 else { throw WorkerError("\(name): changed fd offset.") }
            count += 1
        }
        func corrupt(_ name: String, _ data: Data, _ offset: Int, _ value: Int, _ bytes: Int = 1) throws {
            var changed = data
            changed.put(offset, value, bytes)
            try expect(name, changed)
        }

        let a = torito(arm)
        let x = torito(x64, section: true)
        try expect("EFI default FAT12", a, "arm64")
        try expect("BIOS then EFI FAT12", x, "x86_64")
        try expect("EFI section FAT16", torito(arm, section: true, bits: 16), "arm64")
        try expect("EFI FAT32 sector count zero", torito(x64, bits: 32), "x86_64")
        var rest = a
        rest.put(catalog + 38, 1)
        try expect("sector count one", rest, "arm64")
        let first = image + 3 * 512
        var renamed = a
        renamed.text(first + 512, "BOOTX64 EFI")
        try expect("machine not filename", renamed, "arm64")
        try corrupt("catalog checksum", a, catalog + 28, 0)
        try corrupt("non EFI platform", x, catalog + 65, 0)
        try corrupt("missing promised section", x, catalog + 64, 0x90)
        try corrupt("section count", x, catalog + 66, 65535, 2)
        try corrupt("not bootable", a, catalog + 32, 0)
        try corrupt("emulated floppy", a, catalog + 33, 1)
        try corrupt("incomplete image extent", a, catalog + 38, 8, 2)
        try corrupt("invalid boot LBA", a, catalog + 40, 0xffffffff, 4)
        try corrupt("invalid catalog LBA", a, 17 * sector + 71, 0xffffffff, 4)
        try corrupt("zero sector size", a, image + 11, 0, 2)
        try corrupt("invalid cluster size", a, image + 13, 255)
        try corrupt("cycle in directory", a, image + 512 + 3, 2, 2)
        try corrupt("short file chain", a, image + 512 + 6, 0xffff, 2)
        var padded = a
        padded.text(image + 1024, " EFI       ")
        try expect("not the EFI directory", padded)
        try corrupt("deleted loader", a, first + 512, 0xe5)
        try corrupt("invalid file length", a, first + 512 + 28, 0xffffffff, 4)
        try corrupt("MZ signature", a, first + 1024, 0)
        try corrupt("bad PE offset", a, first + 1024 + 60, 0xffffffff, 4)
        try corrupt("PE signature", a, first + 2048, 0)
        try corrupt("unsupported machine", a, first + 2048 + 4, 0x14c, 2)
        try corrupt("not PE32+", a, first + 2048 + 24, 0x10b, 2)
        try corrupt("not EFI application", a, first + 2048 + 24 + 68, 3, 2)
        try corrupt("truncated optional header", a, first + 2048 + 20, 64, 2)
        try corrupt("section table beyond file", a, first + 2048 + 6, 80, 2)

        let iso = isoTree(arm)
        try expect("ISO9660 directory records", iso, "arm64")
        try WindowsMedia.rejectMismatch(BundleFile(url.path), expected: "arm64")
        do {
            try WindowsMedia.rejectMismatch(BundleFile(url.path), expected: "x86_64")
            throw WorkerError("Wrong-architecture installer was accepted.")
        } catch let error as WorkerError where error.localizedDescription.contains("installer boots arm64") {}
        try expect("ISO9660 mismatched name", isoTree(x64), "x86_64")
        try expect("both boot architectures", isoTree(arm, both: true))
        try WindowsMedia.rejectMismatch(BundleFile(url.path), expected: "x86_64")
        try corrupt("bad directory record", iso, 22 * sector, 33)
        try corrupt("loader beyond volume", iso, 22 * sector + 2, 32, 4)
        try corrupt("oversized directory", iso, 20 * sector + 10, 0xffffffff, 4)
        let udf = udfTree()
        try expect("UDF physical partition", udf, "x86_64")
        try corrupt("UDF wrong tag checksum", udf, 256 * sector + 4, 0)
        try corrupt("UDF damaged descriptor CRC", udf, 256 * sector + 500, 1)
        try corrupt("UDF partition beyond image", udf, 257 * sector + 192, 0xffffffff, 4)
        try corrupt("UDF unsupported partition map", udf, 258 * sector + 440, 2)
        try corrupt("UDF allocation outside entry", udf, 273 * sector + 168, 0xffffffff, 4)
        try corrupt("UDF invalid name length", udf, 277 * sector + 19, 255)
        var bridge = udf
        bridge.replaceSubrange(16 * sector..<a.count, with: a.dropFirst(16 * sector))
        bridge.descriptor(19, 0, "BEA01")
        bridge.descriptor(20, 0, "NSR03")
        bridge.descriptor(21, 0, "TEA01")
        // Move the catalog out of the UDF recognition sequence.
        bridge.put(17 * sector + 71, 22, 4)
        bridge.replaceSubrange(22 * sector..<23 * sector, with: a[catalog..<catalog + sector])
        try expect("conflicting bridge loaders", bridge)

        var marker = Data(count: 64 * 1024)
        marker.text(32769, "CD001")
        try expect("QEMUChecks marker", marker)
        try reject("signature only") { _ = try mount(marker) }
        try BundleFile(url.path).checkInstaller()
        marker.text(512, "EFI/BOOT/BOOTAA64.EFI BOOTX64.EFI")
        marker.loader(4096, machine: x64)
        try expect("unreferenced loader and strings", marker)
        for end in [0, 1, 16 * sector, 17 * sector + 71, catalog + 63, image + 511, a.count - 1] {
            try expect("truncated at \(end)", a.prefix(end))
        }
        try expect("truncated UDF", udf.prefix(280 * sector + 64))

        let original = try BundleFile(url.path)
        try fm.moveItem(at: url, to: folder.appendingPathComponent("original.iso"))
        try a.write(to: url)
        do {
            _ = try WindowsMedia.architecture(original)
        } catch is WorkerError {
            print("WindowsMedia: \(count) ISO and \(rawCount) raw checks passed; offsets preserved; replacement rejected.")
            return
        }
        throw WorkerError("Replaced installer binding was accepted.")
    }
}
