import Foundation

// The VZ boundary itself retains each real backing until successful unmap,
// independently of the wire ledger's namespace and asynchronous ACK lifetime.
final class BlobMapBoundary: BlobAddressSpace {
    enum Phase { case mapping, mapped, unmapping }
    private final class Entry {
        let serial: UInt64, offset: UInt64, backing: OwnedBlobBacking
        var phase = Phase.mapping
        init(serial: UInt64, offset: UInt64, backing: OwnedBlobBacking) {
            self.serial = serial; self.offset = offset; self.backing = backing
        }
    }
    let granule: UInt64 = 16384, aperture: UInt64, cached = true
    private let rawMap: (OwnedBlobBacking, UInt64, @escaping (Bool) -> Void) -> Void
    private let rawUnmap: (UInt64, UInt64, @escaping (Bool) -> Void) -> Void
    private let trace: (String, [String: Any]) -> Void
    private var entries: [UInt64: Entry] = [:]
    private var serial: UInt64 = 0
    private var draining = false, drainFailed = false
    private var drained: [() -> Void] = []
    var pendingCount: Int { entries.values.filter { $0.phase != .mapped }.count }
    var retainedCount: Int { entries.count }
    init(aperture: UInt64,
         map: @escaping (OwnedBlobBacking, UInt64, @escaping (Bool) -> Void) -> Void,
         unmap: @escaping (UInt64, UInt64, @escaping (Bool) -> Void) -> Void,
         trace: @escaping (String, [String: Any]) -> Void = { _, _ in }) {
        self.aperture = aperture; rawMap = map; rawUnmap = unmap; self.trace = trace
    }
    private func fields(_ entry: Entry, success: Bool) -> [String: Any] {
        ["serial": entry.serial, "offset": entry.offset, "bytes": entry.backing.size,
         "host_pointer": UInt(bitPattern: entry.backing.pointer), "aperture": aperture,
         "success": success, "retained": entries.count,
         "monotonic_ns": DispatchTime.now().uptimeNanoseconds]
    }
    func map(_ backing: OwnedBlobBacking, offset: UInt64, completion: @escaping (Bool) -> Void) {
        let bytes = UInt64(backing.size), pointer = UInt(bitPattern: backing.pointer)
        guard !draining, bytes > 0, bytes % granule == 0, offset % granule == 0,
              pointer % UInt(granule) == 0, !pointer.addingReportingOverflow(UInt(backing.size)).overflow,
              offset <= aperture, bytes <= aperture - offset, serial < UInt64.max,
              !entries.values.contains(where: { offset < $0.offset + UInt64($0.backing.size) && $0.offset < offset + bytes })
        else { trace("g2_venus_map_rejected", ["offset": offset, "bytes": bytes]); completion(false); return }
        serial += 1
        let token = serial
        entries[offset] = Entry(serial: token, offset: offset, backing: backing)
        trace("g2_venus_map_begin", fields(entries[offset]!, success: true))
        rawMap(backing, offset) { [self] success in
            guard let entry = entries[offset], entry.serial == token, entry.phase == .mapping else { return }
            entry.phase = .mapped
            if !success { entries.removeValue(forKey: offset) }
            trace("g2_venus_map_callback", fields(entry, success: success))
            completion(success)
            drain()
        }
    }
    func unmap(offset: UInt64, bytes: UInt64, completion: @escaping (Bool) -> Void) {
        guard let entry = entries[offset], entry.phase == .mapped, UInt64(entry.backing.size) == bytes
        else { completion(false); return }
        entry.phase = .unmapping
        let token = entry.serial
        trace("g2_venus_unmap_begin", fields(entry, success: true))
        rawUnmap(offset, bytes) { [self] success in
            guard let entry = entries[offset], entry.serial == token, entry.phase == .unmapping else { return }
            if success { entries.removeValue(forKey: offset) } else { entry.phase = .mapped }
            trace("g2_venus_unmap_callback", fields(entry, success: success))
            completion(success)
            if draining && !success { drainFailed = true }
            if success { drain() }
        }
    }
    // Called only after VZ has confirmed that this owned VM stopped. Do not
    // release aliases, or authorize backend teardown, before actual callbacks.
    func drainAfterVMStop(_ completion: @escaping () -> Void) {
        draining = true; drained.append(completion); drain()
    }
    private func drain() {
        guard draining, !drainFailed else { return }
        if entries.isEmpty {
            let completions = drained; drained.removeAll()
            for completion in completions { completion() }
            return
        }
        for entry in Array(entries.values) where entry.phase == .mapped {
            unmap(offset: entry.offset, bytes: UInt64(entry.backing.size)) { _ in }
        }
    }
}
