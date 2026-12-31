import Foundation
import Virtualization
import Darwin

final class ProbeDevice: NSObject, VZCustomVirtioDeviceDelegate {
    private(set) var device: VZCustomVirtioDevice?
    private(set) var resets = 0
    private(set) var completed = 0
    private(set) var failures = 0
    private(set) var sharedCycles = 0
    private(set) var ramMappings = 0
    private(set) var rejected = 0
    private var generation = 0
    private var driverReady = false
    private var mapped = false
    private var busy = false
    private var needsResetUnmap = false
    private var pendingDelayed = 0
    private var backing: UnsafeMutableRawPointer?
    private let page = Int(getpagesize())

    func attach(_ device: VZCustomVirtioDevice) {
        self.device = device
        device.delegate = self
    }

    private func failure(_ operation: String, _ error: Error? = nil) {
        failures += 1
        emit("operation_failed", ["operation": operation, "error": String(describing: error)])
    }

    private func initializeShared() {
        guard driverReady, !mapped, !busy, let region = device?.sharedMemoryRegions.first else { return }
        guard SharedBounds.valid(offset: 0, size: UInt64(page), regionSize: region.size, page: UInt64(page)) else {
            failure("shared_bounds"); return
        }
        if backing == nil {
            let pointer = mmap(nil, page, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0)
            guard pointer != MAP_FAILED else { failure("mmap"); return }
            backing = pointer
        }
        let pointer = backing!
        memset(pointer, 0, page)
        Data("HOSTMAP!".utf8).withUnsafeBytes { pointer.copyMemory(from: $0.baseAddress!, byteCount: 8) }
        busy = true
        let expected = generation
        region.mapMemory(pointer, atOffset: 0, size: UInt64(page)) { error in
            self.busy = false
            guard error == nil else { self.failure("shared_map", error); return }
            self.mapped = true
            emit("shared_mapped", ["page_size": self.page, "region_size": region.size, "generation": self.generation])
            guard self.generation == expected, self.driverReady, !self.needsResetUnmap else {
                self.settleReset(); return
            }
            if let queue = self.device?.queue(at: 0) { self.drain(queue, generation: self.generation) }
        }
    }

    func customVirtioDeviceDidAcceptDriverOk(_ device: VZCustomVirtioDevice) {
        driverReady = true
        let features = device.negotiatedFeatures
        emit("driver_ok", ["features_low": features?.subset0 ?? 0, "features_high": features?.subset1 ?? 0,
                           "generation": generation, "queue_size": device.queue(at: 0)?.queueSize ?? 0])
        guard let features, LabFeatures.valid(low: features.subset0, high: features.subset1) else {
            failure("unexpected_features"); driverReady = false; return
        }
        initializeShared()
    }

    func customVirtioDevice(_ device: VZCustomVirtioDevice, didReceiveNotificationFor queue: VZVirtioQueue) {
        drain(queue, generation: generation)
    }

