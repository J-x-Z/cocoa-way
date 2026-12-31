import Foundation
import Virtualization
import Darwin

protocol G2HostProvider: AnyObject {
    func append(to configuration: VZVirtualMachineConfiguration)
    func stopped(_ done: @escaping () -> Void)
}

func g2emit(_ event: String, _ values: [String: Any] = [:]) {
    var values = values; values["event"] = event
    if let data = try? JSONSerialization.data(withJSONObject: values, options: [.sortedKeys]) {
        FileHandle.standardOutput.write(data + Data([10]))
    }
}

final class SharedLab: NSObject, VZCustomVirtioDeviceDelegate {
    private let ledger = try! MappingLedger()
    private var device: VZCustomVirtioDevice?
    private var pages: [UInt64: LabPage] = [:]
    private var metal: MetalLabProvider?
    private var gpuCompleted = 0
    private var ready = false, busy = false, stopping = false
    private var maps = 0, unmaps = 0, verified = 0, rejected = 0, failures = 0, replies = 0
    private var onStopped: (() -> Void)?
    init(metal: MetalLabProvider? = nil) { self.metal = metal; super.init() }
    func attach(_ device: VZCustomVirtioDevice) { self.device = device; device.delegate = self }
    private func reap() {
        for handle in Array(pages.keys) where !ledger.handles.contains(handle) {
            pages.removeValue(forKey: handle)
        }
        if stopping && ledger.stopped && ledger.pendingCount == 0, let callback = onStopped {
            guard LabAllocationCounts.shared.snapshot["allocations"] == 0 else {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.01) { self.reap() }; return
            }
            metal = nil
            onStopped = nil; device = nil
            g2emit("g2_lab_summary", ["maps": maps, "unmaps": unmaps, "verified": verified,
                "rejected": rejected, "failures": failures, "replies": replies,
                "resident_after_stop": ledger.residentCount, "pending_after_stop": ledger.pendingCount,
                "host_allocations_after_stop": pages.count, "gpu_completed": gpuCompleted,
                "gpu_pending_after_stop": ledger.gpuPendingCount, "backing_cleanup": LabAllocationCounts.shared.snapshot])
            callback()
        }
    }
    func customVirtioDeviceDidAcceptDriverOk(_ device: VZCustomVirtioDevice) {
        guard getpagesize() == 16384, let features = device.negotiatedFeatures,
              GPUFeatures.valid(low: features.subset0, high: features.subset1),
              let queue = device.queue(at: 0), queue.queueSize > 0, queue.queueSize <= 1024,
              let region = device.sharedMemoryRegions.first, region.regionID == 1, region.size == 65536 else {
            failures += 1; g2emit("g2_lab_setup_failed"); return
        }
        ready = true
        g2emit("g2_lab_driver_ok", ["device_id": 62, "region_id": region.regionID,
            "region_size": region.size, "host_page": getpagesize(), "generation": ledger.generation])
        drain(queue)
    }
    func customVirtioDevice(_ device: VZCustomVirtioDevice, didReceiveNotificationFor queue: VZVirtioQueue) { drain(queue) }
    private func finish(_ element: VZVirtioQueueElement, request: Data, status: UInt32, epoch: UInt64) {
        guard ready, !stopping, epoch == ledger.generation else {
            g2emit("g2_lab_reply_cancelled"); return
        }
        defer { element.returnToQueue() }
        var reply = request
        reply.replaceSubrange(28..<32, with: withUnsafeBytes(of: status.littleEndian) { Data($0) })
        do { try element.write(reply); replies += 1 }
        catch { failures += 1; g2emit("g2_lab_write_error", ["error": String(describing: error)]) }
    }
    private func drain(_ queue: VZVirtioQueue) {
        guard ready, !busy, !stopping, queue.queueIndex == 0 else { return }
        var count = 0
        while count < 8, !busy, let element = queue.nextElement() {
            count += 1
            let epoch = ledger.generation
            var request = Data(), created: UInt64?
            do {
                guard element.readBuffersAvailableByteCount == 32, element.writeBuffersAvailableByteCount >= 32 else { throw MapFault.bounds }
                request = try element.readBytes(withExactLength: 32)
                let decoded = try LabRequest(request, outputCapacity: element.writeBuffersAvailableByteCount)
                let id = decoded.id, logical = decoded.logical, seed = decoded.seed
                guard let region = device?.sharedMemoryRegions.first else { throw MapFault.state }
                switch decoded.opcode {
                case .map:
                    let handle = try ledger.create(id: id, bytes: UInt64(logical)); created = handle
                    let page = try LabPage(metal: metal)
                    pages[handle] = page
                    // Every 4 KiB object owns a zero-filled full host page; padding is never reused by another object.
                    try LabPattern.initialize(page.bytes, logical: logical, seed: seed)
                    let operation = try ledger.beginMap(handle, offset: decoded.offset)
                    busy = true
                    region.mapMemory(page.pointer, atOffset: operation.offset, size: operation.bytes) { error in
                        do {
                            let result = try self.ledger.settle(operation, success: error == nil)
                            if error == nil { self.maps += 1 } else { self.failures += 1 }
                            g2emit("g2_vz_map_callback", ["success": error == nil, "offset": operation.offset,
                                "logical": logical, "host_bytes": operation.bytes, "cancelled": result.cancelled,
                                "host_pointer": String(UInt(bitPattern: page.pointer)), "metal_backed": page.metalBuffer != nil])
                            if !result.cancelled { self.finish(element, request: request, status: result.replySuccess ? 0 : 1, epoch: epoch) }
                        } catch { self.failures += 1; g2emit("g2_ledger_callback_failed") }
                        self.busy = false; self.reap(); self.cleanup()
                        if let next = self.device?.queue(at: 0) { self.drain(next) }
                    }
                case .verify:
                    let handle = try ledger.handle(id: id)
                    let dimensions = try ledger.dimensions(handle)
                    guard ledger.canAccess(handle, offset: 0, bytes: UInt64(logical)),
                          dimensions.logical == UInt64(logical),
                          try ledger.mappedOffset(handle) == decoded.offset,
                          let page = pages[handle] else { throw MapFault.bounds }
                    if let metal {
                        let operation = try ledger.beginGPU(handle)
                        do {
                            try metal.advance(page, logical: logical, seed: seed, callbackQueue: .main) { result in
                                self.completeGPU(operation, result: result, element: element, request: request,
                                                 epoch: epoch, windowOffset: decoded.offset)
                            }
                        } catch {
                            _ = try ledger.settleGPU(operation, success: false)
                            throw error
                        }
                        busy = true
                    } else {
                        try LabPattern.verifyAndAdvance(page.bytes, logical: logical, seed: seed)
                        verified += 1
                        finish(element, request: request, status: 0, epoch: epoch)
                    }
                case .unmap:
                    let operation = try ledger.beginUnmap(ledger.handle(id: id))
                    busy = true
                    region.unmapMemory(atOffset: operation.offset, size: operation.bytes) { error in
                        do {
                            let result = try self.ledger.settle(operation, success: error == nil)
                            if error == nil { self.unmaps += 1 } else { self.failures += 1 }
                            g2emit("g2_vz_unmap_callback", ["success": error == nil, "cancelled": result.cancelled])
                            if !result.cancelled { self.finish(element, request: request, status: result.replySuccess ? 0 : 1, epoch: epoch) }
                        } catch { self.failures += 1 }
                        self.busy = false; self.reap(); self.cleanup()
                        if let next = self.device?.queue(at: 0) { self.drain(next) }
                    }
                case .retire:
                    try ledger.retire(ledger.handle(id: id)); reap(); cleanup()
                    finish(element, request: request, status: 0, epoch: epoch)
                }
            } catch {
                if let created { try? ledger.retire(created); reap() }
                rejected += 1
                g2emit("g2_lab_rejected", ["reason": String(describing: error)])
                if request.count == 32 { finish(element, request: request, status: 1, epoch: epoch) }
                else { element.returnToQueue() }
            }
        }
        if count == 8 { DispatchQueue.main.async { self.drain(queue) } }
    }
    private func completeGPU(_ operation: GPUOperation, result: Result<[String: Any], Error>,
                             element: VZVirtioQueueElement, request: Data, epoch: UInt64, windowOffset: UInt64) {
        do {
            let success: Bool
            switch result { case .success: success = true; case .failure: success = false }
            let settlement = try ledger.settleGPU(operation, success: success)
            switch result {
            case .success(var evidence):
                verified += 1; gpuCompleted += 1
                evidence["cancelled"] = settlement.cancelled
                evidence["handle"] = operation.handle; evidence["window_offset"] = windowOffset
                g2emit("g2_metal_completed", evidence)
            case .failure(let error):
                failures += 1
                g2emit("g2_metal_failed", ["error": String(describing: error)])
            }
            if !settlement.cancelled { finish(element, request: request, status: success ? 0 : 1, epoch: epoch) }
        } catch {
            failures += 1; g2emit("g2_ledger_callback_failed")
            return // A duplicate must not release the current operation's busy slot.
        }
        // The provider releases its delivery slot after this callback returns.
        DispatchQueue.main.async {
            self.busy = false; self.reap(); self.cleanup()
            if let next = self.device?.queue(at: 0) { self.drain(next) }
        }
    }
    private func cleanup() {
        guard !stopping, !busy, let region = device?.sharedMemoryRegions.first else { return }
        do {
            guard let operation = try ledger.nextCleanup() else { return }
            busy = true
            region.unmapMemory(atOffset: operation.offset, size: operation.bytes) { error in
                _ = try? self.ledger.settle(operation, success: error == nil)
                if error != nil { self.failures += 1; g2emit("g2_cleanup_quarantined") }
                self.busy = false; self.reap()
                if error == nil {
                    self.cleanup()
                    if let next = self.device?.queue(at: 0) { self.drain(next) }
                }
            }
        } catch { failures += 1 }
    }
    func customVirtioDeviceWillReset(_ device: VZCustomVirtioDevice) {
        ready = false; ledger.reset(); reap(); cleanup()
        g2emit("g2_lab_reset", ["generation": ledger.generation, "resident": ledger.residentCount])
    }
    func customVirtioDeviceWillStop(_ device: VZCustomVirtioDevice) { ready = false; stopping = true; ledger.reset() }
    func stopped(_ done: @escaping () -> Void) { ready = false; stopping = true; onStopped = done; ledger.confirmStopped(); reap() }
}

