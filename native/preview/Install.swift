import AppKit
import CryptoKit
import SwiftUI
import zlib

private let cn = Locale.preferredLanguages.first?.hasPrefix("zh") == true
private func t(_ en: String, _ zh: String) -> String { cn ? zh : en }
private let folder = "Cocoa-Way 3.0 Developer Preview"
private let gib: Int64 = 1 << 30
// This is the installed runtime's reserve, not the workspace build budget.
private let reserveGiB: Int64 = 32
private let files = FileManager.default
private let contents = "Cocoa-Way.app/Contents/"
private let tools = "Cocoa-Way Windows ARM64 Tools.iso"
private let bridge = contents + "Resources/cocoa-way-tools.iso"
private let mainBinary = contents + "MacOS/cocoa-way"
private let appInfo = contents + "Info.plist"
private let machinesRequired: Set<String> = [
    mainBinary, mainBinary + "-vm", appInfo, tools, bridge, contents + "Resources/Developer Preview.html"
]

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

    // Match preview_setup.py. A relabelled paired inventory must not get
    // the machines-only budget, even if the runtime is nested in the app.
    var machinesFile: Bool {
        guard path.utf8.count <= 1024, !path.contains("\\"),
              !path.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains),
              !path.lowercased().split(separator: "/").contains(where: {
                  ["cocoa-way runtime", "fteready", "guest-inputs", "g2-host", "cw-fte"].contains($0)
              }) else { return false }
        if path == tools || path == bridge { return bytes <= 32 << 20 }
        guard path.hasPrefix(contents), bytes <= 512 << 20 else { return false }
        if path == appInfo { return bytes <= 1 << 20 }
        let relative = path.dropFirst(contents.count)
        if relative.hasPrefix("MacOS/") {
            return mode & 0o100 != 0 && [
                "cocoa-way", "cocoa-wayctl", "cocoa-way-mcp", "cocoa-way-research-mcp",
                "cocoa-way-vm", "cocoa-way-viewer"
            ].contains(relative.dropFirst("MacOS/".count))
        }
        return ["Resources/", "Frameworks/", "Helpers/", "_CodeSignature/"].contains(where: relative.hasPrefix)
            && ![".iso", ".ext4", ".qcow2", ".img", ".raw", ".exe", ".dll"].contains(where: path.lowercased().hasSuffix)
    }
}

private struct Installer {
    let items: [Item]
    let blobs: URL
    let expanded: Int64
    let machines: Bool
    let minimumFree: Int64
    let reserve: Int64

    init() throws {
        let bad = Problem(t("Incomplete installer. Extract a fresh copy of the ZIP.",
                            "安装包不完整，请重新解压原始 ZIP。"))
        guard let resources = Bundle.main.resourceURL,
              let hash = Bundle.main.object(forInfoDictionaryKey: "CWInventory") as? String
        else { throw bad }
        let data = try Data(contentsOf: resources.appendingPathComponent("Files.json"))
        guard digest(SHA256.hash(data: data)) == hash else { throw bad }
        let machines = Bundle.main.object(forInfoDictionaryKey: "CWPreviewEdition") as? String == "machines"
        if machines {
            guard Bundle.main.bundleIdentifier == "com.jxz.cocoa-way.preview.setup",
                  Bundle.main.object(forInfoDictionaryKey: "LSMinimumSystemVersion") as? String == "26.0"
            else { throw bad }
        }
        try self.init(entries: JSONDecoder().decode([Item].self, from: data),
                      blobs: resources.appendingPathComponent("Payload"), machines: machines)
    }

