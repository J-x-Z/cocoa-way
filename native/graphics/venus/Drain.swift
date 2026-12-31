import Foundation
import Virtualization
import Darwin

final class VenusAddressSpace: BlobAddressSpace {
    private final class RegionOwner { var region: VZVirtioSharedMemoryRegion? }
    private let owner: RegionOwner
    private let boundary: BlobMapBoundary
    var granule: UInt64 { boundary.granule }
    var aperture: UInt64 { boundary.aperture }
    let cached = true
    var retainedCount: Int { boundary.retainedCount }
    var pendingCount: Int { boundary.pendingCount }
    var region: VZVirtioSharedMemoryRegion? { get { owner.region } set { owner.region = newValue } }
    init(profile: VenusGraphicsProfile) {
        let owner = RegionOwner(); self.owner = owner
        let limit = profile.aperture
        boundary = BlobMapBoundary(aperture: limit,
            map: { backing, offset, completion in
                guard let region = owner.region else { completion(false); return }
                region.mapMemory(backing.pointer, atOffset: offset, size: UInt64(backing.size)) { completion($0 == nil) }
            }, unmap: { offset, bytes, completion in
                guard let region = owner.region else { completion(false); return }
                region.unmapMemory(atOffset: offset, size: bytes) { completion($0 == nil) }
            }, trace: { g2emit($0, $1) })
    }
    func map(_ backing: OwnedBlobBacking, offset: UInt64, completion: @escaping (Bool) -> Void) {
        boundary.map(backing, offset: offset, completion: completion)
    }
    func unmap(offset: UInt64, bytes: UInt64, completion: @escaping (Bool) -> Void) {
        boundary.unmap(offset: offset, bytes: bytes, completion: completion)
    }
    func drainAfterVMStop(_ done: @escaping () -> Void) { boundary.drainAfterVMStop(done) }
}

// Compiled only for the isolated, offline game session provider.
final class VenusVZProvider: NSObject, G2HostProvider, VZCustomVirtioDeviceConfigurationDelegate, VZCustomVirtioDeviceDelegate {
    private let addressSpace: VenusAddressSpace
    let backend: VenusGuestBoundary
    private var device: VZCustomVirtioDevice?
    private var ready = false, epoch: UInt64 = 0
    private var streams = [VenusFIFO(), VenusFIFO()]
    var activity: CWSessionActivity?
#if CW_GAME_SESSION
    private var submitHistory = CWGPUSpan()
    private var ringBook = cw_venus_ring_book()
#endif
    private var failures = 0, replies = 0
    private var awaitingDriver = false
#if CW_AETHER
    private let decoder = "aether-1"
#else
    private let decoder = "portable-1"
#endif

    init(profile: VenusGraphicsProfile) throws {
        guard profile == .game else { throw GPUCode.invalidParameter }
        let space = VenusAddressSpace(profile: profile)
        addressSpace = space
        backend = try VenusGuestBoundary(addressSpace: space, maximumBytes: profile.budget)
        super.init()
        backend.owner.onQuiescent = { fields in
            var fields = fields
            fields["aliases"] = space.retainedCount; fields["alias_pending"] = space.pendingCount
            var info = mach_task_basic_info()
            var count = mach_msg_type_number_t(MemoryLayout.size(ofValue: info) / MemoryLayout<integer_t>.size)
            let status = withUnsafeMutablePointer(to: &info) { pointer in
                pointer.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
                    task_info(mach_task_self_, task_flavor_t(MACH_TASK_BASIC_INFO), $0, &count)
                }
            }
            fields["resident_bytes"] = status == KERN_SUCCESS ? info.resident_size : 0
            g2emit("g2_venus_renderer_quiescent", fields)
        }
        backend.trace = { g2emit($0, $1) }
        backend.onResetSettled = { [weak self] in
            guard let self else { return }
            self.streams = [VenusFIFO(), VenusFIFO()]
            if self.awaitingDriver, let device = self.device { self.acceptDriver(device) }
        }
    }
#if CW_GAME_SLOT
    func exportGameSlot() throws -> FileHandle {
        dispatchPrecondition(condition: .onQueue(.main))
        guard ready, !awaitingDriver, epoch == 0, failures == 0, device != nil,
              streams.allSatisfy({ !$0.pending && !$0.draining }),
              addressSpace.region?.regionID == 1, addressSpace.region?.size == addressSpace.aperture,
              addressSpace.retainedCount == 1, addressSpace.pendingCount == 0
        else { throw GPUCode.invalidResource }
        let slot = try backend.exportGameSlot()
        g2emit("g2_venus_slot_bound", ["resource": slot.resource, "bytes": OwnedBlobBacking.gameSlotBytes, "type": 3])
        return slot.file
    }
