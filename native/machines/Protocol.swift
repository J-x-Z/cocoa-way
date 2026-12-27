import Darwin
import Foundation

enum ProtocolIO {
    private static let output = DispatchQueue(label: "cocoa-way-vm.stdout")

    #if VM_QA
    static func reportQA(_ event: [String: Any]) {
        output.async {
            do {
                var line = try JSONSerialization.data(withJSONObject: event, options: .withoutEscapingSlashes)
                line.append(10)
                try FileHandle.standardOutput.write(contentsOf: line)
            } catch {
                parentLost()
            }
        }
    }
    #endif

    static func report(_ state: String, _ message: String? = nil, console: Bool = false,
                       shutdownRequested: Bool = false, installPercent: Int? = nil,
                       host: Host? = nil, preparedInodes: [UInt64]? = nil,
                       guestCatalog: GuestCatalogState? = nil, viewerOffer: String? = nil,
                       viewerPhase: String? = nil, viewerRound: UInt64? = nil,
                       viewerCounters: [UInt64]? = nil,
                       viewerNotice: Bool = false, viewerRetryRound: UInt64? = nil) {
        let terminal = ["ready", "prepared", "stopped", "failed"].contains(state)
        if terminal {
            // A dead reader must not keep the process (and its machine lock) alive.
            DispatchQueue.global().asyncAfter(deadline: .now() + 3) { _exit(1) }
        }
        output.async {
            var event: [String: Any] = ["state": state, "console": console]
            if shutdownRequested { event["shutdown_requested"] = true }
            if let installPercent { event["install_percent"] = installPercent }
            if let preparedInodes { event["prepared_inodes"] = preparedInodes }
            event["message"] = message
            if let guestCatalog { event["guest_catalog"] = guestCatalog.event }
            if let viewerOffer { event["viewer_offer"] = viewerOffer }
            if viewerNotice { event["viewer_notice"] = true }
            if let viewerRetryRound { event["viewer_retry_round"] = viewerRetryRound }
            if let viewerPhase, let viewerRound {
                event["viewer_phase"] = viewerPhase
                event["viewer_round"] = viewerRound
                if let viewerCounters { event["viewer_counters"] = viewerCounters }
            }
            if let host {
                event["arch"] = Host.arch
                event["min_cpus"] = host.minCPUs
                event["max_cpus"] = host.maxCPUs
                event["min_memory_mib"] = host.minMiB
                event["max_memory_mib"] = host.maxMiB
                event["macos"] = MacGuest.capability()
                event["rosetta"] = LinuxTranslation.capability()
                event["windows_hvf"] = WindowsQEMU.capability(arch: "arm64")
                event["windows_tcg"] = WindowsQEMU.capability(arch: "x86_64")
                #if SURFACE_KIT && arch(arm64)
                if (try? SurfaceViewer.executable()) != nil {
                    event["surface_viewer"] = true
                    if (try? SurfaceViewer.toolsDisk()) != nil { event["bridge_media"] = true }
                }
                #endif
            }
            do {
                var line = try JSONSerialization.data(withJSONObject: event)
                line.append(10)
                try FileHandle.standardOutput.write(contentsOf: line)
            } catch {
                if terminal { _exit(1) }
                parentLost()
                return
            }
            if terminal { _exit(state == "failed" ? 1 : 0) }
        }
    }

    private static func parentLost() {
        // Independent of the AppKit run loop, even during startup or a stuck VZ operation.
        DispatchQueue.global().asyncAfter(deadline: .now() + 12) { _exit(1) }
        DispatchQueue.main.async { Worker.shared.disconnect() }
    }

    static func monitor(parent: pid_t) {
        let watcher = DispatchSource.makeProcessSource(identifier: parent, eventMask: .exit,
                                                       queue: .global())
        watcher.setRegistrationHandler {
            if parent <= 1 || getppid() != parent { parentLost() }
        }
        watcher.setEventHandler { parentLost() }
        watcher.activate()
        DispatchQueue(label: "cocoa-way-vm.stdin").async {
            defer {
                watcher.cancel()
                parentLost()
            }
            var buffer = [UInt8](repeating: 0, count: 1024)
            var line: [UInt8] = []
            while true {
                let count = read(STDIN_FILENO, &buffer, buffer.count)
                if count < 0 && errno == EINTR { continue }
                if count <= 0 { return }
                for byte in buffer.prefix(count) {
                    if byte == 10 {
                        if line.last == 13 { line.removeLast() }
                        let command = String(decoding: line, as: UTF8.self)
                        DispatchQueue.main.async { Worker.shared.command(command) }
                        line.removeAll(keepingCapacity: true)
                    } else if line.count < 32 {
                        line.append(byte)
                    }
                }
            }
        }
    }
}
