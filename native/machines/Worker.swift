import AppKit
import Virtualization

struct VMShutdownLatch {
    private(set) var pending = false

    mutating func request(_ deliver: () throws -> Void) rethrows {
        guard !pending else { return }
        try deliver()
        pending = true
    }

    mutating func observe(_ state: VZVirtualMachine.State?, disconnected: Bool) {
        // Only a confirmed interactive pause can rearm the power button.
        if state == .paused && !disconnected { pending = false }
    }
}

@MainActor
final class Worker: NSObject, NSWindowDelegate, NSApplicationDelegate, @preconcurrency VZVirtualMachineDelegate {
    static let shared = Worker()
    var machine: Machine?
    private var vm: VZVirtualMachine?
    private var window: NSWindow?
    private var showOnStart = true
    private var disconnected = false
    private var shutdown = VMShutdownLatch()
    private var forceDue = false
    private var finished = false
    private var publication: GuestPublication?
    private var catalog: GuestCatalogState?
    #if SURFACE_KIT
    private var applicationWindow: SurfaceHost?
    private let meter = ViewerMeter()
    // A command queued behind pause cannot take effect. Return one negative
    // acknowledgement on resume, only while the same request is still live.
    private var pausedRequest: (round: UInt64, phase: String)?
    #endif
    #if arch(arm64)
    private var installer: VZMacOSInstaller?
    private var observation: NSKeyValueObservation?
    private var installPercent = 0
    #endif

    func adopt(_ configured: sending Machine) {
        machine = configured
        CFRunLoopStop(CFRunLoopGetMain())
    }

    func run() -> Never {
        guard let machine, !disconnected else {
            finish("Parent disconnected before startup.")
            dispatchMain()
        }
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        app.delegate = self
        let guest = VZVirtualMachine(configuration: machine.configuration)
        vm = guest
        guest.delegate = self
        if let port = machine.guestPort {
            catalog = .waiting
            publication = GuestPublication(port: port) { [weak self] result in
                guard let self, !self.finished, !self.disconnected else { return }
                self.catalog = result
                self.status()
            }
        }
        #if SURFACE_KIT
        if let launch = machine.viewerLaunch {
            showOnStart = false
            let allowsChoices = launch.allowsChoices
            do {
                applicationWindow = try launch.watch(on: guest, meter: meter) { [weak self] message, notice in
                    guard let self, !self.finished, !self.disconnected else { return }
                    if !allowsChoices, let offer = self.applicationWindow?.decision, offer.names != nil {
                        _ = self.applicationWindow?.decide("viewer-skip " + offer.ticket)
                        return
                    }
                    self.status(message, viewerNotice: notice)
                }
            } catch {
                finish(error.localizedDescription)
                dispatchMain()
            }
        }
        #endif
        ProtocolIO.report("starting", guestCatalog: catalog)
        #if arch(arm64)
        if let media = machine.restoreImage {
            install(guest, media: media)
        } else {
            boot(guest)
        }
        #else
        boot(guest)
        #endif
        app.run()
        finish("The console event loop ended unexpectedly.")
        dispatchMain()
    }

    #if arch(arm64)
    private func install(_ guest: VZVirtualMachine, media: BundleFile) {
        do { try media.check() }
        catch { return finish(error.localizedDescription) }
        guard !forceDue, !disconnected else { return finish("Installation cancelled before startup.") }
        let restore = VZMacOSInstaller(virtualMachine: guest, restoringFromImageAt: media.url)
        installer = restore
        // The installer owns all intermediate reboots. Never pause or stop its VM.
        observation = restore.progress.observe(\.fractionCompleted, options: [.new]) { [weak self] _, change in
            guard let value = change.newValue, value.isFinite else { return }
            let percent = Int(min(1, max(0, value)) * 100)
            DispatchQueue.main.async { [weak self] in
                guard let self, self.installer != nil, percent > self.installPercent else { return }
                self.installPercent = percent
                self.status()
            }
        }
        restore.install { [weak self] result in
            DispatchQueue.main.async {
                guard let self else { return }
                self.observation = nil
                self.installer = nil
                switch result {
                case .failure(let error):
                    self.finish(error.localizedDescription)
                case .success:
                    if self.vm?.state == .running && self.showOnStart { self.show() }
                    self.transitioned()
                }
            }
        }
        status()
    }
    #endif

    private func boot(_ guest: VZVirtualMachine) {
        do { try machine?.selectedMedia?.check() }
        catch { return finish(error.localizedDescription) }
        guest.start { result in
            switch result {
            case .failure(let error):
                self.finish(error.localizedDescription)
            case .success:
                if !self.disconnected && !self.forceDue && self.showOnStart && guest.state == .running {
                    self.show()
                }
                self.transitioned()
            }
        }
    }

    private var visible: Bool {
        guard let window else { return false }
        return window.isVisible && !window.isMiniaturized && !NSApp.isHidden
    }