#endif
    func append(to configuration: VZVirtualMachineConfiguration) {
        let gpu = VZCustomVirtioDeviceConfiguration()
        gpu.deviceID = 16; gpu.pciClassID = 3; gpu.pciSubclassID = 0x80; gpu.virtioQueueCount = 2
        // Standard VIRGL, RESOURCE_BLOB, CONTEXT_INIT and BLOB_ALIGNMENT.
        gpu.mandatoryFeatures.subset0 |= VenusConfiguration.features
        gpu.sharedMemoryRegions = [VZVirtioSharedMemoryRegionConfiguration(regionID: 1, size: addressSpace.aperture)]
        gpu.deviceSpecificConfiguration = VZVirtioDeviceSpecificConfiguration(configurationData: VenusConfiguration.bytes)
        gpu.provider = VZCustomVirtioDeviceDelegateProvider(deviceQueue: .main, delegate: self)
        configuration.customVirtioDevices.append(gpu)
    }
    func customVirtioConfiguration(_ configuration: VZCustomVirtioDeviceConfiguration, didCreateDevice device: VZCustomVirtioDevice) {
        self.device = device; device.delegate = self
        addressSpace.region = device.sharedMemoryRegions.first
    }
    func customVirtioDeviceDidAcceptDriverOk(_ device: VZCustomVirtioDevice) {
        awaitingDriver = true
        acceptDriver(device)
    }
    private func acceptDriver(_ device: VZCustomVirtioDevice) {
        guard !backend.owner.closed, let features = device.negotiatedFeatures,
              VenusConfiguration.accepts(low: features.subset0, high: features.subset1),
              addressSpace.region?.regionID == 1, addressSpace.region?.size == addressSpace.aperture else {
            failures += 1; g2emit("g2_venus_driver_rejected"); return
        }
        awaitingDriver = false; ready = true
        g2emit("g2_venus_driver_ok", ["device_id": 16, "capset_id": 4, "region_id": 1,
            "region_bytes": addressSpace.aperture, "features_low": features.subset0,
            "blob_alignment": VenusConfiguration.alignment])
        for i: UInt16 in [0, 1] { if let q = device.queue(at: i) { drain(q) } }
    }
    func customVirtioDevice(_ device: VZCustomVirtioDevice, didReceiveNotificationFor queue: VZVirtioQueue) { drain(queue) }
    func customVirtioDeviceWillReset(_ device: VZCustomVirtioDevice) {
        endJournal()
        // Initial feature-negotiation reset has no Guest renderer context yet.
        if ready {
            ready = false; awaitingDriver = false; epoch += 1; streams = [VenusFIFO(), VenusFIFO()]
            backend.reset()
        }
    }
    func customVirtioDeviceWillStop(_ device: VZCustomVirtioDevice) { endJournal(); ready = false; awaitingDriver = false; epoch += 1 }
    func stopped(_ done: @escaping () -> Void) {
        endJournal()
        ready = false; awaitingDriver = false; epoch += 1
        var drained = false
        backend.waitForGPUAfterStop {
            self.addressSpace.drainAfterVMStop { self.backend.confirmStopped(); drained = true }
        }
        let deadline = DispatchTime.now().uptimeNanoseconds + 3_000_000_000
        func finish() {
            let counts = backend.owner.counts
            guard drained, addressSpace.retainedCount == 0, backend.owner.closed,
                  counts.resources == 0, counts.maps == 0, counts.pins == 0,
                  backend.blobs.pendingCount == 0 else {
                if DispatchTime.now().uptimeNanoseconds < deadline {
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.01, execute: finish)
                    return
                }
                g2emit("g2_venus_cleanup_debt", ["resources": counts.resources, "maps": counts.maps,
                    "pins": counts.pins, "pending": backend.blobs.pendingCount, "failures": backend.owner.failures,
                    "aliases": addressSpace.retainedCount, "alias_pending": addressSpace.pendingCount])
                return
            }
            addressSpace.region = nil; device = nil
            g2emit("g2_venus_summary", [
                "cw_decoder": decoder, "cw_sync_holds": backend.owner.syncHolds,
                "cw_submit_spans_ns": backend.owner.nativeSpans.pairsNS,
                "cw_between_spans_ns": backend.owner.betweenSpans.pairsNS,
                "cw_fence_checks": backend.owner.wakeChecks,
                "cw_fence_timeouts": backend.owner.wakeTimeouts,
                "cw_fence_sleeps": backend.owner.sleepRetries,
                "cw_decoded": streams.reduce(0) { $0 + $1.decoded },
                "cw_batches": streams.reduce(0) { $0 + $1.batches },
                "cw_peak": streams.map { $0.peak }.max() ?? 0,
                "cw_stream_bytes": streams.reduce(0) { $0 + $1.plannedBytes }, "replies": replies, "failures": failures + backend.owner.failures,
                "submissions": backend.owner.submissions, "gpu_context_fences": backend.owner.gpuCompletions,
                "peak_blob_bytes": backend.owner.peakBytes, "peak_blob_count": backend.owner.peakResources,
                "refused_slots": backend.owner.refusedSlots, "refused_bytes": backend.owner.refusedBytes,
                "refused_size": backend.owner.refusedSize,
                "native_opens": backend.owner.nativeOpens, "native_closes": backend.owner.nativeCloses,
                "actual_live_resets": 0,
                "aliases": addressSpace.retainedCount,
                "resources": counts.resources, "maps": counts.maps, "pins": counts.pins, "renderer_closed": true])
            if failures + backend.owner.failures == 0 { done() } else { exit(1) }
        }
        DispatchQueue.main.async(execute: finish)
    }
}

