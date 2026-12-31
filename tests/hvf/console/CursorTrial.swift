import Foundation
import QuartzCore

// Synthetic input -> first stable RAMFB accepted by the host view, on one
// monotonic clock. No clicks, screen recording, or guest clock subtraction.
@MainActor final class CursorTrial {
    typealias Emit = ([String], Bool) -> Void
    private struct Row: Encodable {
        let sequence: UInt64
        let enqueue: Double
        let received: Double
        var published: Double?
        var presented: Double?
    }
    private struct Report: Encodable {
        let kind = "coast-pointer-v1"
        let scope = "synthetic HID enqueue to view acceptance; optional exact-sequence Metal presentedTime; not physical input or scanout"
        let active: Bool
        let attempted: Int
        let missing: Int
        let rows: [Row]
        let error: String?
    }
    private let active: Bool
    private var step = -3
    private var now = 0.0
    private var latest: (sequence: UInt64, patches: [Data])?
    private var parked: [Data] = []
    private var states: [[Data]] = []
    private var rows: [Row] = []
    private var waiting: Int?
    private var emit: Emit?
    var done = false

    init(active: Bool) { self.active = active }

    func start(_ emit: @escaping Emit) {
        self.emit = emit
        advance()
    }

    func cancel() {
        if !done { finish("interrupted by other input") }
    }

    func receive(_ frame: BridgeSurface.Frame) {
        guard !done else { return }
        let stamp = CACurrentMediaTime()
        guard frame.width == 1280, frame.height == 800 else { finish("unexpected frame size"); return }
        let patches = [320, 960].map { x -> Data in
            var data = Data(capacity: 48 * 48 * 4)
            for y in 568..<616 {
                let start = y * frame.stride + (x - 8) * 4
                data.append(frame.pixels[start..<(start + 48 * 4)])
            }
            return data
        }
        latest = (frame.sequence, patches)
        if let slot = waiting, states[slot] == patches {
            let published = Double(frame.publishedNs) / 1e9
            rows.append(Row(sequence: frame.sequence, enqueue: now, received: stamp,
                            published: (now...stamp).contains(published) ? published : nil))
            waiting = nil
        }
    }

    func presented(_ sequence: UInt64, at stamp: Double) {
        guard !done, stamp.isFinite, let i = rows.lastIndex(where: { $0.sequence == sequence }),
              stamp >= rows[i].received, rows[i].presented == nil else { return }
        rows[i].presented = stamp
    }

    private func advance() {
        guard !done, let emit else { return }
        let line: String
        let delay: Double
        if step < 0 {
            if step == -2 {
                guard let initial = latest?.patches else { finish("missing calibration frame"); return }
                parked = initial
            } else if step == -1 {
                guard learn(0) else { finish("left cursor calibration failed"); return }
            }
            line = ["16384x8100", "8192x23593", "24576x23593"][step + 3]
            delay = 0.80
        } else {
            if step == 0 && !learn(1) { finish("right cursor calibration failed"); return }
            if step == 100 { finish(nil); return }
            let slot = step % 2
            guard latest?.patches == states[1 - slot], waiting == nil else {
                finish("motion or missed response; no stale matches accepted")
                return
            }
            line = slot == 0 ? "8192x23593" : "24576x23593"
            waiting = slot
            // Avoid locking a synthetic step to the 100 ms fallback grid.
            delay = 0.176 + Double((step * 37) % 89) / 1000.0
        }
        step += 1
        now = CACurrentMediaTime()
        emit(["POINTER move:" + line], active)
        DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in self?.advance() }
    }

    private func learn(_ i: Int) -> Bool {
        guard let patches = latest?.patches, parked[1-i] == patches[1-i] else { return false }
        let changed = zip(parked[i], patches[i]).reduce(0) { $0 + ($1.0 != $1.1 ? 1 : 0) }
        guard (45...4700).contains(changed) else { return false }
        states.append(patches)
        return true
    }

    private func finish(_ error: String?) {
        done = true
        emit = nil
        let report = Report(active: active, attempted: max(step, 0), missing: max(step, 0) - rows.count,
                            rows: rows, error: error)
        let name = "cursor-\(active ? "active" : "base")-\(UUID().uuidString).json"
        do {
            try JSONEncoder().encode(report).write(to: URL(fileURLWithPath: name), options: .withoutOverwriting)
            FileHandle.standardError.write(Data("Cursor trial: \(name) samples=\(rows.count) \(error ?? "complete")\n".utf8))
        } catch {
            FileHandle.standardError.write(Data("Cursor report write failed\n".utf8))
        }
    }
}
