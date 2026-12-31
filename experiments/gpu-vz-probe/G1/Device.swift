import Foundation
import Virtualization
import CryptoKit

func g1emit(_ event: String, _ fields: [String: Any] = [:]) {
    var fields = fields
    fields["event"] = event
    if let data = try? JSONSerialization.data(withJSONObject: fields, options: [.sortedKeys]) {
        FileHandle.standardOutput.write(data + Data([10]))
    }
}

final class GPUDevice: NSObject, VZCustomVirtioDeviceDelegate {
    let core = GPUCore()
    private var device: VZCustomVirtioDevice?
    private var ready = false
    private var epoch: UInt64 = 0
    private var scheduled: Set<UInt16> = []
    private var completed = 0, failures = 0, errorResponses = 0, fenced = 0, cursorCommands = 0
    private var commands: [UInt32: Int] = [:]
    private var exportBytes = 0
    private var exports = 0
    private var frontBuffer: GPUSnapshot?
    private var sampledDefault = false
    private var presented = 0, skippedSamples = 0
    private let directory: URL

    init(directory: URL) { self.directory = directory }
    func attach(_ device: VZCustomVirtioDevice) { self.device = device; device.delegate = self }

    func customVirtioDeviceDidAcceptDriverOk(_ device: VZCustomVirtioDevice) {
        guard let features = device.negotiatedFeatures,
              GPUFeatures.valid(low: features.subset0, high: features.subset1),
              let control = device.queue(at: 0), let cursor = device.queue(at: 1),
              control.queueSize > 0, control.queueSize <= 1024,
              cursor.queueSize > 0, cursor.queueSize <= 1024 else {
            failures += 1; g1emit("g1_features_rejected"); return
        }
        ready = true
        g1emit("g1_driver_ok", ["features_low": features.subset0, "features_high": features.subset1,
                                "control_size": control.queueSize, "cursor_size": cursor.queueSize,
                                "generation": epoch, "gpu_features": 0])
        drain(control, expected: epoch); drain(cursor, expected: epoch)
    }
    func customVirtioDevice(_ device: VZCustomVirtioDevice, didReceiveNotificationFor queue: VZVirtioQueue) {
        drain(queue, expected: epoch)
    }

    private func drain(_ queue: VZVirtioQueue, expected: UInt64) {
        guard ready, epoch == expected, let device, queue.queueIndex < 2 else { return }
        let start = DispatchTime.now().uptimeNanoseconds
        var count = 0
        while count < 8, DispatchTime.now().uptimeNanoseconds - start < 8_000_000,
              let element = queue.nextElement() {
            count += 1
            do {
                defer { element.returnToQueue() }
                let length = element.readBuffersAvailableByteCount
                guard length >= GPUWire.headerBytes, length <= GPUWire.maximumRequest else {
                    if element.writeBuffersAvailableByteCount >= GPUWire.headerBytes {
                        try element.write(GPUWire.header(GPUCode.invalidParameter.rawValue))
                    }
                    errorResponses += 1; continue
                }
                let request = try element.readBytes(withExactLength: length)
                let result = core.process(request, queue: Int(queue.queueIndex),
                    outputCapacity: element.writeBuffersAvailableByteCount,
                    readMemory: { address, length in
                        guard length > 0, length <= 32 * 1024 * 1024,
                              !address.addingReportingOverflow(UInt64(length)).overflow,
                              let mapping = device.guestMemoryMapping(atPhysicalAddress: address, length: length),
                              mapping.length == length, mapping.physicalAddress == address else {
                            throw GPUCode.invalidParameter
                        }
                        // No GPA mapping escapes this synchronous operation or survives reset.
                        return Data(bytes: mapping.mutableBytes, count: length)
                    }, flush: { try self.export($0) })
                if !result.response.isEmpty { try element.write(result.response) }
                completed += 1
                commands[result.command, default: 0] += 1
                if result.fenced { fenced += 1 }
                if queue.queueIndex == 1 { cursorCommands += 1 }
                if result.code.rawValue >= GPUCode.unspecified.rawValue { errorResponses += 1 }
                if completed <= 64 || result.code.rawValue >= GPUCode.unspecified.rawValue && errorResponses <= 64 {
                    g1emit("g1_queue_complete", ["queue": queue.queueIndex, "command": result.command,
                        "response": result.code.rawValue, "written": element.writtenByteCount,
                        "fence_after_operation": result.fenced, "generation": epoch])
                }
            } catch {
                failures += 1
                if failures <= 32 { g1emit("g1_queue_io_error", ["error": String(describing: error)]) }
                device.requestReset()
                return
            }
        }
        if count == 8 || DispatchTime.now().uptimeNanoseconds - start >= 8_000_000 {
            let index = queue.queueIndex
            if scheduled.insert(index).inserted {
                DispatchQueue.main.async { [weak self] in
                    guard let self else { return }
                    self.scheduled.remove(index)
                    self.drain(queue, expected: expected)
                }
            }
        }
    }

