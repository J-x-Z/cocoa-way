import AppKit
import CryptoKit
import SwiftUI
import zlib

private let cn = Locale.preferredLanguages.first?.hasPrefix("zh") == true
private func t(_ en: String, _ zh: String) -> String { cn ? zh : en }
private let folder = "Cocoa-Way 3.0 Developer Preview"
private let gib: Int64 = 1 << 30
private let homeReserve: Int64 = 32
private let externalReserve: Int64 = 300
private let files = FileManager.default

private struct Problem: LocalizedError {
    let errorDescription: String?
    init(_ text: String) { errorDescription = text }
}

private func digest(_ hash: SHA256.Digest) -> String {
    hash.map { String(format: "%02x", $0) }.joined()
}

private struct Item: Decodable {
    let path: String
    let bytes: Int64
    let sha256: String
    let mode: mode_t
}

private struct Installer {
    let items: [Item]
    let blobs: URL
    let expanded: Int64

    init() throws {
        let bad = Problem(t("Incomplete installer. Extract a fresh copy of the ZIP.",
                            "安装包不完整，请重新解压原始 ZIP。"))
        guard let resources = Bundle.main.resourceURL,
              let hash = Bundle.main.object(forInfoDictionaryKey: "CWInventory") as? String
        else { throw bad }
        let data = try Data(contentsOf: resources.appendingPathComponent("Files.json"))
        guard digest(SHA256.hash(data: data)) == hash else { throw bad }
        let entries = try JSONDecoder().decode([Item].self, from: data)
        var unique = Set<String>()
        var total: Int64 = 0
        for item in entries {
            let path = item.path.split(separator: "/", omittingEmptySubsequences: false)
            guard !path.isEmpty, path.allSatisfy({ !$0.isEmpty && $0 != "." && $0 != ".." }),
                  !item.path.contains(":"), !item.path.utf8.contains(0),
                  item.bytes >= 0, item.bytes <= 8 * gib, item.mode & ~0o755 == 0,
                  item.sha256.count == 64, item.sha256.allSatisfy(\.isHexDigit) else { throw bad }
            if unique.insert(item.sha256).inserted { total += item.bytes }
        }
        guard total > 0, entries.contains(where: { $0.path == "Cocoa-Way.app/Contents/MacOS/cocoa-way" })
        else { throw bad }
        items = entries
        expanded = total
        blobs = resources.appendingPathComponent("Payload")
    }

    private var installGiB: Int64 { (expanded + 2 * gib - 1) / gib }

