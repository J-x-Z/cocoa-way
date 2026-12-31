import Foundation
import Virtualization

// One queue, one serial owner (the VZ device delegate's main queue). Requests
// are snapped exactly once. A later guest edit cannot change the decoded size
// or swap a stream under a queued fence. No renderer pointer leaves submit().
final class VenusFIFO {
    static let limit = 8
    private static let stride = (GPUWire.maximumRequest + 15) & ~15
    private let arena = UnsafeMutableRawPointer.allocate(
        byteCount: VenusFIFO.limit * VenusFIFO.stride, alignment: 16)
    private var packets = [CWGPUPacket](repeating: CWGPUPacket(), count: limit)
    private var elements = [VZVirtioQueueElement?](repeating: nil, count: limit)
    private var count = 0
    private var written = 0
    private var next = 0

    var draining = false
    var pending = false
    private(set) var batches = 0
    private(set) var decoded = 0
    private(set) var plannedBytes = 0
    private(set) var peak = 0

    deinit { arena.deallocate() }

    func take(_ queue: VZVirtioQueue, remaining: Int) throws
        -> (VZVirtioQueueElement, CWGPUPacket, UnsafeMutableRawPointer)? {
        if next == count {
            try refill(queue, remaining: remaining)
            if count == 0 { return nil }
        }
        let packet = packets[next]
        let start = Int(packet.offset), size = Int(packet.length)
        guard let element = elements[next], packet.kind <= 3, start % 16 == 0,
              start <= written, size <= written - start, size >= 24,
              size <= GPUWire.maximumRequest, (packet.kind == 0) == (packet.command != 0x207),
              packet.kind != 3 || UInt64(packet.size) + 32 == UInt64(packet.length)
        else { throw GPUCode.invalidParameter }
        // The completion owns this element until returnToQueue, not the rest of the batch.
        elements[next] = nil
        next += 1
        if packet.kind == 3 { plannedBytes += Int(packet.size) }
        return (element, packet, arena + start)
    }

    private func refill(_ queue: VZVirtioQueue, remaining: Int) throws {
        guard remaining > 0, remaining <= Self.limit else { throw GPUCode.invalidParameter }
        next = 0
        count = 0
        written = 0
        var filled = 0
        defer {
            // A short read or a malformed arena must not publish a partial prefix.
            if count == 0 {
                for i in 0..<filled { elements[i] = nil }
                written = 0
            }
        }
        while filled < remaining, let item = queue.nextElement() {
            let size = item.readBuffersAvailableByteCount
            guard size >= 24, size <= GPUWire.maximumRequest else { throw GPUCode.invalidParameter }
            let start = (written + 15) & ~15
            try item.readBytes(intoBuffer: arena + start, exactLength: size)
            written = start + size
            elements[filled] = item
            packets[filled].offset = UInt32(start)
            packets[filled].length = UInt32(size)
            packets[filled].capacity = UInt32(clamping: item.writeBuffersAvailableByteCount)
            filled += 1
        }
        if filled == 0 { return }
        let n = UInt32(filled)
        guard cw_gpu_decode_v1(arena.assumingMemoryBound(to: UInt32.self), UInt32(written),
                               &packets, n, UInt32(queue.queueIndex)) == n else {
            throw GPUCode.invalidParameter
        }
        count = filled
        batches += 1
        decoded += count
        peak = max(peak, count)
    }
}

// FVPROV1 3514 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiYWQ0MzcyYTMwZjY1MGU0ZmQ1NDA1ODEwZGVmMDNjODc3Y2Q3YzNiNDQ3MTdmMzliYTJjZGMwYTEyZTZhNTc2NiIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2UvbmF0aXZlL2dyYXBoaWNzL3ZlbnVzL1ZlbnVzRklGTy5zd2lmdCJ9LCJzaWduYXR1cmVzIjpbeyJrZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwicHVibGljX2tleV9oZXgiOiJhZGIzZTE3Y2QxMmY5NTZkMDA3MGUxNjYzZjUzMTUzN2ZjZWRmNzMwOGQwMTY1OGZlYTQ1NmZlZWE4ZjdmYmM1Iiwic2lnbmF0dXJlX2hleCI6ImE2OWIyMjc3YzE2OTYzY2IwZTM1NWI0OWI2Yjk0YWQyZDAwNDhkNjJiMmFlZmM3NmQ0YWQxMzQzZDAwMGJhNzE1NWNhMWNlNGJjODJjMGZhZmQ1M2JmOGZjODNhMDU2NjkxNWY5OTk2Y2NhYTZkNDlhMTMwODRiOTZhMDIyYjBmIn1dfV0= FVPROV1-END