    private func show() {
        guard let vm, let machine, !finished, !disconnected else { return }
        if window == nil {
            let rect = NSRect(x: 0, y: 0, width: 1024, height: 640)
            let view = VZVirtualMachineView(frame: rect)
            view.virtualMachine = vm
            #if VM_QA
            view.capturesSystemKeys = !VMQADriver.enabled
            #else
            view.capturesSystemKeys = true
            #endif
            view.autoresizingMask = [.width, .height]
            if #available(macOS 14, *) { view.automaticallyReconfiguresDisplay = true }
            let console = NSWindow(contentRect: rect, styleMask: [.titled, .closable, .miniaturizable, .resizable],
                                   backing: .buffered, defer: false)
            console.isReleasedWhenClosed = false
            console.title = machine.name
            console.contentMinSize = NSSize(width: 480, height: 300)
            console.contentView = view
            console.delegate = self
            console.center()
            window = console
        }
        #if VM_QA
        if VMQADriver.enabled {
            window?.orderFront(nil)
            window?.makeFirstResponder(window?.contentView)
            return
        }
        #endif
        if #available(macOS 14, *) {
            NSApp.activate()
        } else {
            NSApp.activate(ignoringOtherApps: true)
        }
        if window?.isMiniaturized == true { window?.deminiaturize(nil) }
        window?.makeKeyAndOrderFront(nil)
        window?.makeFirstResponder(window?.contentView)
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        command("hide")
        return false
    }

    func windowDidMiniaturize(_ notification: Notification) { status() }
    func windowDidDeminiaturize(_ notification: Notification) { status() }
    func applicationDidHide(_ notification: Notification) { status() }
    func applicationDidUnhide(_ notification: Notification) { status() }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        command("shutdown")
        return .terminateCancel
    }

    private func finish(_ failure: String? = nil) {
        guard !finished else { return }
        finished = true
        publication?.stop()
        #if SURFACE_KIT
        applicationWindow?.stop()
        #endif
        window?.orderOut(nil)
        ProtocolIO.report(failure == nil ? "stopped" : "failed", failure)
    }

    private func status(_ message: String? = nil, viewerNotice: Bool = false,
                        viewerRetryRound: UInt64? = nil) {
        guard !finished else { return }
        #if arch(arm64)
        if installer != nil {
            ProtocolIO.report("installing", message, installPercent: installPercent)
            return
        }
        #endif
        let state: String
        let observed = vm?.state
        shutdown.observe(observed, disconnected: disconnected)
        switch observed {
        case nil, .starting: state = "starting"
        case .running: state = "running"
        case .pausing: state = "pausing"
        case .paused: state = "paused"
        case .resuming: state = "resuming"
        case .stopping: state = "stopping"
        case .stopped: return finish()
        case .error: return finish(message ?? "Virtualization stopped with an internal error.")
        default: return finish("Unexpected virtual machine state.")
        }
        #if SURFACE_KIT
        let active = state == "running" && !shutdown.pending && !forceDue ? applicationWindow : nil
        let decision = active?.decision
        let offer = decision?.ticket
        let choices = decision?.names
        let phase = active?.phase
        let counters = meter.counters(phase: phase)
        let round = active?.round
        var retry = viewerRetryRound
        if active != nil, let pending = pausedRequest {
            pausedRequest = nil
            if pending.round == round, pending.phase == phase {
                retry = pending.round
            }
        }
        #else
        let offer: String? = nil
        let choices: [String]? = nil
        let phase: String? = nil
        let counters: [UInt64]? = nil
        let round: UInt64? = nil
        let retry: UInt64? = nil
        #endif
        ProtocolIO.report(state, message, console: visible,
                          shutdownRequested: shutdown.pending && state == "running", guestCatalog: catalog,
                          viewerOffer: offer, viewerChoices: choices, viewerPhase: phase, viewerRound: round,
                          viewerCounters: counters,
                          viewerNotice: viewerNotice, viewerRetryRound: retry,
                          media: machine?.selectedMedia?.mode, linuxOffline: machine?.linuxOffline == true)
    }

    func command(_ command: String) {
        guard !finished, !disconnected else { return }
        #if arch(arm64)
        if let installer {
            if command == "cancel-install" {
                installer.progress.cancel()
            }
            status()
            return
        }
        #endif
        #if VM_QA
        if VMQADriver.enabled && command.hasPrefix("qa ") {
            VMQADriver.shared.command(command, vm: vm, window: window)
            return
        }
        #endif
        switch command {
        case "status": status()
        #if SURFACE_KIT
        case _ where command.hasPrefix("viewer-start ") || command.hasPrefix("viewer-pick ") ||
                     command.hasPrefix("viewer-skip "):
            guard vm?.state == .running, !shutdown.pending, !forceDue,
                  applicationWindow?.decide(command) == true else {
                if vm?.state != .running, let launch = applicationWindow,
                   launch.decision?.response(to: command) != nil {
                    pausedRequest = (launch.round, "offered")
                }
                status("No matching pending application. Check status before trying again.")
                return
            }
            status()
        case _ where command == "viewer-rearm" || command.hasPrefix("viewer-rearm "):
            let request = UInt64(command.dropFirst("viewer-rearm ".count))
                .flatMap { command == "viewer-rearm \($0)" && $0 > 0 ? $0 : nil }
            guard let launch = applicationWindow, vm?.state == .running,
                  !shutdown.pending, !forceDue else {
                if vm?.state != .running, let launch = applicationWindow, launch.phase == "released",
                   request == launch.round {
                    pausedRequest = (launch.round, "released")
                }
                status("No running application viewer VM.")
                return
            }
            do {
                try launch.rearm(command: command)
                meter.finish(success: false)
                status("Viewer ready for one new application.", viewerNotice: true)
            } catch POSIXError.EBUSY {
                status("Viewer not released. Wait for the application and all its ports to close.",
                       viewerRetryRound: request)
            } catch {
                status(error.localizedDescription, viewerRetryRound: request)
            }
        #endif
        case "show":
            showOnStart = true
            if let vm, vm.state != .starting { show() }
            status()
        case "hide":
            showOnStart = false
            window?.orderOut(nil)
            status()
        case "pause" where vm?.canPause == true:
            vm?.pause(completionHandler: completed)
            status()
        case "resume" where vm?.canResume == true:
            vm?.resume(completionHandler: completed)
            status()
        case "shutdown" where shutdown.pending || vm?.canRequestStop == true:
            requestShutdown()
        case "force" where vm?.canStop == true:
            forceStop()
        case "force" where vm == nil || vm?.state == .starting || vm?.state == .pausing || vm?.state == .resuming:
            forceDue = true
            status("Will stop as soon as the current transition completes.")
        case "pause", "resume", "shutdown", "force":
            status("Cannot \(command) in the current state.")
        default:
            status("Unknown command.")
        }
    }

    private func requestShutdown() {
        guard let vm else { return }
        do {
            try shutdown.request { try vm.requestStop() }
            status()
        } catch {
            status(error.localizedDescription)
        }
    }

    private func forceStop() {
        forceDue = false
        vm?.stop { error in self.status(error?.localizedDescription) }
        status()
    }

    private func completed(_ result: Result<Void, Error>) {
        switch result {
        case .success: transitioned()
        case .failure(let error): transitioned(error.localizedDescription)
        }
    }

    private func transitioned(_ message: String? = nil) {
        if forceDue && vm?.canStop == true {
            forceStop()
            return
        }
        status(message)
        if disconnected && !finished { stopWithoutParent() }
    }

    func disconnect() {
        guard !disconnected, !finished else { return }
        disconnected = true
        #if SURFACE_KIT
        applicationWindow?.stop()
        #endif
        window?.orderOut(nil)
        stopWithoutParent()
        DispatchQueue.main.asyncAfter(deadline: .now() + 8) {
            self.forceDue = true
            self.stopWithoutParent()
        }
    }

    private func stopWithoutParent() {
        guard let vm, !finished else { return }
        #if arch(arm64)
        if let installer {
            installer.progress.cancel()
            return
        }
        #endif
        // Keep the original exit grace period even if canRequestStop has changed.
        if !forceDue && shutdown.pending { return }
        if !forceDue && vm.canRequestStop {
            requestShutdown()
        } else if vm.canStop {
            forceStop()
        }
    }

    func guestDidStop(_ virtualMachine: VZVirtualMachine) {
        #if arch(arm64)
        if installer != nil { return }
        #endif
        finish()
    }

    func virtualMachine(_ virtualMachine: VZVirtualMachine, didStopWithError error: Error) {
        #if arch(arm64)
        if installer != nil { return }
        #endif
        finish(error.localizedDescription)
    }

    func virtualMachine(_ virtualMachine: VZVirtualMachine, networkDevice: VZNetworkDevice,
                        attachmentWasDisconnectedWithError error: Error) {
        status("Network disconnected: \(error.localizedDescription)")
    }
}

// FVPROV1 16746 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiZTVhZTI0NGMyYzM1MmYwZjI0MTYzYzMxYjcwYmVmMGUxODY3ZjBiYmU2Y2M1YWI3NjA5OGQ1Yjk5ZjE0OGNiZiIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2UvbmF0aXZlL21hY2hpbmVzL1dvcmtlci5zd2lmdCJ9LCJzaWduYXR1cmVzIjpbeyJrZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwicHVibGljX2tleV9oZXgiOiJhZGIzZTE3Y2QxMmY5NTZkMDA3MGUxNjYzZjUzMTUzN2ZjZWRmNzMwOGQwMTY1OGZlYTQ1NmZlZWE4ZjdmYmM1Iiwic2lnbmF0dXJlX2hleCI6IjIwY2M2NTQyZGQyZTZkZGRhYWMxYjEyMDZjMGI0ZGE3NWQ1MGY4Y2Q2M2VjMDdjNWY2MTA4MmRlZmQ2NzRlZjZmMDQ3NTdjNmYzZWI2ZWU4MzRiNDY1OGY5YjdmM2Q3MDViY2I1N2RlNjg2ZTMyZTY1ZWZjMjcwNjQ0YjE1NTAwIn1dfV0= FVPROV1-END