extension VenusVZProvider {
    // A synchronous return keeps draining here, not in a second queued task.
    // A deferred reply resumes the same FIFO. Never dispatch a later descriptor
    // past one whose fence, map or unmap has not been acknowledged.
    private func drain(_ queue: VZVirtioQueue) {
        let index = Int(queue.queueIndex), generation = epoch
        guard ready, index < streams.count else { return }
        let fifo = streams[index]
        guard !fifo.pending, !fifo.draining else { return }
        fifo.draining = true
        defer { fifo.draining = false }

        func resume() {
            DispatchQueue.main.async {
                guard self.ready, self.epoch == generation else { return }
                self.drain(queue)
            }
        }

        do {
            var remaining = VenusFIFO.limit
            while ready, epoch == generation, !fifo.pending, remaining > 0 {
                guard let (element, packet, address) = try fifo.take(queue, remaining: remaining) else { return }
                remaining -= 1
                // Control handlers may retain the packet across a mapping callback.
                let control = packet.kind == 0 ? Data(bytes: address, count: Int(packet.length)) : nil
#if CW_GAME_SESSION
                // Only borrow the private arena before dispatch. Keep the full
                // transport handle by value, never the payload or its address.
                let vn = packet.kind == 3 && packet.ring == 0 && packet.size != 24
                    ? cw_venus_ring_read(address + 32, packet.size) : cw_venus_ring_command()
#endif
                fifo.pending = true
                func finish(_ code: GPUCode, _ command: UInt32, _ fenced: Bool, controlReply: Data? = nil) {
                    guard self.ready, self.epoch == generation else { return }
                    do {
                        if let controlReply {
                            if !controlReply.isEmpty { try element.write(controlReply) }
                        } else if packet.capacity >= 24 {
                            // Only the copied descriptor survives a deferred fence. Write from
                            // local storage synchronously, before releasing the VZ element.
                            var entry = packet
                            var reply = CWGPUReply()
                            let length = cw_gpu_reply_v1(&entry, code.rawValue, &reply)
                            guard Int(length) == MemoryLayout<CWGPUReply>.size else { throw GPUCode.invalidParameter }
                            try element.writeBuffer(&reply, exactLength: Int(length))
                        }
                        element.returnToQueue()
                        self.replies += 1
                    } catch {
                        self.failures += 1; self.ready = false
                        return
                    }
                    let proof: (op: UInt32, ring: UInt32)?
#if CW_GAME_SESSION
                    if code == .ok, vn.op != 0 {
                        // Match by (context, original u64 handle), not destroy
                        // order. Zero is deliberately invalid to the receipt.
                        let token = cw_venus_ring_confirm(&self.ringBook, packet.context, vn)
                        proof = (vn.op, token)
                    } else {
                        proof = nil
                    }
#else
                    proof = nil
#endif
                    self.journal(code, command, fenced, packet, generation, control, proof)
                    fifo.pending = false
                    if !fifo.draining { resume() }
                }
                if let control {
#if CW_GAME_SESSION
                    // Mapping callbacks can be logged before the control reply.
                    flushSubmits()
#endif
                    backend.process(control, queue: index, capacity: Int(packet.capacity),
                        readMemory: { address, length in
                            guard length > 0, length <= 32 * 1024 * 1024,
                                  !address.addingReportingOverflow(UInt64(length)).overflow,
                                  let mapping = self.device?.guestMemoryMapping(atPhysicalAddress: address, length: length),
                                  mapping.length == length, mapping.physicalAddress == address
                            else { throw GPUCode.invalidParameter }
                            return Data(bytes: mapping.mutableBytes, count: length)
                        }, completion: { result in
                            if let result {
                                finish(result.code, result.command, result.fenced, controlReply: result.response)
                            }
                        })
                } else {
                    backend.submitPacket(packet, bytes: address) { code in
                        if let code { finish(code, packet.command, packet.flags & 1 != 0) }
                    }
                }
            }
            if ready, epoch == generation, !fifo.pending { resume() }
        } catch {
            failures += 1; ready = false
            g2emit("g2_venus_queue_failed", ["error": String(describing: error)])
        }
    }

