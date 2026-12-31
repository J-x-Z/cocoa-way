import Foundation
import Virtualization

// G0-only standard Virtio-console transport, using the existing Linux IRQ driver.
final class ConsoleIRQ: NSObject, VZCustomVirtioDeviceDelegate {
    private var pendingRX: [VZVirtioQueueElement] = []
    private var pendingBytes = Data()
    private var ready = false
    private var epoch = 0
    private(set) var txBytes = 0
    private(set) var rxBytes = 0
    private(set) var failures = 0

    func customVirtioDeviceDidAcceptDriverOk(_ device: VZCustomVirtioDevice) {
        ready = true
        emit("console_irq_driver_ok", ["feature_low": device.negotiatedFeatures?.subset0 ?? 0,
                                       "feature_high": device.negotiatedFeatures?.subset1 ?? 0,
                                       "rx_queue_size": device.queue(at: 0)?.queueSize ?? 0])
    }
    func customVirtioDevice(_ device: VZCustomVirtioDevice, didReceiveNotificationFor queue: VZVirtioQueue) {
        guard ready else { return }
        var budget = 64
        while budget > 0, let element = queue.nextElement() {
            budget -= 1
            if queue.queueIndex == 0, queue.queueSize <= 1024, pendingRX.count < Int(queue.queueSize) {
                pendingRX.append(element)
            } else if queue.queueIndex == 1 {
                do {
                    let length = element.readBuffersAvailableByteCount
                    guard length > 0, length <= 4096, pendingBytes.count + length <= 65536 else { throw ProbeError.bounds }
                    pendingBytes.append(try element.readBytes(withExactLength: length))
                    txBytes += length
                    emit("console_irq_tx", ["bytes": length])
                } catch { failures += 1; emit("console_irq_error", ["error": String(describing: error)]) }
                element.returnToQueue()
            } else {
                failures += 1; element.returnToQueue()
            }
            flush()
        }
        if budget == 0 {
            let expected = epoch
            DispatchQueue.main.async {
                if self.epoch == expected { self.customVirtioDevice(device, didReceiveNotificationFor: queue) }
            }
        }
    }
    private func flush() {
        while !pendingBytes.isEmpty, !pendingRX.isEmpty {
            let element = pendingRX.removeFirst()
            let count = min(pendingBytes.count, element.writeBuffersAvailableByteCount)
            do {
                guard count > 0 else { throw ProbeError.bounds }
                try element.write(Data(pendingBytes.prefix(count)))
                pendingBytes.removeFirst(count)
                rxBytes += count
                emit("console_irq_rx", ["bytes": count])
            } catch { failures += 1; emit("console_irq_error", ["error": String(describing: error)]) }
            element.returnToQueue()
        }
    }
    func customVirtioDeviceWillReset(_ device: VZCustomVirtioDevice) {
        ready = false; epoch += 1; pendingRX.removeAll(); pendingBytes.removeAll()
    }
    func customVirtioDeviceWillStop(_ device: VZCustomVirtioDevice) {
        ready = false; epoch += 1; pendingRX.removeAll(); pendingBytes.removeAll()
        emit("console_irq_summary", ["tx_bytes": txBytes, "rx_bytes": rxBytes, "failures": failures])
    }
}