    private func destination(_ parent: URL) throws -> (URL, Int64, dev_t) {
        let dir = parent.standardizedFileURL
        let values = try dir.resourceValues(forKeys: [.volumeIsInternalKey, .volumeIsLocalKey])
        var fs = statfs()
        var s = stat(), users = stat()
        let invalid = Problem(t("Choose a private, writable APFS folder in your home directory or on an external drive.",
                                "请在个人主目录或外置盘上选择可写、仅本人有写权限的 APFS 文件夹。"))
        guard !dir.path.contains(":"),
              !dir.path.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains),
              dir.resolvingSymlinksInPath().path == dir.path,
              values.volumeIsLocal == true, let internalDisk = values.volumeIsInternal,
              statfs(dir.path, &fs) == 0, fs.f_flags & UInt32(MNT_NOEXEC | MNT_RDONLY) == 0,
              withUnsafeBytes(of: fs.f_fstypename, { $0.prefix(5).elementsEqual("apfs\0".utf8) }),
              lstat(dir.path, &s) == 0, s.st_mode & S_IFMT == S_IFDIR,
              s.st_uid == geteuid(), s.st_mode & 0o7022 == 0,
              access(dir.path, W_OK | X_OK) == 0, stat("/Users", &users) == 0
        else { throw invalid }
        let device = s.st_dev
        if internalDisk {
            guard let home = files.homeDirectory(forUser: NSUserName()),
                  home.deletingLastPathComponent().path == "/Users",
                  dir.pathComponents.starts(with: home.pathComponents),
                  device == users.st_dev else { throw invalid }
        } else {
            guard dir.path.hasPrefix("/Volumes/"), device != users.st_dev else { throw invalid }
        }
        let reserveGiB = internalDisk ? homeReserve : externalReserve
        let minimumGiB = installGiB + reserveGiB
        let result = dir.appendingPathComponent(folder, isDirectory: true)
        guard lstat(result.path, &s) != 0 && errno == ENOENT else {
            throw Problem(t("A preview is already here. Choose a different folder to keep both.",
                            "这里已安装预览版。请选择其他目录，原版本会保留。"))
        }
        let available = Int64(fs.f_bavail) * Int64(fs.f_bsize)
        guard available >= minimumGiB * gib else {
            let shortfall = ByteCountFormatter.string(fromByteCount: minimumGiB * gib - available,
                                                     countStyle: .file)
            throw Problem(t("Free about \(shortfall) more on this disk or choose another location.",
                            "请在所选磁盘上再腾出约 \(shortfall) 空间，或选择其他位置。"))
        }
        return (result, reserveGiB * gib, device)
    }

    func install(at parent: URL, progress: Progress) throws -> URL {
        let (to, reserve, device) = try destination(parent)
        let root = to.deletingLastPathComponent()
        let parentFD = open(root.path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW_ANY)
        guard parentFD >= 0 else { throw POSIXError(.EACCES) }
        defer { close(parentFD) }
        var opened = stat()
        guard fstat(parentFD, &opened) == 0, opened.st_dev == device else { throw POSIXError(.EXDEV) }
        let stage = root.appendingPathComponent(".cw-install-" + UUID().uuidString, isDirectory: true)
        try files.createDirectory(at: stage, withIntermediateDirectories: false,
                                  attributes: [.posixPermissions: 0o700])
        var published = false
        defer { if !published { try? files.removeItem(at: stage) } }
        var originals = [String: URL]()
        var buffer = [UInt8](repeating: 0, count: 1 << 20)
        for item in items {
            if progress.isCancelled { throw CancellationError() }
            let target = stage.appendingPathComponent(item.path)
            try files.createDirectory(at: target.deletingLastPathComponent(), withIntermediateDirectories: true,
                                      attributes: [.posixPermissions: 0o700])
            if let first = originals[item.sha256] {
                guard clonefile(first.path, target.path, 0) == 0 else { throw POSIXError(.EIO) }
            } else {
                try expand(item, to: target, buffer: &buffer, progress: progress)
                originals[item.sha256] = target
            }
            guard chmod(target.path, item.mode) == 0 else { throw POSIXError(.EACCES) }
            var attributes = stat()
            guard lstat(target.path, &attributes) == 0,
                  attributes.st_mode & 0o7777 == item.mode, attributes.st_uid == geteuid(),
                  attributes.st_nlink == 1, attributes.st_size == item.bytes else {
                throw Problem(t("The disk did not preserve ownership and file permissions.",
                                "目标磁盘未能保留文件所有者和权限。"))
            }
        }
        let app = stage.appendingPathComponent("Cocoa-Way.app")
        let check = Process()
        check.executableURL = URL(fileURLWithPath: "/usr/bin/codesign")
        check.arguments = ["--verify", "--deep", "--strict", app.path]
        try check.run()
        check.waitUntilExit()
        if progress.isCancelled { throw CancellationError() }
        guard check.terminationStatus == 0 else {
            throw Problem(t("Application signature check failed.", "应用签名验证失败。"))
        }
        var fs = statfs()
        guard fstatfs(parentFD, &fs) == 0, Int64(fs.f_bavail) * Int64(fs.f_bsize) > reserve,
              renameatx_np(parentFD, stage.lastPathComponent, parentFD, folder, UInt32(RENAME_EXCL)) == 0 else {
            throw Problem(t("Could not finish installation. Check space and choose an unused folder.",
                            "无法完成安装。请检查磁盘空间，并选择尚未安装的目录。"))
        }
        published = true
        return to
    }

    // Output is private until every digest is checked. Preserve holes in the VM
    // disk without using hard links or treating a clone as a trusted original.
    private func expand(_ item: Item, to target: URL, buffer: inout [UInt8], progress: Progress) throws {
        let corrupt = Problem(t("Damaged installer data: ", "安装数据已损坏：") + target.lastPathComponent)
        guard let stream = gzopen(blobs.appendingPathComponent(item.sha256 + ".gz").path, "rb")
        else { throw corrupt }
        defer { gzclose(stream) }
        let fd = open(target.path, O_CREAT | O_EXCL | O_WRONLY | O_NOFOLLOW_ANY, 0o600)
        guard fd >= 0 else { throw POSIXError(.EACCES) }
        let output = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        var hash = SHA256()
        var count: Int64 = 0
        while true {
            if progress.isCancelled { throw CancellationError() }
            let size = buffer.withUnsafeMutableBytes { gzread(stream, $0.baseAddress, UInt32($0.count)) }
            if size == 0 { break }
            guard size > 0, count + Int64(size) <= item.bytes else { throw corrupt }
            count += Int64(size)
            try buffer.withUnsafeBytes { bytes in
                let block = UnsafeRawBufferPointer(rebasing: bytes.prefix(Int(size)))
                hash.update(bufferPointer: block)
                if item.bytes >= gib && block.allSatisfy({ $0 == 0 }) {
                    try output.seek(toOffset: UInt64(count))
                } else {
                    try output.write(contentsOf: block)
                }
            }
            progress.completedUnitCount += Int64(size)
        }
        var code: Int32 = 0
        _ = gzerror(stream, &code)
        guard code == Z_OK, gzeof(stream) != 0, count == item.bytes,
              digest(hash.finalize()) == item.sha256 else { throw corrupt }
        try output.truncate(atOffset: UInt64(count))
        try output.close()
    }
}

