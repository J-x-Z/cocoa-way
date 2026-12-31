import CryptoKit
import Foundation
import Virtualization

/// Accept one offer on the launcher's private ports. The guest cannot choose
/// an executable, arguments, or environment for the viewer.
final class GameWindow {
    private let channels: [GuestChannel]
    private let path: URL
    private let playback: GuestChannel
    private let gamepad: GuestChannel
    private var reader: UnsafeMutableRawPointer?

    private func silence() {
        if let reader {
            self.reader = nil
            cw_pcm_finish(reader)
        }
    }

    deinit { silence() }
    private var host: SurfaceHost?
    let activity = CWSessionActivity()
    private var accepted = false
    private var status: Int32?
    private var released = false

    init(config: VZVirtualMachineConfiguration, directory: URL) throws {
        guard config.audioDevices.isEmpty else { throw HostFault.path }
        let audio = try GuestChannel("org.cocoaway.pcm.v4")
        playback = audio
        let pad = try GuestChannel("org.cocoaway.pad.v1")
        gamepad = pad
        channels = try GuestChannel.attachDisplay(to: config, catalog: audio, controller: pad)
        path = directory.appendingPathComponent("cocoa-way-viewer")
        try verify()
    }

    private func verify() throws {
        let file = try FileHandle(forReadingFrom: path)
        defer { try? file.close() }
        guard path.resolvingSymlinksInPath().path == path.path,
              try file.seekToEnd() <= 32 << 20 else { throw HostFault.path }
        try file.seek(toOffset: 0)
        guard let bytes = try file.readToEnd(),
              Array(SHA256.hash(data: bytes)) == AppWindowPin.viewer else { throw HostFault.path }
    }

    func watch(vm: VZVirtualMachine, provider: VenusVZProvider) throws {
        guard reader == nil, let token = cw_pcm_start(playback.host.fileDescriptor)
            else { throw HostFault.path }
        reader = token
        var watching = false
        defer { if !watching { silence() } }
        host = try SurfaceHost(vm: vm, channels: channels, manualStart: { [weak self] ticket in
            guard let self, !self.accepted,
                  self.host?.decide("viewer-start " + ticket) == true else { return }
            self.accepted = true
            g2emit("g2_app_accepted", ["ports": self.channels.count, "presentation": 1])
        }, launch: { [weak self] ports in
            guard let self, self.accepted else { throw HostFault.path }
            try self.verify()
            guard ports.count == 4 else { throw HostFault.path }
            #if CW_GAME_SLOT
            // Only the paired game viewer receives the one boot-local export.
            // The parent's duplicate can close as soon as posix_spawn returns.
            let staging = try provider.exportGameSlot()
            defer { try? staging.close() }
            let auxiliary = staging.fileDescriptor
            #else
            let auxiliary: Int32? = nil
            #endif
            let pid = try spawnDisplay(self.path.path, channels: ports + [self.gamepad],
                                       arguments: ["run-virtio", "--pointer", "--on-demand",
                                                   "--presentation-receipt", "--gamepad", "--close-on-term"],
                                       auxiliary: auxiliary)
            self.activity.launched()
            return pid
        }, event: { [weak self] event in
            switch event {
            case .exited(let status):
                self?.status = status
                self?.activity.exited()
                g2emit("g2_app_exit", ["status": status])
            case .released:
                self?.released = true
                g2emit("g2_app_released")
            }
        })
        watching = true
    }

    func requestClose() -> Bool { host?.requestClose() == true }

    func stop() -> Bool {
        defer { silence() }
        host?.stop()
        return accepted && status == 0 && released
    }
}