    private func export(_ snapshot: GPUSnapshot) throws {
        // Complete every offscreen CPU presentation before its response/fence.
        // Evidence sampling must not turn ordinary fbcon updates into device errors.
        guard snapshot.bytes.count <= 32 * 1024 * 1024 else { throw GPUCode.outOfMemory }
        frontBuffer = snapshot; presented += 1
        let isPatternMode = (snapshot.rect.width == 640 && snapshot.rect.height == 480)
            || (snapshot.rect.width == 800 && snapshot.rect.height == 600)
        if (!isPatternMode && sampledDefault) || exportBytes > 256 * 1024 * 1024 - snapshot.bytes.count {
            skippedSamples += 1; return
        }
        let digest = SHA256.hash(data: snapshot.bytes).map { String(format: "%02x", $0) }.joined()
        let name = "\(snapshot.rect.width)x\(snapshot.rect.height)"
        let metadata: [String: Any] = ["width": snapshot.rect.width, "height": snapshot.rect.height,
            "format": snapshot.format, "resource": snapshot.resource, "sha256": digest,
            "generation": epoch, "flush": exports + 1, "hardware_vulkan": false, "sampled_receipt": true]
        try G1Paths.write(snapshot.bytes, to: directory.appendingPathComponent("scanout.raw"), in: directory)
        let json = try JSONSerialization.data(withJSONObject: metadata, options: [.sortedKeys])
        try G1Paths.write(json, to: directory.appendingPathComponent("scanout.json"), in: directory)
        if name == "640x480" || name == "800x600" {
            try G1Paths.write(snapshot.bytes, to: directory.appendingPathComponent("scanout-\(name).raw"), in: directory)
            try G1Paths.write(json, to: directory.appendingPathComponent("scanout-\(name).json"), in: directory)
        }
        exportBytes += snapshot.bytes.count; exports += 1
        if !isPatternMode { sampledDefault = true }
        if exports <= 128 { g1emit("g1_scanout_committed", metadata) }
    }

    func customVirtioDeviceWillReset(_ device: VZCustomVirtioDevice) {
        ready = false; epoch += 1; core.reset(); frontBuffer = nil; sampledDefault = false; scheduled.removeAll()
        g1emit("g1_device_reset", ["generation": epoch])
    }
    func customVirtioDeviceWillStop(_ device: VZCustomVirtioDevice) { ready = false; epoch += 1 }
    func releaseAfterStop() {
        ready = false; epoch += 1; core.reset(); frontBuffer = nil; device = nil; scheduled.removeAll()
        g1emit("g1_host_summary", ["completed": completed, "failures": failures,
            "error_responses": errorResponses, "fenced": fenced, "cursor_commands": cursorCommands,
            "transfers": core.transfers, "flushes": core.flushes, "exports": exports,
            "memory_presentations": presented, "skipped_disk_samples": skippedSamples,
            "front_buffer_bytes_after_stop": frontBuffer?.bytes.count ?? 0,
            "export_bytes": exportBytes, "resource_bytes_after_stop": core.allocatedBytes,
            "backing_bytes_after_stop": core.backingBytes,
            "commands": commands.reduce(into: [String: Int]()) { $0[String(format: "0x%04x", $1.key)] = $1.value }])
    }
}

final class GPUProvider: NSObject, VZCustomVirtioDeviceConfigurationDelegate {
    let backend: GPUDevice
    init(directory: URL) { backend = GPUDevice(directory: directory) }
    func customVirtioConfiguration(_ configuration: VZCustomVirtioDeviceConfiguration,
                                   didCreateDevice device: VZCustomVirtioDevice) {
        backend.attach(device)
        g1emit("g1_device_created", ["device_id": configuration.deviceID, "queue_count": configuration.virtioQueueCount])
    }
    func append(to configuration: VZVirtualMachineConfiguration) {
        let gpu = VZCustomVirtioDeviceConfiguration()
        gpu.deviceID = 16; gpu.pciClassID = 3; gpu.pciSubclassID = 0; gpu.virtioQueueCount = 2
        var bytes = Data()
        for value: UInt32 in [0, 0, 1, 0] { GPUWire.append(value, to: &bytes) }
        gpu.deviceSpecificConfiguration = VZVirtioDeviceSpecificConfiguration(configurationData: bytes)
        gpu.provider = VZCustomVirtioDeviceDelegateProvider(deviceQueue: .main, delegate: self)
        configuration.customVirtioDevices.append(gpu)
    }
}