@MainActor
private final class SetupDelegate: NSObject, NSApplicationDelegate {
    let mark = Bundle.main.url(forResource: "AppIcon", withExtension: "icns")
        .flatMap { NSImage(contentsOf: $0) }
    func applicationDidFinishLaunching(_ notification: Notification) {
        if let mark { NSApp.applicationIconImage = mark }
    }
    var active: Progress?
    var quitting = false
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard let active else { return .terminateNow }
        active.cancel()
        quitting = true
        return .terminateLater
    }
}

private struct SetupView: View {
    let delegate: SetupDelegate
    @State private var installed: URL?
    @State private var installing: Progress?
    @State private var issue: String?
    @State private var stopping = false
    @State private var opening = false

    private func openInstalled(_ path: URL) {
        let target = path.appendingPathComponent("Cocoa-Way.app")
        opening = true
        issue = nil
        Task { @MainActor in
            defer { opening = false }
            do {
                let app = try await NSWorkspace.shared.openApplication(
                    at: target, configuration: NSWorkspace.OpenConfiguration())
                if app.bundleURL?.resolvingSymlinksInPath().standardizedFileURL.path !=
                    target.resolvingSymlinksInPath().standardizedFileURL.path {
                    issue = t("An older copy is open. Quit it and try again.",
                              "另一个版本正在运行，请先退出它再重试。")
                }
            } catch {
                issue = t("Could not open Cocoa-Way. ", "无法打开 Cocoa-Way。") +
                    error.localizedDescription
            }
        }
    }

