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

    static func probe() {
        let vz = Result { try Host() }
        send(terminal: true) {
            probeEvent(vz: vz, hvf: WindowsQEMU.capability(arch: "arm64"),
                       tcg: WindowsQEMU.capability(arch: "x86_64"))
        }
    }

    // This is a capability snapshot only. Both launchers revalidate their
    // own backend on every prepare and run; a QEMU result cannot make a Host.
    static func probeEvent(vz: Result<Host, Error>, hvf: [String: Any],
                           tcg: [String: Any]) -> [String: Any] {
        var event: [String: Any] = ["arch": Host.arch, "console": false,
                                    "windows_hvf": hvf, "windows_tcg": tcg]
        switch vz {
        case .success(let host):
            event["vz"] = ["available": true]
            event["linux_offline"] = true
            event["min_cpus"] = host.minCPUs
            event["max_cpus"] = host.maxCPUs
            event["min_memory_mib"] = host.minMiB
            event["max_memory_mib"] = host.maxMiB
            event["macos"] = MacGuest.capability()
            event["rosetta"] = LinuxTranslation.capability()
            #if SURFACE_KIT && arch(arm64)
            if (try? SurfaceViewer.executable()) != nil {
                event["surface_viewer"] = true
                if (try? SurfaceViewer.toolsDisk()) != nil {
                    event["bridge_media"] = true
                    if SurfaceOfferFrame.supportsChoices {
                        event["viewer_choices"] = true
                        // VZ output is a boot option, not a guest audio readiness report.
                        event["viewer_playback"] = true
                    }
                    if SurfaceViewer.manualClipboard { event["viewer_clipboard"] = true }
                }
            }
            #endif
        case .failure(let error):
            let reason = (error as? Host.Unavailable ?? .unsupported).rawValue
            let unavailable: [String: Any] = ["available": false, "reason": reason]
            event["vz"] = unavailable
            event["macos"] = unavailable
            event["rosetta"] = ["available": false, "tag": "rosetta", "reason": reason]
            guard hvf["available"] as? Bool == true || tcg["available"] as? Bool == true else {
                event["state"] = "failed"
                event["message"] = reason
                return event
            }
            // Match QEMUMetadata without reading any VZ limits.
            let system = ProcessInfo.processInfo
            event["min_cpus"] = 1
            event["max_cpus"] = system.processorCount
            event["min_memory_mib"] = 512
            event["max_memory_mib"] = Int(system.physicalMemory >> 20)
        }
        event["state"] = "ready"
        event["data_iso"] = true
        event["windows_diagnostics_iso"] = Host.arch == "arm64" && hvf["available"] as? Bool == true
        event["installer_once"] = true
        return event
    }

    static func report(_ state: String, _ message: String? = nil, console: Bool = false,
                       shutdownRequested: Bool = false, installPercent: Int? = nil,
                       preparedInodes: [UInt64]? = nil,
                       guestCatalog: GuestCatalogState? = nil, viewerOffer: String? = nil,
                       viewerChoices: [String]? = nil, viewerPhase: String? = nil, viewerRound: UInt64? = nil,
                       viewerCounters: [UInt64]? = nil,
                       viewerNotice: Bool = false, viewerRetryRound: UInt64? = nil,
                       windowsGraphics: String? = nil, windowsD3D12: String? = nil,
                       media: SelectedMedia.Mode? = nil, linuxOffline: Bool = false) {
        let terminal = ["prepared", "stopped", "failed"].contains(state)
        send(terminal: terminal) {
            var event: [String: Any] = ["state": state, "console": console]
            if shutdownRequested { event["shutdown_requested"] = true }
            if let installPercent { event["install_percent"] = installPercent }
            if let preparedInodes { event["prepared_inodes"] = preparedInodes }
            event["message"] = message
            if let guestCatalog { event["guest_catalog"] = guestCatalog.event }
            if let windowsGraphics {
                event["windows_graphics"] = windowsGraphics
                if let windowsD3D12 { event["windows_d3d12"] = windowsD3D12 }
            }
            if !terminal && state != "starting" {
                if linuxOffline { event["linux_offline"] = true }
                if media?.isDataISO == true { event["data_iso_attached"] = true }
                if media == .windowsDiagnosticsISO { event["windows_diagnostics_iso"] = true }
                if media == .installerOnce { event["installer_once"] = true }
            }
            if let viewerOffer {
                event["viewer_offer"] = viewerOffer
                if state == "running", viewerPhase == "offered", viewerRound != nil, let viewerChoices {
                    event["viewer_choices"] = viewerChoices
                }
            }
            if viewerNotice { event["viewer_notice"] = true }
            if let viewerRetryRound { event["viewer_retry_round"] = viewerRetryRound }
            if let viewerPhase, let viewerRound {
                event["viewer_phase"] = viewerPhase
                event["viewer_round"] = viewerRound
                if let viewerCounters { event["viewer_counters"] = viewerCounters }
            }
            return event
        }
    }

    private static func send(terminal: Bool, _ makeEvent: @escaping @Sendable () -> [String: Any]) {
        if terminal {
            // A dead reader must not keep the process (and its machine lock) alive.
            DispatchQueue.global().asyncAfter(deadline: .now() + 3) { _exit(1) }
        }
        output.async {
            let event = makeEvent()
            do {
                var line = try JSONSerialization.data(withJSONObject: event)
                line.append(10)
                try FileHandle.standardOutput.write(contentsOf: line)
            } catch {
                if terminal { _exit(1) }
                parentLost()
                return
            }
            if terminal { _exit(event["state"] as? String == "failed" ? 1 : 0) }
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
