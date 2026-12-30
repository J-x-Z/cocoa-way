#if SURFACE_KIT
import Darwin
import Foundation
import Virtualization

extension GuestChannel {
    /// Playback only. No capture stream, host input device or microphone.
    static func attachPlayback(to config: VZVirtualMachineConfiguration) throws {
        guard config.audioDevices.isEmpty else { throw POSIXError(.EBUSY) }
        let output = VZVirtioSoundDeviceOutputStreamConfiguration()
        output.sink = VZHostAudioOutputStreamSink()
        let sound = VZVirtioSoundDeviceConfiguration()
        sound.streams = [output]
        config.audioDevices = [sound]
    }

    static func surfacePorts(pointer: Bool = false, text: Bool = false) throws -> [GuestChannel] {
        guard !text || pointer else { throw POSIXError(.EINVAL) }
        let names = ["control", "input", "graphics"] + (pointer ? ["cursor"] : []) + (text ? ["clipboard"] : [])
        return try names.map { try GuestChannel("org.cocoaway.surface.\($0).v1") }
    }

    static func attachDisplay(to config: VZVirtualMachineConfiguration, text: Bool = false,
                              catalog: GuestChannel? = nil, controller: GuestChannel? = nil) throws -> [GuestChannel] {
        guard config.consoleDevices.isEmpty else { throw POSIXError(.EBUSY) }
        // The kit offers feedback. Three-port guests can still negotiate
        // without opening this fourth port.
        let channels = try surfacePorts(pointer: true, text: text)
        let console = VZVirtioConsoleDeviceConfiguration()
        for (index, channel) in channels.enumerated() { try channel.attach(console, at: index) }
        // The boot-scoped catalog is never handed to a viewer or replaced
        // with the display ports on viewer-rearm.
        try catalog?.attach(console, at: channels.count)
        if let controller {
            guard channels.count == 4, catalog != nil else { throw POSIXError(.EINVAL) }
            try controller.attach(console, at: channels.count + 1)
        }
        config.consoleDevices = [console]
        return channels
    }
}

private func check(_ code: Int32) throws {
    if code != 0 { throw POSIXError(POSIXErrorCode(rawValue: code) ?? .EIO) }
}

/// No environment inheritance, arbitrary guest arguments, or VM owner pipe
/// in the viewer. FD 8 is reserved for one local extension: a metrics
/// socket or the private managed-game staging file, never both.
func spawnDisplay(_ path: String, channels: [GuestChannel], arguments: [String],
                  auxiliary: Int32? = nil) throws -> pid_t {
    let pid = try spawnDisplay(path, descriptors: channels.map { $0.host.fileDescriptor },
                               arguments: arguments, auxiliary: auxiliary)
    for channel in channels { try? channel.host.close() }
    return pid
}