    // The submit journal is ordered with other events on this queue. Avoid
    // Foundation boxing, dictionary sorting and a second Data for the LF.
    private func journal(_ status: GPUCode, _ command: UInt32, _ hasFence: Bool, _ packet: CWGPUPacket,
                         _ generation: UInt64, _ control: Data?, _ proof: (op: UInt32, ring: UInt32)?) {
#if CW_GAME_SESSION
        if command == 0x207 {
            var entry = packet
            let code = UInt32(status.rawValue)
            let fenced: UInt32 = hasFence ? 1 : 0
            let action = cw_gpu_span_v1(&submitHistory, &entry, generation, code, fenced)
            if status == .ok, packet.kind == 3, packet.ring == 1, packet.size != 0 {
                activity?.completedFence()
            }
            if action == 1 { return }
            if action == 2 {
                flushSubmits()
                if cw_gpu_span_v1(&submitHistory, &entry, generation, code, fenced) == 1 { return }
            }
        }
        flushSubmits()
        if status == .ok {
            if command == 0x203, let request = control, request.count == 32 {
                cw_venus_ring_forget(&ringBook, packet.context, GPUWire.u32(request, 24))
            } else if command == 0x201 {
                cw_venus_ring_forget(&ringBook, packet.context, 0)
            }
        }
#endif
        if command == 0x207, packet.length >= 32 {
            let extra = proof.map { entry -> String in
                let fields = ",\"vn_op\":\(entry.op),\"vn_ring\":\(entry.ring)"
#if CW_GAME_SESSION
                if entry.op == UInt32(CW_VN_CREATE) {
                    let id = cw_venus_ring_resource(&self.ringBook, packet.context, entry.ring)
                    return fields + ",\"vn_resource\":\(id)"
                }
#endif
                return fields
            } ?? ""
            let line = """
                {"code":\(status.rawValue),"command":519,"context":\(packet.context),"event":"g2_venus_reply","fenced":\(hasFence),"generation":\(generation),"request_bytes":\(packet.length),"ring":\(packet.ring),"submit_bytes":\(packet.size)\(extra)}\n
                """
            FileHandle.standardOutput.write(Data(line.utf8))
            return
        }
        var fields: [String: Any] = ["command": command, "code": status.rawValue,
            "fenced": hasFence, "generation": generation, "request_bytes": packet.length,
            "context": packet.context, "ring": packet.ring]
#if CW_GAME_SESSION
        if let request = control, request.count >= 32 {
            switch command {
            case 0x10c, 0x208, 0x209, 0x202, 0x203, 0x102:
                fields["resource"] = GPUWire.u32(request, 24)
                if command == 0x208, request.count == 40 {
                    fields["map_offset"] = GPUWire.u64(request, 32)
                }
            default: break
            }
        }
#endif
        if command == 0x10c, let request = control, request.count >= 56 {
            fields["blob_size"] = GPUWire.u64(request, 48)
            fields["blob_id"] = GPUWire.u64(request, 40)
            fields["blob_flags"] = GPUWire.u32(request, 32)
            fields["blob_mem"] = GPUWire.u32(request, 28)
        }
        g2emit("g2_venus_reply", fields)
    }

    private func endJournal() {
#if CW_GAME_SESSION
        flushSubmits()
        ringBook = cw_venus_ring_book()
#endif
    }

#if CW_GAME_SESSION
    private func flushSubmits() {
        let count = submitHistory.count
        guard count != 0 else { return }
        let lanes = withUnsafeBytes(of: &submitHistory.lanes) {
            Data($0.prefix(Int((count + 7) / 8))).base64EncodedString()
        }
        g2emit("g2_venus_span", ["context": submitHistory.context, "count": count, "lanes": lanes])
        submitHistory.count = 0
    }
#endif
}
