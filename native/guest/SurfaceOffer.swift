#if SURFACE_KIT
import Darwin
import Foundation

/// Consume exactly one pre-greeting frame. A completed frame cannot be
/// extended, even by a greeting in the same read.
struct SurfaceOfferFrame {
    #if CW_PANEL_CHOICES && arch(arm64) && !CW_GAME_SESSION && !SURFACE_GTK_QA && !VM_QA
    static let supportsChoices = true
    #else
    static let supportsChoices = false
    #endif
    static let limit = 11 + 1 + 8 * (1 + 48)
    private static let single = Array("CWT1_OFFER\n".utf8)
    private static let multiple = Array("CWT1_APPS1\n".utf8)
    enum Result: Equatable { case incomplete, invalid, single, choices([String]) }

    private var marker = [UInt8]()
    private var count = 0
    private var remaining = 0
    private var name = [UInt8]()
    private var names = [String]()
    private var result = Result.incomplete

    mutating func append(_ bytes: ArraySlice<UInt8>) -> Result {
        for byte in bytes {
            guard result == .incomplete, consume(byte) else {
                result = .invalid
                break
            }
        }
        return result
    }

    private mutating func consume(_ byte: UInt8) -> Bool {
        if marker.count < Self.single.count {
            marker.append(byte)
            if marker == Self.single { result = .single }
            return Self.single.starts(with: marker) || (Self.supportsChoices && Self.multiple.starts(with: marker))
        }
        if count == 0 {
            guard (1...8).contains(byte) else { return false }
            count = Int(byte)
        } else if remaining == 0 {
            guard (1...48).contains(byte) else { return false }
            remaining = Int(byte)
        } else {
            switch byte {
            case 48...57, 65...90, 97...122: break
            case 46, 95, 43, 45: if name.isEmpty { return false } // . _ + -
            default: return false
            }
            name.append(byte)
            remaining -= 1
            if remaining == 0 {
                let value = String(decoding: name, as: UTF8.self)
                guard !names.contains(where: { $0.lowercased() == value.lowercased() }) else { return false }
                names.append(value)
                name.removeAll(keepingCapacity: true)
                if names.count == count { result = .choices(names) }
            }
        }
        return true
    }
}

/// The private worker pipe carries only a ticket and, for a menu, an index.
/// Keep the legacy and menu approval bytes disjoint even for one entry.
struct SurfaceOfferDecision {
    let ticket: String
    let names: [String]?

    func response(to command: String) -> UInt8? {
        if command == "viewer-skip " + ticket { return 0 }
        guard let names else { return command == "viewer-start " + ticket ? 1 : nil }
        guard let index = names.indices.first(where: { command == "viewer-pick \(ticket) \($0)" })
        else { return nil }
        return 0x41 + UInt8(index)
    }
}

/// A single decision on the private control socket before CWT1.
final class SurfaceOffer {
    private let control: FileHandle
    private let notify: (String) -> Void
    private let withdraw: () -> Void
    private var frame = SurfaceOfferFrame()
    private var timer: DispatchWorkItem?
    private var expires = DispatchTime.distantFuture
    private(set) var decision: SurfaceOfferDecision?
    private var closed = false
    var ticket: String? { decision?.ticket }

    init(control: FileHandle, notify: @escaping (String) -> Void, withdraw: @escaping () -> Void) {
        self.control = control
        self.notify = notify
        self.withdraw = withdraw
    }

    private func arm(seconds: Int) {
        timer?.cancel()
        expires = .now() + .seconds(seconds)
        let item = DispatchWorkItem { [weak self] in
            guard let self, !self.closed else { return }
            if self.ticket != nil { _ = self.reply(0) }
            self.cancel()
        }
        timer = item
        DispatchQueue.main.asyncAfter(deadline: expires, execute: item)
    }

    func readable() {
        guard !closed else { return }
        // One extra byte detects a guest attempting to pipeline a greeting
        // before permission. No timer or wakeups while the port is idle.
        var bytes = [UInt8](repeating: 0, count: SurfaceOfferFrame.limit + 1)
        let n = recv(control.fileDescriptor, &bytes, bytes.count, MSG_DONTWAIT)
        if n < 0 && (errno == EAGAIN || errno == EINTR) { return }
        guard n > 0, decision == nil, DispatchTime.now() < expires else { return cancel() }
        let names: [String]?
        switch frame.append(bytes.prefix(n)) {
        case .invalid: return cancel()
        case .incomplete:
            if timer == nil { arm(seconds: 4) }
            return
        case .single: names = nil
        case .choices(let choices): names = choices
        }
        guard quiet() else { return cancel() }
        let ticket = String(UUID().uuidString.replacingOccurrences(of: "-", with: "").prefix(16))
        let proposal = SurfaceOfferDecision(ticket: ticket, names: names)
        decision = proposal
        arm(seconds: 240)
        notify(proposal.ticket)
    }

    func answer(_ command: String) -> Bool? {
        guard let byte = decision?.response(to: command) else { return nil }
        guard DispatchTime.now() < expires, quiet(), reply(byte) else {
            cancel()
            return nil
        }
        closeOffer()
        return byte != 0
    }

    private func quiet() -> Bool {
        var byte: UInt8 = 0
        return recv(control.fileDescriptor, &byte, 1, MSG_DONTWAIT | MSG_PEEK) < 0 && errno == EAGAIN
    }

    private func closeOffer() {
        closed = true
        decision = nil
        timer?.cancel()
    }

    private func cancel() {
        closeOffer()
        withdraw()
    }

    private func reply(_ value: UInt8) -> Bool {
        var byte = value
        return send(control.fileDescriptor, &byte, 1, MSG_DONTWAIT) == 1
    }

    deinit { timer?.cancel() }
}
#endif