    private func choose() {
        do {
            let installer = try Installer()
            let picker = NSOpenPanel()
            picker.canChooseFiles = false
            picker.canChooseDirectories = true
            picker.canCreateDirectories = true
            picker.directoryURL = files.homeDirectoryForCurrentUser
            picker.prompt = t("Install Here", "安装到这里")
            guard picker.runModal() == .OK, let root = picker.url else { return }
            let progress = Progress(totalUnitCount: installer.expanded)
            delegate.active = progress
            installing = progress
            issue = nil
            Task {
                defer {
                    stopping = false
                    installing = nil
                    delegate.active = nil
                    if delegate.quitting { NSApp.reply(toApplicationShouldTerminate: true) }
                }
                do {
                    installed = try await Task.detached(priority: .userInitiated) {
                        try installer.install(at: root, progress: progress)
                    }.value
                } catch is CancellationError {
                    issue = t("Installation cancelled.", "安装已取消。")
                } catch { issue = error.localizedDescription }
            }
        } catch { issue = error.localizedDescription }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            HStack(spacing: 16) {
                Image(nsImage: delegate.mark ?? NSApp.applicationIconImage)
                    .resizable().interpolation(.high).frame(width: 78, height: 78)
                VStack(alignment: .leading, spacing: 5) {
                    Text("Cocoa-Way 3.0").font(.system(size: 27, weight: .bold))
                    Text("Developer Preview  ·  Apple Silicon").foregroundStyle(.secondary)
                }
            }
            Divider()
            if let path = installed {
                Label(t("Ready to open", "安装完成"), systemImage: "checkmark.circle.fill")
                    .foregroundStyle(.green).font(.headline)
                Text(t("Open the menu bar icon to manage machines and games.",
                       "打开后，点击屏幕右上方菜单栏图标，管理虚拟机和游戏。"))
                Text(path.path).lineLimit(2).truncationMode(.middle).foregroundStyle(.secondary)
                if let issue {
                    Text(issue).foregroundStyle(.orange).fixedSize(horizontal: false, vertical: true)
                }
                HStack {
                    Button(t("Show in Finder", "在访达中显示")) {
                        NSWorkspace.shared.activateFileViewerSelecting([path])
                    }
                    Spacer()
                    Button(t("Open Cocoa-Way", "打开 Cocoa-Way")) {
                        openInstalled(path)
                    }.disabled(opening).keyboardShortcut(.defaultAction)
                }
            } else if let progress = installing {
                Text(stopping ? t("Cleaning up…", "正在清理…") :
                        t("Installing and verifying files…", "正在安装和校验文件…")).font(.headline)
                ProgressView(progress).progressViewStyle(.linear)
                HStack {
                    Text(t("Keep the Mac awake and the drive connected.", "请保持 Mac 唤醒及磁盘连接。")).foregroundStyle(.secondary)
                    Spacer()
                    Button(t("Cancel", "取消")) { stopping = true; progress.cancel() }.disabled(stopping)
                }
            } else {
                if let issue {
                    Text(issue).foregroundStyle(.orange).fixedSize(horizontal: false, vertical: true)
                }
                HStack {
                    Button(t("Quit", "退出")) { NSApp.terminate(nil) }
                    Spacer()
                    Button(action: choose) {
                        Label(t("Choose Folder…", "选择安装位置…"), systemImage: "folder")
                    }.keyboardShortcut(.defaultAction)
                }
            }
        }.padding(28).frame(width: 492)
    }
}

@main
private struct Setup: App {
    @NSApplicationDelegateAdaptor(SetupDelegate.self) private var delegate

    init() {
        umask(0o077)
        let arguments = CommandLine.arguments
        if arguments.dropFirst().first == "--install-at" {
            do {
                guard arguments.count == 3, arguments[2].hasPrefix("/") else {
                    throw Problem("--install-at requires an absolute parent directory")
                }
                let job = try Installer()
                let result = try job.install(at: URL(fileURLWithPath: arguments[2], isDirectory: true),
                                             progress: Progress(totalUnitCount: job.expanded))
                print(result.path)
                exit(0)
            } catch {
                fputs("Cocoa-Way: \(error.localizedDescription)\n", stderr)
                exit(1)
            }
        }
    }

    var body: some Scene {
        Window(t("Install Cocoa-Way", "安装 Cocoa-Way"), id: "installer") {
            SetupView(delegate: delegate)
        }.windowResizability(.contentSize)
    }
}