    init(entries: [Item], blobs: URL, machines: Bool) throws {
        let bad = Problem(t("Invalid installer contents. Extract a fresh copy of the ZIP.",
                            "安装内容无效，请重新解压原始 ZIP。"))
        guard !entries.isEmpty, !machines || entries.count <= 4096 else { throw bad }
        var unique = [String: Int64]()
        var paths = Set<String>()
        var logical: Int64 = 0
        var total: Int64 = 0
        for item in entries {
            let path = item.path.split(separator: "/", omittingEmptySubsequences: false)
            guard !path.isEmpty, path.allSatisfy({ !$0.isEmpty && $0 != "." && $0 != ".." }),
                  !item.path.contains(":"), !item.path.utf8.contains(0),
                  item.bytes > 0, item.bytes <= 8 * gib, item.mode & ~0o755 == 0,
                  item.sha256.count == 64, item.sha256.allSatisfy(\.isHexDigit) else { throw bad }
            if machines {
                logical += item.bytes
                guard logical <= 2 * gib, item.machinesFile, paths.insert(item.path.lowercased()).inserted
                else { throw bad }
            }
            if let size = unique[item.sha256] {
                guard size == item.bytes else { throw bad }
            } else {
                unique[item.sha256] = item.bytes
                total += item.bytes
            }
        }
        guard total > 0, entries.contains(where: { $0.path == mainBinary }) else { throw bad }
        if machines {
            guard machinesRequired.isSubset(of: entries.map(\.path)) else { throw bad }
            // Count even cloned files at full size, plus metadata and a
            // separate safety floor checked again just before publication.
            reserve = 512 << 20
            minimumFree = logical + (64 << 20) + reserve
        } else {
            guard entries.contains(where: {
                $0.path.hasPrefix("Cocoa-Way Runtime/") && $0.path.hasSuffix("/assets/runtime/base.ext4")
            }) else { throw bad }
            let installGiB = (total + 2 * gib - 1) / gib
            reserve = reserveGiB * gib
            minimumFree = installGiB * gib + reserve
        }
        items = entries
        expanded = total
        self.blobs = blobs
        self.machines = machines
    }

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
        let result = dir.appendingPathComponent(folder, isDirectory: true)
        guard lstat(result.path, &s) != 0 && errno == ENOENT else {
            throw Problem(t("A preview is already here. Choose a different folder to keep both.",
                            "这里已安装预览版。请选择其他目录，原版本会保留。"))
        }
        let available = Int64(fs.f_bavail) * Int64(fs.f_bsize)
        guard available >= minimumFree else {
            let shortfall = ByteCountFormatter.string(fromByteCount: minimumFree - available,
                                                     countStyle: .file)
            throw Problem(t("Free about \(shortfall) more on this disk or choose another location.",
                            "请在所选磁盘上再腾出约 \(shortfall) 空间，或选择其他位置。"))
        }
        return (result, reserve, device)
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
        if machines {
            let data = try Data(contentsOf: stage.appendingPathComponent(appInfo))
            guard let info = try PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any],
                  info["CFBundleIdentifier"] as? String == "com.jxz.cocoa-way.preview",
                  info["CFBundleExecutable"] as? String == "cocoa-way",
                  info["CWPreviewEdition"] as? String == "machines",
                  info["LSMinimumSystemVersion"] as? String == "26.0"
            else { throw Problem(t("Wrong application edition.", "应用版本与安装包不匹配。")) }
        }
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
                Text(t("Use the menu bar icon to manage machines and apps.",
                       "打开后，点击屏幕右上方菜单栏图标，管理虚拟机和应用。"))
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

// FVPROV1 21740 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiZDA3ZDljZDk2NGE2YTE5MDQ5YzFkOWFlZTBmZmViYmRjYTllNTMwYThjMzkwYzQ1OWRlOGE0YzZkNDVmZDk4OSIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2UvbmF0aXZlL3ByZXZpZXcvSW5zdGFsbC5zd2lmdCJ9LCJzaWduYXR1cmVzIjpbeyJrZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwicHVibGljX2tleV9oZXgiOiJhZGIzZTE3Y2QxMmY5NTZkMDA3MGUxNjYzZjUzMTUzN2ZjZWRmNzMwOGQwMTY1OGZlYTQ1NmZlZWE4ZjdmYmM1Iiwic2lnbmF0dXJlX2hleCI6IjFlMDE0YmE3ZGZhODJiMzFlODRhNjM1OWRmMmY2MWI3ZWUyYmUyOTFkZmVhNWRmNDVhMWJhYmZmNGNkZDE2MzNkZDU4ZGMxNGQ2MjQ2NDRhMmNiYTk1OWMyMmRjNzgxYjliOTJhM2U1MzFjYzlmNDIzYjIzMmU5YmNiOGQyMzBmIn1dfV0= FVPROV1-END
