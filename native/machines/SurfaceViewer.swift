#if SURFACE_KIT
import CryptoKit
import Darwin
import Foundation
import Virtualization

/// The opt-in developer kit pins one viewer per deployment layout, never a path
/// supplied by VM metadata, environment variables, the guest, or a caller.
struct SurfaceViewer {
    private let channels: [GuestChannel]
    private let viewer: BundleFile
    private let options: SurfaceOptions
    let allowsChoices: Bool
    #if CW_PANEL_CLIPBOARD
    static let manualClipboard = SurfaceOfferFrame.supportsChoices
    #else
    static let manualClipboard = false
    #endif

    private static var appContents: URL? {
        guard let bin = Bundle.main.executableURL?.deletingLastPathComponent(),
              bin.lastPathComponent == "MacOS" else { return nil }
        let folder = bin.deletingLastPathComponent()
        return folder.lastPathComponent == "Contents" ? folder : nil
    }

    // Only the paired, immutable tools image can be attached. Never expose the
    // host kit directory or accept a disk supplied by machine.json.
    static func toolsDisk() throws -> BundleFile {
        guard let worker = Bundle.main.executableURL else { throw WorkerError("VM worker not found.") }
        // Standalone kits keep their ISO alongside the command. A signed
        // application seals it as data in Resources, never as nested code.
        let root = appContents?.appendingPathComponent("Resources") ?? worker.deletingLastPathComponent()
        let path = root.appendingPathComponent("cocoa-way-tools.iso").path
        let disk = try BundleFile(path)
        let data = try disk.read(limit: 32 << 20)
        guard Array(SHA256.hash(data: data)) == ViewerPin.media else {
            throw WorkerError("The Linux tools disk does not match this VM worker. Rebuild the kit.")
        }
        try disk.check()
        return disk
    }

    static func executable() throws -> BundleFile {
        guard #available(macOS 14, *), let worker = Bundle.main.executableURL else {
            throw WorkerError("The Metal application viewer requires macOS 14 or newer.")
        }
        let path = appContents.map {
            $0.appendingPathComponent("Helpers/Cocoa-Way Viewer.app/Contents/MacOS/cocoa-way-viewer").path
        } ?? worker.deletingLastPathComponent().appendingPathComponent("cocoa-way-viewer").path
        let binary = try BundleFile(path)
        try verify(binary)
        return binary
    }

    private static func verify(_ binary: BundleFile) throws {
        try binary.handle.seek(toOffset: 0)
        let data = try binary.read(limit: 32 << 20)
        let pin = appContents == nil ? ViewerPin.sha256 : ViewerPin.packaged
        guard Array(SHA256.hash(data: data)) == pin,
              FileManager.default.isExecutableFile(atPath: binary.url.path) else {
            throw WorkerError("The application viewer does not match this VM worker. Rebuild the kit.")
        }
        try binary.check()
    }

    init(viewer: BundleFile, config: VZVirtualMachineConfiguration, options: SurfaceOptions,
         catalog: GuestChannel?) throws {
        self.viewer = viewer
        self.options = options
        allowsChoices = SurfaceOfferFrame.supportsChoices && options.bridgeMedia && options.manualStart &&
            options.onDemand && catalog == nil &&
            (options.clipboard == .off || (Self.manualClipboard && options.clipboard == .textAndPNG))
        if options.playback {
            guard catalog == nil else {
                throw WorkerError("Audio output cannot be combined with the guest app catalog.")
            }
            try GuestChannel.attachPlayback(to: config)
        }
        channels = try GuestChannel.attachDisplay(to: config, text: options.clipboard != .off, catalog: catalog)
    }

    func watch(on vm: VZVirtualMachine, meter: ViewerMeter,
               report: @escaping (String, Bool) -> Void) throws -> SurfaceHost {
        let confirm: ((String) -> Void)? = options.manualStart ? { _ in
            report("Linux has an application ready.", true)
        } : nil
        return try SurfaceHost(vm: vm, channels: channels, manualStart: confirm, launch: { channels in
            try Self.verify(viewer)
            #if SURFACE_GTK_QA
            let mode = channels.count == 5 ? "--check-gtk-windows" : "--check-gtk"
            #else
            let mode = "run-virtio"
            #endif
            var arguments = [mode, "--pointer"]
            if channels.count == 5 { arguments.append("--clipboard-text") }
            if options.clipboard == .textAndPNG { arguments.append("--clipboard-png") }
            let socket = options.manualStart ? meter.open() : nil
            defer { try? socket?.close() }
            if socket != nil { arguments.append("--metrics") }
            if options.onDemand { arguments.append("--on-demand") }
            return try spawnDisplay(viewer.url.path, channels: channels, arguments: arguments,
                                    auxiliary: socket?.fileDescriptor)
        }, event: { event in
            if case .exited(let status) = event { meter.finish(success: status == 0) }
            switch event {
            case .exited(SurfaceSession.declined):
                report("Application skipped. Linux is still running.", true)
            case .exited(let status):
                report(status == 0 ? "Application exited. Linux is still running." :
                    "The application window closed unexpectedly. Check the app and bridge for errors in Linux. You can still open the VM console.",
                    status == 0)
            case .released:
                report("Viewer ports released. Send viewer-rearm to allow another application.", true)
            }
        })
    }
}

