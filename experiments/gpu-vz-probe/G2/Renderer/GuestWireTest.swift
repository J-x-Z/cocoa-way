import Foundation

enum GuestWireFault: Error { case failed(String) }
final class GuestWireAddressSpace: BlobAddressSpace {
    let granule: UInt64 = 16384, aperture: UInt64, cached = true
    init(aperture: UInt64 = 1024 * 1024) { self.aperture = aperture }
    weak var backing: OwnedBlobBacking?
    var unmap: ((Bool) -> Void)?
    func map(_ backing: OwnedBlobBacking, offset: UInt64, completion: @escaping (Bool) -> Void) {
        self.backing = backing; completion(offset == 0)
    }
    func unmap(offset: UInt64, bytes: UInt64, completion: @escaping (Bool) -> Void) { unmap = completion }
}
@main struct GuestWireTest {
    static var checks = 0
    static func check(_ value: @autoclosure () throws -> Bool, _ label: String) throws {
        guard try value() else { throw GuestWireFault.failed(label) }; checks += 1
    }
    static func header(_ command: UInt32, context: UInt32 = 0) -> Data {
        var data = GPUWire.header(command, flags: 1, fence: 123)
        data.replaceSubrange(16..<20, with: withUnsafeBytes(of: context.littleEndian) { Data($0) }); return data
    }
    static func run(_ backend: VenusGuestBoundary, _ data: Data, capacity: Int = 4096) throws -> GPUCompletion {
        var replies: [GPUCompletion?] = []
        backend.process(data, queue: 0, capacity: capacity, readMemory: { _, _ in Data() }) { replies.append($0) }
        guard replies.count == 1, let result = replies[0] else { throw GuestWireFault.failed("missing immediate response") }
        return result
    }
    static func mappingLifetimeChecks() throws {
        var maps: [(Bool) -> Void] = [], unmaps: [(Bool) -> Void] = []
        let boundary = BlobMapBoundary(aperture: 65536,
            map: { _, _, done in maps.append(done) }, unmap: { _, _, done in unmaps.append(done) })
        let counts = BlobAllocationCounts()
        var backing: OwnedBlobBacking? = try OwnedBlobBacking(size: 16384, counts: counts)
        weak var observer = backing
        var mapResults: [Bool] = [], unmapResults: [Bool] = []
        boundary.map(backing!, offset: 1) { mapResults.append($0) }
        boundary.map(backing!, offset: UInt64.max - 16383) { mapResults.append($0) }
        try check(mapResults == [false, false] && maps.isEmpty, "adapter rejects misalignment/overflow before raw VZ call")
        boundary.map(backing!, offset: 0) { mapResults.append($0) }
        boundary.map(backing!, offset: 0) { mapResults.append($0) }
        try check(mapResults == [false, false, false] && maps.count == 1, "overlap including pending map rejects")
        backing = nil
        try check(observer != nil && boundary.pendingCount == 1, "adapter directly retains backing while map pending")
        let mapCallback = maps.removeFirst(); mapCallback(true)
        try check(mapResults.last == true && boundary.retainedCount == 1 && boundary.pendingCount == 0,
                  "actual successful map lifetime retained beyond callback")
        boundary.unmap(offset: 0, bytes: 4096) { unmapResults.append($0) }
        try check(unmapResults == [false] && unmaps.isEmpty, "wrong unmap size rejects before raw API")
        boundary.unmap(offset: 0, bytes: 16384) { unmapResults.append($0) }
        try check(observer != nil && boundary.pendingCount == 1, "unmap callback pins real backing")
        unmaps.removeFirst()(false)
        try check(observer != nil && boundary.retainedCount == 1 && unmapResults == [false, false], "failed unmap retains cleanup debt")
        var drained = 0
        boundary.drainAfterVMStop { drained += 1 }
        try check(drained == 0 && unmaps.count == 1 && observer != nil, "VM-stop cleanup waits for real unmap retry")
        unmaps.removeFirst()(true)
        try check(drained == 1 && observer == nil && boundary.retainedCount == 0
                  && counts.snapshot["live"] == 0, "drain authorizes backend teardown only after backing unmap")
        mapCallback(true)
        try check(boundary.retainedCount == 0 && mapResults.count == 4, "duplicate late map callback cannot resurrect alias")
        boundary.drainAfterVMStop { drained += 1 }
        try check(drained == 2, "already-drained stop callback is delivered")
        observer = nil

        var pendingMaps: [(Bool) -> Void] = [], pendingUnmaps: [(Bool) -> Void] = []
        let pending = BlobMapBoundary(aperture: 65536,
            map: { _, _, done in pendingMaps.append(done) }, unmap: { _, _, done in pendingUnmaps.append(done) })
        var other: OwnedBlobBacking? = try OwnedBlobBacking(size: 16384, counts: counts)
        weak var otherObserver = other
        pending.map(other!, offset: 16384) { _ in }; other = nil
        var finished = false
        pending.drainAfterVMStop { finished = true }
        try check(!finished && pendingUnmaps.isEmpty && otherObserver != nil, "stop during pending map preserves exact backing")
        pendingMaps.removeFirst()(true)
        try check(!finished && pendingUnmaps.count == 1 && otherObserver != nil, "late map success drains rather than freeing early")
        pendingUnmaps.removeFirst()(true)
        try check(finished && otherObserver == nil && counts.snapshot["live"] == 0, "pending-map stop path fully drains")
        otherObserver = nil
    }
    static func main() throws {
        try mappingLifetimeChecks()
        let config = VenusLabConfiguration.bytes
        try check(config.count == 20 && GPUWire.u32(config, 12) == 1 && GPUWire.u32(config, 16) == 16384,
                  "standard config field at offset16 advertises actual 16KiB mapping granule")
        try check(VenusLabConfiguration.accepts(low: 0x30000039, high: 5), "standard alignment feature negotiation")
        try check(!VenusLabConfiguration.accepts(low: 0x30000019, high: 5), "missing alignment bit rejects")
        try check(!VenusLabConfiguration.accepts(low: 0x30000079, high: 5), "unimplemented feature bit rejects")
        try check(!VenusLabConfiguration.accepts(low: 0x39, high: 0), "missing VERSION_1 rejects")
        let space = GuestWireAddressSpace(), backend = try VenusGuestBoundary(addressSpace: space)
        try check(try run(backend, Data([0])).code == .invalidParameter, "short packet rejects without unsafe header read")
        var info = header(0x108); GPUWire.append(UInt32(0), to: &info); GPUWire.append(UInt32(0), to: &info)
        let capInfo = try run(backend, info)
        try check(capInfo.code == .capsetInfo && capInfo.response.count == 40 && GPUWire.u32(capInfo.response, 24) == 4
                  && GPUWire.u32(capInfo.response, 32) == 160, "actual native capset metadata")
        var caps = header(0x109); GPUWire.append(UInt32(4), to: &caps); GPUWire.append(UInt32(0), to: &caps)
        let actual = try run(backend, caps)
        try check(actual.code == .capset && Data(actual.response.dropFirst(24)) == backend.owner.capset,
                  "real renderer capset bytes, not placeholder")
        var context = header(0x200, context: 7)
        GPUWire.append(UInt32(4), to: &context); GPUWire.append(UInt32(4), to: &context)
        context.append(Data("test".utf8)); context.append(Data(count: 60))
        try check(try run(backend, context).code == .ok && backend.owner.counts.contexts == 1, "standard CTX_CREATE installs real renderer context")
        try check(try run(backend, context).code == .invalidContext, "duplicate context rejects")
        var create = header(0x10c, context: 7)
        for word: UInt32 in [11, 2, 1, 0] { GPUWire.append(word, to: &create) }
        GPUWire.append(UInt64(0), to: &create); GPUWire.append(UInt64(16384), to: &create)
        var misaligned = create
        misaligned.replaceSubrange(48..<56, with: withUnsafeBytes(of: UInt64(4096).littleEndian) { Data($0) })
        try check(try run(backend, misaligned).code == .invalidParameter && backend.owner.counts.resources == 0,
                  "negotiated alignment enforced before native allocation")
        try check(try run(backend, create).code == .ok && backend.owner.counts.resources == 1,
                  "standard blob-zero transport allocation really created by renderer")
        var map = header(0x208); GPUWire.append(UInt32(11), to: &map); GPUWire.append(UInt32(0), to: &map); GPUWire.append(UInt64(0), to: &map)
        try check(try run(backend, map).code == .mapInfo && space.backing != nil, "standard ID16 MAP_INFO over native backing")
        _ = space.backing?.bytes.initializeMemory(as: UInt8.self, repeating: 0xa5)
        // Fixed public command IDs from pinned venus-protocol 1.1.3 definitions.
        var stream = Data()
        for word: UInt32 in [178, 0] { GPUWire.append(word, to: &stream) }
        GPUWire.append(UInt64(1), to: &stream); GPUWire.append(UInt32(11), to: &stream)
        GPUWire.append(UInt64(0), to: &stream); GPUWire.append(UInt64(16384), to: &stream)
        GPUWire.append(UInt32(137), to: &stream); GPUWire.append(UInt32(1), to: &stream); GPUWire.append(UInt64(1), to: &stream)
        var submit = header(0x207, context: 7)
        var empty = submit
        empty.append(Data(count: 8))
        try check(try run(backend, empty).code == .invalidParameter, "no empty CPU submit")
        empty[20] = 1
        empty[4] = 2
        try check(try run(backend, empty).code == .invalidParameter, "no empty unfenced GPU submit")
        empty[4] = 3
        empty[28] = 1
        try check(try run(backend, empty).code == .invalidParameter, "no nonzero fence-only padding")
        empty[28] = 0
        empty.append(Data(count: 4))
        try check(try run(backend, empty).code == .invalidParameter, "no fence-only trailing bytes")
        GPUWire.append(UInt32(stream.count), to: &submit); GPUWire.append(UInt32(0), to: &submit); submit.append(stream)
        try check(try run(backend, submit).code == .ok && backend.owner.submissions == 1, "real SUBMIT_3D decoding and consumption fence")
        var retained = space.backing
        guard retained != nil else { throw GuestWireFault.failed("lost reply backing") }
        let reply = Data(retained!.bytes)
        try check(GPUWire.u32(reply, 0) == 137 && GPUWire.u32(reply, 4) == 0 && GPUWire.u64(reply, 8) == 1
                  && GPUWire.u32(reply, 16) >= 0x00401000, "renderer-written standard Vulkan version reply")
        var destroyed: [GPUCompletion?] = []
        backend.process(header(0x201, context: 7), queue: 0, capacity: 24, readMemory: { _, _ in Data() }) { destroyed.append($0) }
        try check(destroyed.count == 1 && destroyed[0]?.code == .ok && backend.owner.counts.contexts == 1
                  && backend.owner.counts.resources == 1 && space.unmap == nil,
                  "CTX_DESTROY retires Guest access without consuming global GEM resources")
        try check(try run(backend, submit).code == .invalidContext, "retired context cannot submit")
        try check(try run(backend, create).code == .invalidContext, "retired context cannot create blob")
        var unmap = header(0x209); GPUWire.append(UInt32(11), to: &unmap); GPUWire.append(UInt32(0), to: &unmap)
        var unmapped: [GPUCompletion?] = []
        backend.process(unmap, queue: 0, capacity: 24, readMemory: { _, _ in Data() }) { unmapped.append($0) }
        try check(unmapped.isEmpty, "global UNMAP ACK waits for actual map callback after context retirement")
        guard let complete = space.unmap else { throw GuestWireFault.failed("missing cleanup") }
        space.unmap = nil; complete(true)
        try check(unmapped.count == 1 && unmapped[0]?.code == .ok, "standard post-CTX_DESTROY UNMAP succeeds")
        var unref = header(0x102); GPUWire.append(UInt32(11), to: &unref); GPUWire.append(UInt32(0), to: &unref)
        try check(try run(backend, unref).code == .ok, "standard post-CTX_DESTROY UNREF succeeds")
        try withExtendedLifetime(retained) {
            try check(backend.owner.counts.resources == 1 && backend.owner.counts.contexts == 1,
                      "native allocator remains held by backing observer after global UNREF")
        }
        retained = nil
        try check(destroyed.count == 1 && destroyed[0]?.code == .ok && backend.owner.counts.contexts == 0
                  && backend.owner.counts.resources == 0 && backend.owner.counts.maps == 0,
                  "actual context destruction only after final native resource owner")
        try check(backend.owner.closed && backend.owner.nativeOpens == 1 && backend.owner.nativeCloses == 1,
                  "idle native renderer actually closes before VM stop")
        try check(try run(backend, context).code == .ok && backend.owner.nativeOpens == 2 && !backend.owner.closed,
                  "new Guest context reopens actual renderer and verifies capset")
        try check(try run(backend, header(0x201, context: 7)).code == .ok && backend.owner.closed
                  && backend.owner.nativeCloses == 2, "second idle native session actually closes")
        backend.confirmStopped()
        try check(backend.owner.closed && backend.owner.failures == 0, "renderer close after all standard context/resource work")
        let icd = try VenusGuestBoundary(addressSpace: GuestWireAddressSpace(aperture: 2 * 1024 * 1024), maximumBytes: 2 * 1024 * 1024)
        try check(try run(icd, context).code == .ok, "dedicated stock ICD context")
        var ring = create
        ring.replaceSubrange(48..<56, with: withUnsafeBytes(of: UInt64(147456).littleEndian) { Data($0) })
        try check(try run(icd, ring).code == .ok, "observed Mesa ring SHM fits")
        var icdReply = create
        icdReply.replaceSubrange(24..<28, with: withUnsafeBytes(of: UInt32(12).littleEndian) { Data($0) })
        icdReply.replaceSubrange(48..<56, with: withUnsafeBytes(of: UInt64(1048576).littleEndian) { Data($0) })
        try check(try run(icd, icdReply).code == .ok && icd.owner.counts.bytes == 1196032, "observed aggregate ring plus reply storage fits")
        var excess = icdReply
        excess.replaceSubrange(24..<28, with: withUnsafeBytes(of: UInt32(13).littleEndian) { Data($0) })
        try check(try run(icd, excess).code != .ok && icd.owner.counts.bytes == 1196032, "aggregate quota still rejects excess SHM")
        func blob(_ resource: UInt32, _ bytes: UInt64) -> Data {
            var result = create
            result.replaceSubrange(24..<28, with: withUnsafeBytes(of: resource.littleEndian) { Data($0) })
            result.replaceSubrange(48..<56, with: withUnsafeBytes(of: bytes.littleEndian) { Data($0) })
            return result
        }
        let commandBytes: UInt64 = 8 * 1024 * 1024
        try check(try run(icd, blob(13, commandBytes)).code != .ok, "stock ICD does not acquire graphics budget")
        icd.confirmStopped()
        try check(icd.owner.closed && icd.owner.failures == 0 && icd.owner.peakBytes == 1196032, "bounded stock transport actual native cleanup")
        let graphicsBytes = VenusGraphicsProfile.single.budget
        let graphics = try VenusGuestBoundary(addressSpace: GuestWireAddressSpace(aperture: graphicsBytes), maximumBytes: graphicsBytes)
        try check(try run(graphics, context).code == .ok, "opt-in graphics context")
        try check(try run(graphics, ring).code == .ok, "graphics ring SHM")
        try check(try run(graphics, blob(12, commandBytes + 16384)).code != .ok, "single blob quota rejects a larger command allocation")
        try check(try run(graphics, blob(12, commandBytes)).code == .ok, "graphics accepts the observed 8 MiB command allocation")
        let liveGraphicsBytes: UInt64 = 147456 + commandBytes
        try check(try run(graphics, blob(13, commandBytes)).code != .ok
            && graphics.owner.counts.bytes == liveGraphicsBytes, "graphics aggregate quota rejects exceeding 16 MiB")
        graphics.confirmStopped()
        try check(graphics.owner.closed && graphics.owner.failures == 0 && graphics.owner.peakBytes == liveGraphicsBytes,
                  "graphics command backing closes with the renderer")
        let hd = try VenusGuestBoundary(addressSpace: GuestWireAddressSpace(aperture: VenusGraphicsProfile.singleHD.aperture),
                                        maximumBytes: VenusGraphicsProfile.singleHD.budget)
        try check(try run(hd, context).code == .ok && run(hd, ring).code == .ok && run(hd, icdReply).code == .ok,
                  "full HD lab ring plus reply")
        try check(try run(hd, blob(13, commandBytes + 16384)).code != .ok, "full HD keeps 8 MiB single-blob cap")
        try check(try run(hd, blob(13, 8306688)).code == .ok && run(hd, blob(14, commandBytes)).code == .ok,
                  "full HD accepts one aligned surface plus a Mesa command allocation")
        try check(try run(hd, blob(15, 1048576)).code != .ok && hd.owner.counts.bytes == 17891328,
                  "32 MiB address space does not expand the 18 MiB allocation budget")
        hd.confirmStopped()
        try check(hd.owner.closed && hd.owner.failures == 0 && hd.owner.peakBytes == 17891328, "full HD backing released")
        try check(VenusGraphicsProfile.select("metal-vz-graphics-wsi-1-hd") == .single &&
                  VenusGraphicsProfile.select("metal-vz-graphics-present-bench-1-hd") == .singleHD,
                  "headless and single-buffer labs do not acquire Wayland budgets")
        for (suffix, size) in [("720", UInt64(3686400)), ("hd", UInt64(8306688))] {
            let profile = VenusGraphicsProfile.select("metal-vz-graphics-wayland-1-" + suffix)
            let wl = try VenusGuestBoundary(addressSpace: GuestWireAddressSpace(aperture: profile.aperture),
                                            maximumBytes: profile.budget)
            try check(try run(wl, context).code == .ok && run(wl, ring).code == .ok &&
                      run(wl, blob(12, commandBytes)).code == .ok && run(wl, blob(13, 1048576)).code == .ok,
                      "Wayland command and reply storage")
            try check(try run(wl, blob(14, commandBytes + 16384)).code != .ok, "Wayland keeps single-blob cap")
            for id: UInt32 in 14...17 {
                try check(try run(wl, blob(id, size)).code == .ok, "Wayland four-image budget")
            }
            let total = liveGraphicsBytes + 1048576 + 4 * size
            try check(try run(wl, blob(18, size)).code != .ok && wl.owner.counts.bytes == total,
                      "Wayland aggregate limit rejects fifth image")
            wl.confirmStopped()
            try check(wl.owner.closed && wl.owner.failures == 0 && wl.owner.peakBytes == total,
                      "Wayland allocations close")
            let bridge = VenusGraphicsProfile.select("metal-vz-graphics-present-wl-1-" + suffix)
            let imageBudget = bridge.budget - (bridge == .bridge1080 ? commandBytes : 0)
            try check(bridge.isBridge && bridge.aperture == profile.aperture &&
                      imageBudget >= total + size + 16384 && imageBudget < total + size * 2,
                      "bridge fits one staging slot, not two")
            let output = try VenusGuestBoundary(addressSpace: GuestWireAddressSpace(aperture: bridge.aperture),
                                                 maximumBytes: bridge.budget)
            try check(try run(output, context).code == .ok && run(output, blob(11, commandBytes + 16384)).code != .ok,
                      "staging profile preserves single-blob rejection")
            if bridge == .bridge1080 {
                try check(try run(output, ring).code == .ok && run(output, blob(12, commandBytes)).code == .ok &&
                          run(output, blob(13, 1048576)).code == .ok, "bridge command and reply storage")
                for id: UInt32 in 14...18 {
                    try check(try run(output, blob(id, size)).code == .ok, "four images and one staging slot")
                }
                try check(try run(output, blob(19, size)).code != .ok &&
                          run(output, blob(20, commandBytes)).code == .ok &&
                          run(output, blob(21, commandBytes)).code != .ok,
                          "allow one command pool rollover without another scanout image")
            }
            output.confirmStopped()
            try check(output.owner.closed && output.owner.failures == 0, "bridge renderer closed")
        }
        let pe = VenusGraphicsProfile.select("metal-vz-graphics-fex-solid-241")
        try check(pe == .peScene && pe.budget == 32 << 20 && pe.aperture == pe.budget &&
                  VenusGraphicsProfile.select("metal-vz-graphics-fex-veneer-242") == pe &&
                  VenusGraphicsProfile.select("metal-vz-graphics-fex-wine-240") == pe &&
                  VenusGraphicsProfile.select("metal-vz-graphics-fex-coast-235") == pe &&
                  VenusGraphicsProfile.select("metal-vz-graphics-fex-solid-241p") == .single &&
                  VenusGraphicsProfile.select("metal-vz-graphics-fex-thunk-232") == .single,
                  "only numbered PE scenes may reserve the larger FEX aperture")
        let game = VenusGraphicsProfile.select("metal-vz-graphics-app-play-rx-217")
        try check(game == .game && game.aperture == 256 << 20 && game.budget == 192 << 20 &&
                  VenusGraphicsProfile.select("metal-vz-graphics-app-play-217") == .game &&
                  VenusGraphicsProfile.select("metal-vz-graphics-app-play-one-224") == .game &&
                  VenusGraphicsProfile.select("metal-vz-graphics-app-play-two-225") == .game &&
                  VenusGraphicsProfile.select("metal-vz-graphics-app-play-rx-one-224") == .single &&
                  VenusGraphicsProfile.select("metal-vz-graphics-app-play-217x") == .single &&
                  VenusGraphicsProfile.select("metal-vz-graphics-app-play-hd-217") == .single,
                  "only game probes get the game budget")
        let bounded = try VenusGuestBoundary(addressSpace: GuestWireAddressSpace(aperture: game.aperture),
                                             maximumBytes: game.budget)
        try check(try run(bounded, context).code == .ok && run(bounded, blob(11, commandBytes + 16384)).code != .ok,
                  "game budget does not enlarge the command pool")
        bounded.confirmStopped()
        try check(bounded.owner.closed && bounded.owner.failures == 0, "game renderer released")
        let app = VenusGraphicsProfile.select("metal-vz-graphics-app-slot-hd-185")
        try check(app == .app1080 && !app.isBridge && app.aperture == 128 << 20 &&
                  VenusGraphicsProfile.select("metal-vz-graphics-app-hd-185") == app &&
                  VenusGraphicsProfile.select("metal-vz-graphics-app-slot-185") == .wayland720 &&
                  VenusGraphicsProfile.select("metal-vz-graphics-app-hd-185x") == .single,
                  "only the isolated HD application viewer gets the handover budget")
        let swap = try VenusGuestBoundary(addressSpace: GuestWireAddressSpace(aperture: app.aperture),
                                         maximumBytes: app.budget)
        try check(try run(swap, context).code == .ok && run(swap, ring).code == .ok &&
                  run(swap, blob(12, commandBytes)).code == .ok && run(swap, blob(13, 1048576)).code == .ok &&
                  run(swap, blob(14, commandBytes)).code == .ok, "command, reply and single app slot")
        for id: UInt32 in 15...22 {
            try check(try run(swap, blob(id, 8306688)).code == .ok, "overlapping HD swapchains")
        }
        try check(try run(swap, blob(23, 8306688)).code != .ok &&
                  run(swap, blob(24, commandBytes)).code == .ok &&
                  run(swap, blob(25, commandBytes)).code != .ok, "reserve for a single pool turnover")
        swap.confirmStopped()
        try check(swap.owner.closed && swap.owner.failures == 0, "HD app renderer released")
        let es = VenusGraphicsProfile.select("metal-vz-graphics-zink-145")
        try check(es == .zink && es.budget == 22 << 20 && es.aperture == 32 << 20 &&
                  VenusGraphicsProfile.select("metal-vz-graphics-zink-ra128-148") == .zink &&
                  VenusGraphicsProfile.select("metal-vz-graphics-zink-ra64-148") == .single &&
                  VenusGraphicsProfile.select("metal-vz-graphics-zink-145x") == .single,
                  "only the isolated ES lab gets a command-pool turnover budget")
        let zink = try VenusGuestBoundary(addressSpace: GuestWireAddressSpace(aperture: es.aperture),
                                          maximumBytes: es.budget)
        try check(try run(zink, context).code == .ok && run(zink, ring).code == .ok &&
                  run(zink, blob(12, commandBytes)).code == .ok &&
                  run(zink, blob(13, 5242880 + 32768)).code == .ok &&
                  zink.owner.counts.bytes == 13811712,
                  "Zink staging, texture and pool overlap")
        try check(try run(zink, blob(14, 1048576)).code != .ok &&
                  run(zink, blob(14, commandBytes)).code == .ok &&
                  run(zink, blob(15, commandBytes)).code != .ok &&
                  zink.owner.counts.bytes == 22200320, "only one full pool fits in the reserve")
        zink.confirmStopped()
        try check(zink.owner.closed && zink.owner.failures == 0, "Zink handover resources released")
        let resetSpace = GuestWireAddressSpace()
        let reset = try VenusGuestBoundary(addressSpace: resetSpace, asynchronousGPU: true)
        try check(try run(reset, context).code == .ok && run(reset, create).code == .ok, "reset boundary real context and SHM")
        var mapped: [GPUCompletion?] = []
        var mapping = header(0x208); GPUWire.append(UInt32(11), to: &mapping); GPUWire.append(UInt32(0), to: &mapping); GPUWire.append(UInt64(0), to: &mapping)
        reset.process(mapping, queue: 0, capacity: 32, readMemory: { _, _ in Data() }) { mapped.append($0) }
        try check(mapped.count == 1 && mapped[0]?.code == .mapInfo, "reset fixture actual native backing mapped")
        var settled = 0
        reset.onResetSettled = { settled += 1 }
        reset.reset()
        var rejected: [GPUCompletion?] = []
        reset.process(context, queue: 0, capacity: 24, readMemory: { _, _ in Data() }) { rejected.append($0) }
        try check(rejected.count == 1 && rejected[0] == nil && settled == 0 && resetSpace.backing != nil,
                  "new context suppressed while old actual backing awaits unmap")
        resetSpace.unmap?(false); resetSpace.unmap = nil
        try check(settled == 0 && reset.owner.counts.maps == 1, "failed reset unmap retains native debt")
        reset.blobs.retryCleanup()
        resetSpace.unmap?(true); resetSpace.unmap = nil
        let deadline = Date().addingTimeInterval(0.2)
        while settled == 0 && Date() < deadline { RunLoop.main.run(until: Date().addingTimeInterval(0.001)) }
        try check(settled == 1 && reset.owner.closed && reset.blobs.resourceCount == 0, "single reset finalization after real native release")
        try check(try run(reset, context).code == .ok, "context ID reuse only after reset drained")
        _ = try run(reset, header(0x201, context: 7)); reset.confirmStopped()
        print("PASS guest_wire checks=\(checks) submissions=\(backend.owner.submissions) contexts=0 resources=0 maps=0 closed=true actual_guest_execution=false vz_callbacks=false")
    }
}
