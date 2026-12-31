import Darwin
import Dispatch
import Foundation

// Consumed only on the VZ owner's serial queue. Descriptor 5 is a private
// two-byte lifetime pipe back to the launcher. Never route it via guest logs.
final class CWSessionActivity {
    // The read-only Arch base starts a 135 s oneshot for short tests.
    // Supply its drop-in for this boot only; the launcher owns deadlines.
    static let bootOption = " systemd.set_credential_binary=systemd.unit-dropin.g0-run.service:"
        + Data("[Service]\nTimeoutStartSec=infinity\n".utf8).base64EncodedString()

    private var window = false
    private var graphics = false
    private var running = false
    private var ended = false
    private var expiry: DispatchWorkItem?

    func arm(start: Int, onTimeout: @escaping () -> Void) throws {
        var info = stat()
        guard fstat(5, &info) == 0, (info.st_mode & S_IFMT) == S_IFIFO,
              fcntl(5, F_SETFD, FD_CLOEXEC) == 0 else { throw HostFault.path }
        let item = DispatchWorkItem(block: onTimeout)
        expiry = item
        DispatchQueue.main.asyncAfter(deadline: .now() + .seconds(start), execute: item)
    }

    private func notify(_ phase: UInt8) {
        var value = phase
        while write(5, &value, 1) != 1 {
            if errno != EINTR { exit(1) }
        }
    }

    private func beginIfReady() {
        guard !ended && window && graphics && !running else { return }
        running = true
        expiry?.cancel()
        expiry = nil
        notify(1)
    }

    func launched() {
        window = true
        beginIfReady()
    }

    func completedFence() {
        guard !graphics else { return }
        graphics = true
        beginIfReady()
    }

    func exited() {
        guard !ended else { return }
        ended = true
        expiry?.cancel()
        expiry = nil
        notify(2)
    }
}