// Borrow only the ordered data descriptors. Their owners keep the VZ
// attachments/connections alive for the duration of the session.
func spawnDisplay(_ path: String, descriptors: [Int32], arguments: [String],
                  auxiliary: Int32? = nil) throws -> pid_t {
    guard path.hasPrefix("/"), (3...5).contains(descriptors.count),
          Set(descriptors).count == descriptors.count else { throw POSIXError(.EINVAL) }
    var actions: posix_spawn_file_actions_t?
    var attrs: posix_spawnattr_t?
    try check(posix_spawn_file_actions_init(&actions))
    defer { posix_spawn_file_actions_destroy(&actions) }
    try check(posix_spawnattr_init(&attrs))
    defer { posix_spawnattr_destroy(&attrs) }
    try check(posix_spawnattr_setflags(&attrs, Int16(POSIX_SPAWN_CLOEXEC_DEFAULT)))
    for fd in 0...2 {
        #if SURFACE_FIXTURE
        try check(posix_spawn_file_actions_addinherit_np(&actions, Int32(fd)))
        #elseif SURFACE_GTK_QA || CW_GAME_SESSION
        // Keep the worker's JSON stdout and control stdin private.
        // The viewer sends receipts to the supervising process via stderr.
        if fd == 0 {
            try check(posix_spawn_file_actions_addopen(&actions, 0, "/dev/null", O_RDONLY, 0))
        } else {
            try check(posix_spawn_file_actions_adddup2(&actions, STDERR_FILENO, Int32(fd)))
        }
        #else
        try check(posix_spawn_file_actions_addopen(&actions, Int32(fd), "/dev/null", O_RDWR, 0))
        #endif
    }
    // Stage all sources above the destinations: even a socketpair occupying
    // descriptors 3 and 4 must survive the first dup2 in the action list.
    var sources = [Int32]()
    defer { for fd in sources { close(fd) } }
    var ports = descriptors.enumerated().map { (Int32($0.offset + 3), $0.element) }
    if let auxiliary {
        guard auxiliary >= 3, !descriptors.contains(auxiliary) else { throw POSIXError(.EINVAL) }
        ports.append((8, auxiliary))
    }
    for (target, descriptor) in ports {
        let source = fcntl(descriptor, F_DUPFD_CLOEXEC, 9)
        guard source >= 0 else { throw POSIXError(.EBADF) }
        sources.append(source)
        try check(posix_spawn_file_actions_adddup2(&actions, source, target))
    }
    var argv: [UnsafeMutablePointer<CChar>?] = ([path] + arguments).map { strdup($0) }
    #if CW_GAME_SESSION
    let names = ["HOME", "CFFIXED_USER_HOME", "TMPDIR"]
    let values = names.compactMap { k in ProcessInfo.processInfo.environment[k].map { k + "=" + $0 } }
    guard values.count == names.count else { throw POSIXError(.EINVAL) }
    let env = (["LC_ALL=C"] + values).map { strdup($0) } + [nil]
    defer { argv.forEach { free($0) }; env.forEach { free($0) } }
    guard !argv.contains(where: { $0 == nil }), !env.dropLast().contains(where: { $0 == nil })
    else { throw POSIXError(.ENOMEM) }
    #else
    let env = [strdup("LC_ALL=C"), nil]
    defer { argv.forEach { free($0) }; free(env[0]) }
    guard !argv.contains(where: { $0 == nil }), env[0] != nil else { throw POSIXError(.ENOMEM) }
    #endif
    argv.append(nil)
    var pid: pid_t = 0
    try check(posix_spawn(&pid, path, &actions, &attrs, argv, env))
    return pid
}

// The three mandatory ports may be closed in any order. Include every
// optional port actually opened, and reject overlapping generations.
struct SurfaceGrant {
    private var opened: Set<Int> = []
    private var live: Set<Int> = []
    private var invalid = false
    var exitStatus: Int32?

    mutating func open(_ index: Int) {
        // A synchronous skip can finish on the data socket before VZ delivers
        // its OPEN notifications. These are first opens, not another grant.
        // Never admit a duplicate, or a new port once closing has begun.
        let pendingSkip = exitStatus == SurfaceSession.declined && live == opened
        if !opened.insert(index).inserted || (exitStatus != nil && !pendingSkip) { invalid = true }
        live.insert(index)
    }

    mutating func close(_ index: Int) {
        if live.remove(index) == nil { invalid = true }
    }

    var drained: Bool { live.isEmpty && opened.contains(0) }
    var released: Bool {
        guard let exitStatus, !invalid, drained else { return false }
        // A failed bridge may have closed the control port before it
        // could acquire the other lanes. No successful session may do so.
        return (exitStatus != 0 && exitStatus != SurfaceSession.declined)
            || opened.isSuperset(of: [0, 1, 2])
    }
}

// Each grant is single-use. Wait on the private control
// stream rather than a console message, polling the filesystem or starting
// a window at boot. The viewer consumes and validates the ready marker.
final class SurfaceSession {
    static let declined: Int32 = -2
    private let channels: [GuestChannel]
    private var ready: DispatchSourceRead?
    private var child: DispatchSourceProcess?
    private var pid: pid_t = 0
    private var stopped = false
    private var hasData = false
    private let complete: (Int32) -> Void
    private var offer: SurfaceOffer?
    private var failure: Int32 = -1
    var decision: SurfaceOfferDecision? { offer?.decision }
    var ticket: String? { decision?.ticket }
    private(set) var accepted = false

