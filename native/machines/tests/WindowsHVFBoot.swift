#if WINDOWS_HVF_BOOT_TEST
import Darwin
import Foundation

// Link with the VM helper sources except Entry.swift. Only construct arguments:
// no QEMUChild, guest code, real VM or user-supplied path.
@main
enum WindowsHVFBoot {
    static func main() throws {
        let profile = try QEMUProfile(arch: "arm64")
        let root = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent()
            .appendingPathComponent("hvf-\(UUID().uuidString)", isDirectory: true)
        let fm = FileManager.default
        try fm.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? fm.removeItem(at: root) }
        let id = String(repeating: "a", count: 32)
        let uuid = UUID()
        var bytes = uuid.uuid
        try withUnsafeBytes(of: &bytes) { try Data($0).write(to: root.appendingPathComponent("MachineID.bin")) }
        let iso = root.appendingPathComponent("fixture.iso")
        var image = Data(count: 65536)
        image.replaceSubrange(32769..<32774, with: "CD001".utf8)
        try image.write(to: iso)
        let spec: [String: Any] = ["version": 1, "id": id, "name": "Test", "provider": "windows-hvf",
                                   "arch": "arm64", "cpus": 1, "memory_mib": 512, "disk_gib": 1,
                                   "installer": iso.path]
        try JSONSerialization.data(withJSONObject: spec).write(to: root.appendingPathComponent("machine.json"))
        func sparse(_ name: String, size: Int64) throws -> BundleFile {
            let file = try BundleFile(root.appendingPathComponent(name).path, flags: O_CREAT | O_EXCL | O_RDWR)
            try file.handle.truncate(atOffset: UInt64(size))
            return file
        }
        let disk = try sparse("Disk.raw", size: 1 << 30)
        let efi = try sparse("EFI.bin", size: profile.template.check())
        let nvme = "nvme,drive=system,serial=\(uuid.uuidString.prefix(18)),bootindex="
        let usb = "usb-storage,drive=install,bootindex=1"
        func args(installer: Bool) throws -> [String] {
            try autoreleasepool {
                let vm = try QEMUMachine(bundle: root.path, id: id, profile: profile,
                                         prepare: false, installer: installer)
                let result = vm.arguments(headless: false)
                let vars = try vm.attachments[1][1].inode(), system = try vm.attachments[2][1].inode()
                let expectedVars = try efi.inode(), expectedDisk = try disk.inode()
                precondition(vars == expectedVars && system == expectedDisk && vm.uuid == uuid)
                precondition(result.contains("hvf") && result.contains("cocoa") && result.contains("ramfb"))
                precondition(result.contains("usb-kbd") && result.contains("usb-tablet"))
                precondition(result.contains("if=pflash,id=variables,unit=1,file=/dev/fdset/1,format=raw"))
                precondition(result.contains("if=none,id=system,file=/dev/fdset/2,format=raw"))
                precondition(!result.contains("-snapshot") && !result.contains("-no-reboot"))
                if !installer {
                    // Read through the newly opened writable fdsets, not the fixture handles.
                    let markers: [(Int, off_t, UInt8)] = [(1, 0, 0x45), (2, 1 << 20, 0x42)]
                    for (index, offset, expected) in markers {
                        let fd = vm.attachments[index][1].handle.fileDescriptor
                        var byte: UInt8 = 0
                        precondition(fcntl(fd, F_GETFL) & O_ACCMODE == O_RDWR)
                        precondition(pread(fd, &byte, 1, offset) == 1 && byte == expected)
                    }
                }
                return result
            }
        }
        let install = try args(installer: true)
        precondition(install.contains(nvme + "0") && install.contains(usb))
        precondition(install.contains("if=none,id=install,media=cdrom,file=/dev/fdset/3,format=raw,readonly=on"))
        let raw = QEMUMachine.drives(uuid: uuid, media: .installer(raw: true), hvfTarget: disk)
        precondition(raw.contains(nvme + "0") && raw.contains(usb))
        precondition(raw.contains("if=none,id=install,media=disk,file=/dev/fdset/3,format=raw,readonly=on"))
        let data = QEMUMachine.drives(uuid: uuid, media: .data, hvfTarget: disk)
        precondition(data.contains(nvme + "2") && data.contains("usb-storage,drive=dataiso,bootindex=3"))
        let other = QEMUMachine.drives(uuid: uuid, media: .installer(raw: false))
        precondition(other.contains(nvme + "2") && other.contains(usb))

        // A single allocation away from the first sector must preserve explicit repair boot.
        try disk.handle.seek(toOffset: 1 << 20)
        try disk.handle.write(contentsOf: Data([0x42]))
        try disk.handle.synchronize()
        try efi.handle.seek(toOffset: 0)
        try efi.handle.write(contentsOf: Data([0x45]))
        try efi.handle.synchronize()
        let repair = try args(installer: true)
        precondition(repair.contains(nvme + "2") && repair.contains(usb))
        try fm.removeItem(at: iso)
        let normal = try args(installer: false)
        precondition(normal.contains(nvme + "2") && !normal.joined().contains("/dev/fdset/3"))
        print("Passed HVF fresh ISO/RAW order, data, legacy, repair and disk-only persistence checks (no launch)")
    }
}
#endif
