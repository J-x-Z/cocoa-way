#if SURFACE_KIT
import Darwin
import Foundation

/// A single decision on the private control socket before CWT1. A guest can
/// offer only its own preselected application, never a command for the Mac.
final class SurfaceOffer {
    private let control: FileHandle
    private let notify: (String) -> Void
    private let withdraw: () -> Void
    private var remaining = Data("CWT1_OFFER\n".utf8)
    private var timer: DispatchWorkItem?
    private var expires = DispatchTime.distantFuture
    private(set) var ticket: String?

    init(control: FileHandle, notify: @escaping (String) -> Void, withdraw: @escaping () -> Void) {
        self.control = control
        self.notify = notify
        self.withdraw = withdraw
    }

    private func arm(seconds: Int) {
        timer?.cancel()
        expires = .now() + .seconds(seconds)
        let item = DispatchWorkItem { [weak self] in
            guard let self else { return }
            if self.ticket != nil { _ = self.reply(false) }
            self.withdraw()
        }
        timer = item
        DispatchQueue.main.asyncAfter(deadline: expires, execute: item)
    }

    func readable() {
        // One extra byte detects a guest attempting to pipeline a greeting
        // before permission. No timer or wakeups while the port is idle.
        var bytes = [UInt8](repeating: 0, count: remaining.count + 1)
        let n = recv(control.fileDescriptor, &bytes, bytes.count, MSG_DONTWAIT)
        if n < 0 && (errno == EAGAIN || errno == EINTR) { return }
        guard n > 0, n <= remaining.count, remaining.starts(with: bytes.prefix(n)) else {
            return withdraw()
        }
        remaining.removeFirst(n)
        if remaining.isEmpty {
            // This protects against stale UI clicks, not peer authentication.
            let value = String(UUID().uuidString.replacingOccurrences(of: "-", with: "").prefix(16))
            ticket = value
            arm(seconds: 240)
            notify(value)
        } else if timer == nil {
            arm(seconds: 4)
        }
    }

    func answer(_ command: String) -> Bool? {
        guard let ticket else { return nil }
        let allow = command == "viewer-start " + ticket
        guard allow || command == "viewer-skip " + ticket else { return nil }
        var byte: UInt8 = 0
        guard DispatchTime.now() < expires,
              recv(control.fileDescriptor, &byte, 1, MSG_DONTWAIT | MSG_PEEK) < 0, errno == EAGAIN,
              reply(allow) else {
            withdraw()
            return nil
        }
        self.ticket = nil
        timer?.cancel()
        return allow
    }

    private func reply(_ allow: Bool) -> Bool {
        var byte: UInt8 = allow ? 1 : 0
        return send(control.fileDescriptor, &byte, 1, MSG_DONTWAIT) == 1
    }

    deinit { timer?.cancel() }
}
#endif