    var phase: String {
        if let offer { return offer.ticket == nil ? "waiting" : "offered" }
        return accepted ? "accepted" : "draining"
    }

    init(channels: [GuestChannel], manualStart: ((String) -> Void)? = nil,
         launch: @escaping () throws -> pid_t,
         complete: @escaping (Int32) -> Void) {
        precondition((3...5).contains(channels.count))
        self.channels = channels
        self.complete = complete
        let reader = DispatchSource.makeReadSource(fileDescriptor: channels[0].host.fileDescriptor, queue: .main)
        ready = reader
        if let manualStart {
            offer = SurfaceOffer(control: channels[0].host, notify: manualStart) { [weak self] in
                self?.withdraw()
            }
        }
        reader.setEventHandler { [weak self] in
            // A declined or withdrawn offer must not hand queued bytes to
            // the viewer while its cancellation handler is still pending.
            guard let self, !self.stopped, self.ready?.isCancelled == false else { return }
            if let offer = self.offer {
                offer.readable()
                return
            }
            // An EOF is readable too. Leave all bytes, including the first
            // byte of a fragmented marker, in place for the viewer.
            var byte: UInt8 = 0
            var count: Int
            repeat {
                count = recv(channels[0].host.fileDescriptor, &byte, 1, MSG_PEEK | MSG_DONTWAIT)
            } while count < 0 && errno == EINTR
            if count < 0 && errno == EAGAIN { return }
            self.hasData = count > 0
            self.ready?.cancel()
        }
        // dup2 transfers the FDs only after libdispatch relinquishes them.
        reader.setCancelHandler { [weak self, channels] in
            guard let self, !self.stopped else {
                channels.forEach { try? $0.host.close() }
                return
            }
            self.ready = nil
            do {
                guard self.hasData else { throw POSIXError(.EPIPE) }
                self.pid = try launch()
                let source = DispatchSource.makeProcessSource(identifier: self.pid, eventMask: .exit, queue: .main)
                self.child = source
                source.setRegistrationHandler { [weak self] in self?.observeExit() }
                source.setEventHandler { [weak self] in self?.observeExit() }
                source.activate()
            } catch {
                channels.forEach { try? $0.host.close() }
                self.complete(self.failure)
            }
        }
        reader.activate()
    }

    // Only the worker consumes the optional offer. Leave the following
    // device greeting and the normal CWT1 negotiation entirely to the viewer.
    func decide(_ command: String) -> Bool {
        guard !stopped, let offer, let allow = offer.answer(command) else { return false }
        self.offer = nil
        accepted = allow
        if !allow {
            failure = Self.declined
            ready?.cancel()
        }
        return true
    }

    func withdraw() {
        guard offer != nil else { return }
        offer = nil
        ready?.cancel()
    }

    // Only the owner queue reaps this child. SIGTERM asks the game viewer
    // to send a normal window close, not to tear down its pipes.
    #if CW_GAME_SESSION
    private var closeRequested = false
    func requestClose() -> Bool {
        dispatchPrecondition(condition: .onQueue(.main))
        guard !stopped, !closeRequested else { return false }
        observeExit()
        guard pid > 0, kill(pid, SIGTERM) == 0 else { return false }
        closeRequested = true
        return true
    }
    #endif

    // Watch and reap on one queue. There can be no PID reuse between
    // waitpid and stop, and a very short-lived viewer cannot lose its exit.
    private func observeExit() {
        guard pid > 0 else { return }
        var status: Int32 = 0
        var result: pid_t
        repeat { result = waitpid(pid, &status, WNOHANG) } while result < 0 && errno == EINTR
        guard result != 0 else { return }
        pid = 0
        child?.cancel()
        child = nil
        if !stopped { complete(result < 0 ? -1 : status) }
    }

    func stop() {
        guard !stopped else { return }
        stopped = true
        offer = nil
        ready?.cancel()
        if pid > 0 {
            let owned = pid
            pid = 0
            child?.cancel()
            child = nil
            kill(owned, SIGTERM)
            DispatchQueue.global().async {
                while waitpid(owned, nil, 0) < 0 && errno == EINTR {}
            }
        }
    }

    deinit { stop() }
}
#endif
