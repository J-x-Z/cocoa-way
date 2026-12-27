#if SURFACE_KIT
import CryptoKit
import Foundation
import Virtualization

// No general command or environment from the Guest. The signed test host
// accepts a single offer, on this launch's private ports, for an inert viewer.
final class AppWindowTrial {
    private let channels: [GuestChannel]
    private let path: URL
    private let slot: Bool
    private let mode: String
    private var host: SurfaceHost?
    private var accepted = false
    private var status: Int32?
    private var released = false

    init(config: VZVirtualMachineConfiguration, directory: URL, namespace: String) throws {
        let slot = namespace.contains("-slot-"), keys = namespace.contains("-keys-")
        let game = namespace.contains("-play-")
        guard !slot || AppWindowPin.supportsSlot else { throw HostFault.path }
        guard !game || (!slot && !keys) else { throw HostFault.path }
        self.slot = slot
        if game {
            if namespace.contains("-rx-") { mode = "--check-game-receive" }
            else if namespace.contains("-one-") { mode = "--check-game-one" }
            else if namespace.contains("-two-") { mode = "--check-game-two" }
            else { mode = "--check-game" }
        } else {
            mode = "--check-vkcube" + (slot ? "-slot" : "") + (keys ? "-keys" : "")
        }
        channels = try GuestChannel.attachDisplay(to: config)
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

    func watch(vm: VZVirtualMachine, owner: VenusWireOwner) throws {
        host = try SurfaceHost(vm: vm, channels: channels, manualStart: { [weak self] ticket in
            guard let self, !self.accepted,
                  self.host?.decide("viewer-start " + ticket) == true else { return }
            self.accepted = true
            g2emit("g2_app_accepted", ["ports": self.channels.count])
        }, launch: { [weak self] ports in
            guard let self, self.accepted else { throw HostFault.path }
            try self.verify()
            if self.slot {
                do {
                    let staging = try owner.exportAppSlot()
                    defer { try? staging.close() }
                    let fds = ports.map { $0.host.fileDescriptor } + [staging.fileDescriptor]
                    let pid = try spawnDisplay(self.path.path, descriptors: fds,
                                               arguments: [self.mode, "--pointer", "--on-demand"])
                    for port in ports { try? port.host.close() }
                    return pid
                } catch {
                    g2emit("g2_app_slot_error", ["reason": String(describing: error)])
                    throw error
                }
            }
            return try spawnDisplay(self.path.path, channels: ports,
                                    arguments: [self.mode, "--pointer", "--on-demand"])
        }, event: { [weak self] event in
            switch event {
            case .exited(let status):
                self?.status = status
                g2emit("g2_app_exit", ["status": status])
            case .released:
                self?.released = true
                g2emit("g2_app_released")
            }
        })
    }

    func stop() -> Bool {
        host?.stop()
        return accepted && status == 0 && released
    }
}
#endif
