import AppKit

@main
enum Entry {
    @MainActor static func main() {
        signal(SIGPIPE, SIG_IGN)
        #if VM_QA
        let raw = VMQADriver.arguments(Array(CommandLine.arguments.dropFirst()))
        #else
        let raw = Array(CommandLine.arguments.dropFirst())
        #endif
        // Remove only the Linux run modifier, not any of the one-time media
        // arguments. The original grant parser still checks the complete token.
        var launch = raw
        let offlineFlag = "--linux-offline-v1"
        let offlineIndex = raw.firstIndex(of: offlineFlag)
        if let offlineIndex {
            guard raw.lastIndex(of: offlineFlag) == offlineIndex,
                  offlineIndex == 3 || (offlineIndex == 4 && raw[3] == "--linux-rosetta") else {
                ProtocolIO.report("failed", "Invalid Linux offline option position.")
                dispatchMain()
            }
            launch.remove(at: offlineIndex)
        }
        let selection: SelectedMedia.Grant?
        do { selection = try SelectedMedia.Grant.parse(launch) }
        catch {
            ProtocolIO.report("failed", error.localizedDescription)
            dispatchMain()
        }
        let args = selection != nil ? Array(launch.dropLast()) : launch
        let prepare = args.first == "--prepare"
        let run = args.first == "--run" || selection != nil
        let installer = run && args.count > 3 && args.last == "--installer"
        #if SURFACE_KIT
        let suffix = args.dropFirst(3).drop(while: { $0 != "--surface-viewer" })
        let viewer = run ? SurfaceOptions(suffix) : nil
        let viewerCount = viewer == nil ? 0 : suffix.count
        let kitUsage = " [--surface-viewer [--clipboard-text [--clipboard-png]] [--on-demand] [--audio-output] [[--bridge-media] --manual-start] (Linux run only, not with --installer)]"
        #else
        let viewer: SurfaceOptions? = nil
        let viewerCount = 0
        let kitUsage = ""
        #endif
        let prefix = args.dropFirst(3).dropLast(viewerCount)
        let tools = run && prefix.last == "--guest-tools"
        let diagnostics = run && prefix.last == "--windows-diagnostics"
        let options = Array(prefix.dropLast(installer || tools || diagnostics ? 1 : 0))
        let providers = ["--linux-rosetta", "--macos", "--windows-hvf", "--windows-tcg"]
        let linux = options.isEmpty || options == ["--linux-rosetta"]
        guard args == ["--probe"] || ((prepare || run) && args.count >= 3 &&
            (options.isEmpty || (options.count == 1 && providers.contains(options[0]))) &&
            (offlineIndex == nil || (run && linux && offlineIndex == 3 + options.count)) &&
            (!diagnostics || options == ["--windows-hvf"]) &&
            (!(tools || viewer != nil) || linux)) else {
            ProtocolIO.report("failed", "Usage: cocoa-way-vm --probe | (--prepare | --run) ABS_BUNDLE ID [--linux-rosetta | --macos | --windows-hvf | --windows-tcg] [--linux-offline-v1 (Linux run only)] [--installer | --guest-tools (Linux run only) | --windows-diagnostics (--windows-hvf disk run only)]" + kitUsage)
            dispatchMain()
        }
        // A QEMU session owns its own QMP loop and the parent pipe.
        if options.first == "--windows-hvf" || options.first == "--windows-tcg" {
            WindowsQEMU.execute(bundle: args[1], id: args[2],
                                arch: options.first == "--windows-hvf" ? "arm64" : "x86_64",
                                prepare: prepare, installer: installer, diagnostics: diagnostics, selection: selection)
        }
        if run { ProtocolIO.monitor(parent: getppid()) }
        Task.detached(priority: .userInitiated) {
            if args == ["--probe"] {
                ProtocolIO.probe()
                return
            }
            do {
                let host = try Host()
                let machine = try await Machine(bundle: args[1], id: args[2], host: host,
                                                prepare: prepare, installer: installer,
                                                macOS: options.first == "--macos",
                                                translation: options.first == "--linux-rosetta" ? "rosetta" : "native",
                                                linuxOffline: offlineIndex != nil,
                                                guestTools: tools, viewer: viewer, selection: selection)
                if prepare {
                    ProtocolIO.report("prepared", preparedInodes: machine.preparedInodes)
                } else {
                    await Worker.shared.adopt(machine)
                }
            } catch {
                ProtocolIO.report("failed", error.localizedDescription)
            }
        }

        // Do not initialize AppKit for probes, preparation, or failed preflight.
        while Worker.shared.machine == nil { CFRunLoopRun() }
        Worker.shared.run()
    }
}