// Default ID16 stays 2D-only: no provider, feature bit or host-visible region.
final class BaselineGPU: NSObject, VZCustomVirtioDeviceDelegate {
    private let core: ID16Core
    private var ready = false
    private var busyQueues: Set<UInt16> = []
    private var epoch: UInt64 = 0
    private var failures = 0, completed = 0
    init(core: ID16Core = ID16Core()) { self.core = core; super.init() }
    func attach(_ device: VZCustomVirtioDevice) { device.delegate = self }
    func customVirtioDeviceDidAcceptDriverOk(_ device: VZCustomVirtioDevice) {
        guard let features = device.negotiatedFeatures, GPUFeatures.valid(low: features.subset0, high: features.subset1) else {
            failures += 1; return
        }
        ready = true; g2emit("g2_gpu_driver_ok", ["gpu_features": 0, "host_visible_regions": device.sharedMemoryRegions.count])
        for index: UInt16 in [0, 1] { if let queue = device.queue(at: index) { drain(device, queue, expected: epoch) } }
    }
    func customVirtioDevice(_ device: VZCustomVirtioDevice, didReceiveNotificationFor queue: VZVirtioQueue) { drain(device, queue, expected: epoch) }
    private func drain(_ device: VZCustomVirtioDevice, _ queue: VZVirtioQueue, expected: UInt64) {
        guard ready, !busyQueues.contains(queue.queueIndex), epoch == expected, queue.queueIndex < 2, queue.queueSize <= 1024 else { return }
        var count = 0
        while count < 8, !busyQueues.contains(queue.queueIndex), let element = queue.nextElement() {
            count += 1
            do {
                let length = element.readBuffersAvailableByteCount
                guard length >= 24, length <= GPUWire.maximumRequest else { throw MapFault.bounds }
                busyQueues.insert(queue.queueIndex)
                core.process(try element.readBytes(withExactLength: length), queue: Int(queue.queueIndex),
                    outputCapacity: element.writeBuffersAvailableByteCount, readMemory: { address, count in
                        guard let mapping = device.guestMemoryMapping(atPhysicalAddress: address, length: count), mapping.length == count else { throw MapFault.bounds }
                        return Data(bytes: mapping.mutableBytes, count: count)
                    }, completion: { [self] result in
                        guard ready, epoch == expected else { return }
                        if let result {
                            defer { element.returnToQueue() }
                            do { if !result.response.isEmpty { try element.write(result.response) }; completed += 1 }
                            catch { failures += 1; device.requestReset() }
                        }
                        if core.asynchronousResources {
                            DispatchQueue.main.async {
                                guard self.epoch == expected else { return }
                                self.busyQueues.remove(queue.queueIndex); self.drain(device, queue, expected: expected)
                            }
                        } else { busyQueues.remove(queue.queueIndex) }
                    })
            } catch { busyQueues.remove(queue.queueIndex); element.returnToQueue(); failures += 1; device.requestReset() }
        }
        if count == 8 { DispatchQueue.main.async { self.drain(device, queue, expected: expected) } }
    }
    func customVirtioDeviceWillReset(_ device: VZCustomVirtioDevice) { ready = false; busyQueues.removeAll(); epoch += 1; core.reset() }
    func customVirtioDeviceWillStop(_ device: VZCustomVirtioDevice) { ready = false; epoch += 1 }
    func stopped() { core.confirmStopped(); g2emit("g2_gpu_summary", ["completed": completed, "failures": failures,
        "resource_bytes": core.allocatedBytes, "pending_blob_operations": core.pendingCount]) }
}