    private func drain(_ queue: VZVirtioQueue, generation expected: Int) {
        guard driverReady, mapped, generation == expected else { return }
        var budget = 64
        while budget > 0, let element = queue.nextElement() {
            budget -= 1
            do {
                let length = element.readBuffersAvailableByteCount
                guard queue.queueIndex == 0, length >= 32, length <= Request.maximumBytes,
                      element.writeBuffersAvailableByteCount >= length else { throw ProbeError.bounds }
                // Copy once before validation; guest-owned buffers may mutate concurrently.
                let request = try Request(element.readBytes(withExactLength: length))
                switch request.opcode {
                case 2:
                    guard let mapping = device?.guestMemoryMapping(atPhysicalAddress: request.address,
                                                                  length: Int(request.memoryLength)),
                          mapping.length == 16, mapping.physicalAddress == request.address else { throw ProbeError.bounds }
                    Data("G0-GUEST-RAM-OK!!".utf8).withUnsafeBytes {
                        mapping.mutableBytes.copyMemory(from: $0.baseAddress!, byteCount: 16)
                    }
                    ramMappings += 1
                    emit("guest_ram_written", ["address": request.address, "length": mapping.length])
                    finish(element, request: request)
                case 3:
                    guard mapped, !busy, let region = device?.sharedMemoryRegions.first,
                          let pointer = backing,
                          Data(bytes: pointer, count: 8) == Data("GUESTOK!".utf8) else { throw ProbeError.malformed }
                    busy = true
                    region.unmapMemory(atOffset: 0, size: UInt64(page)) { error in
                        guard error == nil else {
                            self.busy = false; self.failure("shared_unmap", error)
                            if self.generation == expected && self.driverReady { element.returnToQueue() }
                            return
                        }
                        self.mapped = false
                        emit("shared_unmapped", ["generation": self.generation])
                        guard self.generation == expected, self.driverReady, !self.needsResetUnmap else {
                            self.busy = false; self.settleReset(); return
                        }
                        Data("REMAPPED".utf8).withUnsafeBytes { pointer.copyMemory(from: $0.baseAddress!, byteCount: 8) }
                        region.mapMemory(pointer, atOffset: 0, size: UInt64(self.page)) { error in
                            self.busy = false
                            guard error == nil else {
                                self.failure("shared_remap", error)
                                if self.generation == expected && self.driverReady { element.returnToQueue() }
                                return
                            }
                            self.mapped = true
                            guard self.generation == expected, self.driverReady, !self.needsResetUnmap else {
                                self.settleReset(); return
                            }
                            self.sharedCycles += 1
                            emit("shared_remapped", ["generation": self.generation])
                            self.finish(element, request: request)
                        }
                    }
                case 4:
                    finish(element, request: request)
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.02) {
                        guard self.driverReady, self.generation == expected else { return }
                        emit("host_reset_requested")
                        self.device?.requestReset()
                    }
                case 5:
                    guard pendingDelayed < 8 else { throw ProbeError.bounds }
                    pendingDelayed += 1
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) {
                        defer { self.pendingDelayed -= 1 }
                        guard self.driverReady, self.generation == expected else {
                            emit("delayed_completion_cancelled", ["sequence": request.sequence]); return
                        }
                        self.finish(element, request: request)
                        emit("delayed_completion", ["sequence": request.sequence])
                    }
                default: finish(element, request: request)
                }
            } catch {
                rejected += 1
                emit("queue_request_rejected", ["reason": String(describing: error)])
                element.returnToQueue()
            }
        }
        if budget == 0 {
            DispatchQueue.main.async { self.drain(queue, generation: expected) }
        }
    }

    private func finish(_ element: VZVirtioQueueElement, request: Request) {
        defer { element.returnToQueue() }
        do {
            try element.write(request.data)
            completed += 1
            emit("queue_completed", ["sequence": request.sequence, "opcode": request.opcode,
                                     "bytes": element.writtenByteCount, "generation": generation])
        } catch { failure("queue_write", error) }
    }

    func customVirtioDeviceWillReset(_ device: VZCustomVirtioDevice) {
        resets += 1
        generation += 1
        driverReady = false
        needsResetUnmap = true
        emit("device_reset", ["generation": generation])
        settleReset()
    }

    private func settleReset() {
        guard needsResetUnmap, !busy else { return }
        if mapped, let region = device?.sharedMemoryRegions.first {
            busy = true
            region.unmapMemory(atOffset: 0, size: UInt64(page)) { error in
                self.busy = false
                guard error == nil else { self.failure("reset_unmap", error); return }
                self.mapped = false
                self.needsResetUnmap = false
                emit("reset_shared_unmapped")
                self.initializeShared()
            }
        } else {
            needsResetUnmap = false
            initializeShared()
        }
    }

    func customVirtioDeviceWillStop(_ device: VZCustomVirtioDevice) {
        driverReady = false
        generation += 1
        emit("device_will_stop")
    }

    // Called only after VZ confirms the VM stopped. Backing must outlive every mapping.
    func releaseAfterStop() {
        driverReady = false
        generation += 1
        if let backing { munmap(backing, page) }
        backing = nil
        device = nil
        mapped = false
        emit("host_summary", ["completed": completed, "resets": resets, "failures": failures,
                              "shared_cycles": sharedCycles, "ram_mappings": ramMappings, "rejected": rejected])
    }
}
