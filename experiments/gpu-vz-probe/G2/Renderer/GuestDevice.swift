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
    init(stockICD: Bool = false, profile: VenusGraphicsProfile? = nil) {
        let owner = RegionOwner(); self.owner = owner
        let limit = profile?.aperture ?? ((stockICD ? 2 : 1) * 1024 * 1024)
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

// Public VZ APIs only. Instantiated solely by the separately compiled,
// explicitly selected --venus-lab Host, never the default provider.
final class VenusVZProvider: NSObject, G2HostProvider, VZCustomVirtioDeviceConfigurationDelegate, VZCustomVirtioDeviceDelegate {
    private let addressSpace: VenusAddressSpace
    let backend: VenusGuestBoundary
    private var device: VZCustomVirtioDevice?
    private var ready = false, epoch: UInt64 = 0
    private let presentationLab: Bool
    private var presentationMaps: Set<UInt32> = []
    var presentationEpoch: UInt64? { ready && presentationLab ? epoch : nil }
    var presentationResources: [UInt32] { presentationMaps.sorted() }
    var measureSubmits = false
    private var ringTime = [UInt64](repeating: 0, count: 2)
    func takeSubmitTimes() -> [UInt64] {
        defer { ringTime = [0, 0] }
        return ringTime
    }
    private var busy: Set<UInt16> = []
    private var failures = 0, replies = 0
    private let resetLab: Bool
    private var awaitingDriver = false, resetRequested = false, actualLiveResets = 0
    private var gateReleased = false
    init(explicitLab: Bool, stockICD: Bool = false, profile: VenusGraphicsProfile? = nil,
         resetLab: Bool = false, faultOnly: Bool = false, resetArm: URL? = nil,
         presentationLab: Bool = false) throws {
        // Never grant the dual-swapchain budget to unrelated GPU experiments.
#if SURFACE_KIT
        guard !presentationLab, profile == .wayland720 || profile == .app1080 || profile == .game else {
            throw GPUCode.invalidParameter
        }
#else
        guard profile != .app1080, profile != .game, profile?.isBridge != true || presentationLab else { throw GPUCode.invalidParameter }
#endif
        guard explicitLab, (profile == nil || (stockICD && !resetLab && !faultOnly)),
              !presentationLab || profile == .single || profile == .singleHD || profile?.isBridge == true
        else { throw GPUCode.invalidParameter }
        self.presentationLab = presentationLab
        self.resetLab = resetLab
        let space = VenusAddressSpace(stockICD: stockICD, profile: profile); addressSpace = space
        backend = try VenusGuestBoundary(addressSpace: space,
            maximumBytes: profile?.budget ?? space.aperture, asynchronousGPU: resetLab)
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
            if faultOnly, let resetArm {
                let path = resetArm.deletingLastPathComponent().appendingPathComponent("fault-drained")
                let fd = open(path.path, O_CREAT | O_EXCL | O_NOFOLLOW | O_WRONLY | O_CLOEXEC, 0o600)
                if fd >= 0 { close(fd) }
            }
        }
        backend.trace = { g2emit($0, $1) }
        backend.onResetSettled = { [weak self] in
            guard let self else { return }
            self.busy.removeAll()
            if self.awaitingDriver, let device = self.device { self.acceptDriver(device) }
        }
        if resetLab {
            backend.onRetiredGPUReadback = { [weak self] backings in
                let pattern: [UInt8] = [0x95, 0xa1, 0x37, 0x6c]
                let matched = backings.filter { backing in
                    backing.size == 16384 && backing.bytes.enumerated().allSatisfy { index, byte in
                        byte == (index < 8192 ? pattern[index % 4] : 0xa5)
                    }
                }.count
                if matched != 1 { self?.failures += 1 }
                g2emit("g2_venus_retired_gpu_readback", ["matched": matched, "bytes": 16384])
            }
            backend.onFlightStarted = { [weak self] in
                guard let self, !self.resetRequested, let device = self.device else { return }
                self.resetRequested = true
                g2emit(faultOnly ? "g2_venus_fault_gate_pending" : "g2_venus_reset_requested", ["pins": self.backend.owner.counts.pins,
                    "aliases": space.retainedCount, "token": self.backend.owner.asyncToken])
                if !faultOnly { device.requestReset() }
                if let resetArm {
                    let fd = open(resetArm.path, O_CREAT | O_EXCL | O_NOFOLLOW | O_WRONLY | O_CLOEXEC, 0o600)
                    if fd < 0 { self.failures += 1; g2emit("g2_venus_reset_arm_failed") }
                    else { close(fd) }
                }
                if faultOnly {
                    g2emit("g2_venus_fault_armed", ["native_fence_status": self.backend.owner.nativeFenceStatus,
                        "pins": self.backend.owner.counts.pins, "aliases": space.retainedCount])
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) {
                        g2emit("g2_venus_fault_gate_observed", ["native_fence_status": self.backend.owner.nativeFenceStatus,
                            "pins": self.backend.owner.counts.pins, "aliases": space.retainedCount])
                        self.releaseGate()
                    }
                }
                DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) {
                    guard !self.gateReleased else { return }
                    self.failures += 1
                    g2emit("g2_venus_reset_gate_safety_release")
                    self.releaseGate()
                }
            }
        }
    }
    func append(to configuration: VZVirtualMachineConfiguration) {
        let gpu = VZCustomVirtioDeviceConfiguration()
        gpu.deviceID = 16; gpu.pciClassID = 3; gpu.pciSubclassID = 0x80; gpu.virtioQueueCount = 2
        // Standard VIRGL, RESOURCE_BLOB, CONTEXT_INIT and BLOB_ALIGNMENT.
        // This is an isolated acceptance-test profile, not production promotion.
        gpu.mandatoryFeatures.subset0 |= VenusLabConfiguration.features
        gpu.sharedMemoryRegions = [VZVirtioSharedMemoryRegionConfiguration(regionID: 1, size: addressSpace.aperture)]
        gpu.deviceSpecificConfiguration = VZVirtioDeviceSpecificConfiguration(configurationData: VenusLabConfiguration.bytes)
        gpu.provider = VZCustomVirtioDeviceDelegateProvider(deviceQueue: .main, delegate: self)
        configuration.customVirtioDevices.append(gpu)
    }
    func customVirtioConfiguration(_ configuration: VZCustomVirtioDeviceConfiguration, didCreateDevice device: VZCustomVirtioDevice) {
        self.device = device; device.delegate = self
        addressSpace.region = device.sharedMemoryRegions.first
    }
    func customVirtioDeviceDidAcceptDriverOk(_ device: VZCustomVirtioDevice) {
        awaitingDriver = true
        if resetLab && !backend.acceptingWork { return }
        acceptDriver(device)
    }
    private func acceptDriver(_ device: VZCustomVirtioDevice) {
        guard (resetLab || !backend.owner.closed), let features = device.negotiatedFeatures,
              VenusLabConfiguration.accepts(low: features.subset0, high: features.subset1),
              addressSpace.region?.regionID == 1, addressSpace.region?.size == addressSpace.aperture else {
            failures += 1; g2emit("g2_venus_driver_rejected"); return
        }
        awaitingDriver = false; ready = true
        g2emit("g2_venus_driver_ok", ["device_id": 16, "capset_id": 4, "region_id": 1,
            "region_bytes": addressSpace.aperture, "features_low": features.subset0,
            "blob_alignment": VenusLabConfiguration.alignment])
        for i: UInt16 in [0, 1] { if let q = device.queue(at: i) { drain(q) } }
    }
    func customVirtioDevice(_ device: VZCustomVirtioDevice, didReceiveNotificationFor queue: VZVirtioQueue) { drain(queue) }
    private func drain(_ queue: VZVirtioQueue) {
        guard ready, !busy.contains(queue.queueIndex), queue.queueIndex < 2 else { return }
        var count = 0
        while ready, count < 8, !busy.contains(queue.queueIndex), let element = queue.nextElement() {
            count += 1
            let generation = epoch
            do {
                let length = element.readBuffersAvailableByteCount
                guard length >= 24, length <= GPUWire.maximumRequest else { throw GPUCode.invalidParameter }
                let request = try element.readBytes(withExactLength: length)
                let start = measureSubmits ? DispatchTime.now().uptimeNanoseconds : 0
                busy.insert(queue.queueIndex)
                backend.process(request, queue: Int(queue.queueIndex), capacity: element.writeBuffersAvailableByteCount,
                    readMemory: { address, length in
                        guard length > 0, length <= 32 * 1024 * 1024,
                              !address.addingReportingOverflow(UInt64(length)).overflow,
                              let mapping = self.device?.guestMemoryMapping(atPhysicalAddress: address, length: length),
                              mapping.length == length, mapping.physicalAddress == address else { throw GPUCode.invalidParameter }
                        return Data(bytes: mapping.mutableBytes, count: length)
                    }) { result in
                        guard self.ready, self.epoch == generation, let result else { return }
                        if start != 0, result.command == 0x207, request[20] < 2 {
                            self.ringTime[Int(request[20])] += DispatchTime.now().uptimeNanoseconds - start
                        }
                        do { if !result.response.isEmpty { try element.write(result.response) }; element.returnToQueue(); self.replies += 1 }
                        catch { self.failures += 1; self.ready = false }
                        if self.presentationLab, result.code == .ok || result.code == .mapInfo,
                           [UInt32(0x208), 0x209, 0x102].contains(result.command) {
                            let id = GPUWire.u32(request, 24)
                            if result.command == 0x208 { self.presentationMaps.insert(id) }
                            else { self.presentationMaps.remove(id) }
                        }
                        var fields: [String: Any] = ["command": result.command, "code": result.code.rawValue,
                            "fenced": result.fenced, "generation": generation, "request_bytes": request.count,
                            "context": GPUWire.u32(request, 16), "ring": request[20]]
                        if result.command == 0x10c, request.count >= 56 {
                            fields["blob_size"] = GPUWire.u64(request, 48); fields["blob_id"] = GPUWire.u64(request, 40)
                            fields["blob_flags"] = GPUWire.u32(request, 32); fields["blob_mem"] = GPUWire.u32(request, 28)
                        }
                        if result.command == 0x207, request.count >= 32 { fields["submit_bytes"] = GPUWire.u32(request, 24) }
                        g2emit("g2_venus_reply", fields)
                        self.busy.remove(queue.queueIndex)
                        DispatchQueue.main.async { self.drain(queue) }
                    }
            } catch { failures += 1; ready = false; g2emit("g2_venus_queue_failed", ["error": String(describing: error)]) }
        }
        if count == 8 { DispatchQueue.main.async { self.drain(queue) } }
    }
    func customVirtioDeviceWillReset(_ device: VZCustomVirtioDevice) {
        // Initial feature-negotiation reset has no Guest renderer context yet.
        if ready {
            ready = false; awaitingDriver = false; epoch += 1; busy.removeAll(); presentationMaps.removeAll()
            if resetLab && backend.gpuPending {
                actualLiveResets += 1
                g2emit("g2_venus_actual_live_reset", ["pins": backend.owner.counts.pins,
                    "maps": backend.owner.counts.maps, "aliases": addressSpace.retainedCount,
                    "token": backend.owner.asyncToken, "generation": epoch,
                    "native_fence_status": backend.owner.nativeFenceStatus])
            }
            backend.reset()
            if resetLab && backend.gpuPending { releaseGate() }
        }
    }
    private func releaseGate() {
        guard !gateReleased else { return }; gateReleased = true
        let status = backend.owner.releaseTestGate()
        g2emit("g2_venus_gate_release", ["status": status, "actual_live_resets": actualLiveResets])
        if status != 0 { failures += 1 }
    }
    func customVirtioDeviceWillStop(_ device: VZCustomVirtioDevice) { ready = false; awaitingDriver = false; epoch += 1 }
    func stopped(_ done: @escaping () -> Void) {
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
            g2emit("g2_venus_summary", ["replies": replies, "failures": failures + backend.owner.failures,
                "submissions": backend.owner.submissions, "gpu_context_fences": backend.owner.gpuCompletions,
                "peak_blob_bytes": backend.owner.peakBytes,
                "native_opens": backend.owner.nativeOpens, "native_closes": backend.owner.nativeCloses,
                "actual_live_resets": actualLiveResets,
                "aliases": addressSpace.retainedCount,
                "resources": counts.resources, "maps": counts.maps, "pins": counts.pins, "renderer_closed": true])
            if failures + backend.owner.failures == 0 { done() } else { exit(1) }
        }
        DispatchQueue.main.async(execute: finish)
    }
}