final class G2Provider: NSObject, G2HostProvider, VZCustomVirtioDeviceConfigurationDelegate {
    let lab: SharedLab
    let gpu = BaselineGPU()
    init(metal: MetalLabProvider? = nil) { lab = SharedLab(metal: metal); super.init() }
    func customVirtioConfiguration(_ configuration: VZCustomVirtioDeviceConfiguration, didCreateDevice device: VZCustomVirtioDevice) {
        if configuration.deviceID == 62 { lab.attach(device) } else { gpu.attach(device) }
    }
    func append(to config: VZVirtualMachineConfiguration) {
        let lab = VZCustomVirtioDeviceConfiguration()
        lab.deviceID = 62; lab.pciClassID = 0xff; lab.pciSubclassID = 0; lab.virtioQueueCount = 1
        lab.sharedMemoryRegions = [VZVirtioSharedMemoryRegionConfiguration(regionID: 1, size: 65536)]
        lab.provider = VZCustomVirtioDeviceDelegateProvider(deviceQueue: .main, delegate: self)
        let gpu = VZCustomVirtioDeviceConfiguration()
        gpu.deviceID = 16; gpu.pciClassID = 3; gpu.pciSubclassID = 0x80; gpu.virtioQueueCount = 2
        var bytes = Data(); for word: UInt32 in [0, 0, 1, 0] { GPUWire.append(word, to: &bytes) }
        gpu.deviceSpecificConfiguration = VZVirtioDeviceSpecificConfiguration(configurationData: bytes)
        gpu.provider = VZCustomVirtioDeviceDelegateProvider(deviceQueue: .main, delegate: self)
        config.customVirtioDevices += [lab, gpu]
    }
    func stopped(_ done: @escaping () -> Void) { gpu.stopped(); lab.stopped(done) }
}