/// One private socket per accepted round, on the same main queue as SurfaceHost.
/// Cache snapshots for explicit status requests, never poll or wake the panel.
final class ViewerMeter {
    private var source: DispatchSourceRead?
    private var latest: [UInt64]?

    func open() -> FileHandle? {
        finish(success: false)
        var pair: [Int32] = [-1, -1]
        guard socketpair(AF_UNIX, SOCK_DGRAM, 0, &pair) == 0 else { return nil }
        let fd = pair[0]
        let writer = FileHandle(fileDescriptor: pair[1], closeOnDealloc: true)
        guard pair.allSatisfy({ $0 >= 3 && fcntl($0, F_SETFD, FD_CLOEXEC) == 0 }) else {
            close(fd)
            return nil
        }
        let reader = DispatchSource.makeReadSource(fileDescriptor: fd, queue: .main)
        reader.setEventHandler { [weak self] in
            guard let self, self.source?.handle == UInt(fd) else { return }
            self.read(fd)
        }
        reader.setCancelHandler { close(fd) }
        source = reader
        reader.resume()
        return writer
    }

    private func read(_ fd: Int32) {
        // One spare word detects oversized or truncated datagrams.
        var words = [UInt64](repeating: 0, count: 16)
        while true {
            let n = words.withUnsafeMutableBytes { recv(fd, $0.baseAddress, $0.count, MSG_DONTWAIT) }
            if n < 0 && errno == EINTR { continue }
            guard n > 0 else { break }
            if n == 120 && UInt64(littleEndian: words[0]) == 1 {
                latest = words.prefix(15).map { UInt64(littleEndian: $0) }
            }
        }
    }

    func finish(success: Bool) {
        if let source {
            if success { read(Int32(source.handle)) }
            source.cancel()
            self.source = nil
        }
        if !success || latest?[1] != 1 { latest = nil }
    }

    func counters(phase: String?) -> [UInt64]? {
        guard let latest, (phase == "accepted" && latest[1] == 0)
            || (phase == "released" && latest[1] == 1) else { return nil }
        return latest
    }
    deinit { source?.cancel() }
}
#endif

// FVPROV1 7844 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiNDJmOGVmNjkxMTNmZDg1NmZjZTIwMjRkZGQ3ZmM0OWY0Yjg1Yjc5ODJhYWFlNThhZGUyNWRlZGJiZWFhYjU4NiIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2UvbmF0aXZlL21hY2hpbmVzL1N1cmZhY2VWaWV3ZXIuc3dpZnQifSwic2lnbmF0dXJlcyI6W3sia2V5X2lkIjoiOTllYTYzZWZjY2ZkMGZkYmQ2OGUxNmVkOGYwM2QzMzdmMTVlYzJlNGE2YTNkNjRlMTFkNzE0ZWExZTU0MjUzMyIsInB1YmxpY19rZXlfaGV4IjoiYWRiM2UxN2NkMTJmOTU2ZDAwNzBlMTY2M2Y1MzE1MzdmY2VkZjczMDhkMDE2NThmZWE0NTZmZWVhOGY3ZmJjNSIsInNpZ25hdHVyZV9oZXgiOiJlODJlNmQ4ZTFkZWU3NmU5YTMwOTU5YjMzYjAwOGZkZTcxMWNkMjkwNTY3OTU1YTUzNjJlM2QzZjIyODEwNmExYTQ1ZmZlYTVjNTVlZDgzNmM0ZGZjODNhZDA2ZTQxYTIzMzE2ZWM4ZWEzM2ZjZjNkNzIwYWM5MjA5OTZlMTMwNiJ9XX1d FVPROV1-END
