// Per-owner value snapshot, invalidated by every write to resources. An
// insertion in another context can also change Dictionary traversal order.
private struct VenusRingIndex {
    typealias Pin = (id: UInt32, blob: UInt64)
    typealias Table = [UInt32: (context: UInt32, blob: UInt64)]
    private var grouped: [UInt32: [Pin]]?
    private var ascending: [UInt32: [UInt32]] = [:]

    mutating func pins(_ resources: Table, context: UInt32) -> [Pin] {
        if grouped == nil {
            var rows: [UInt32: [Pin]] = [:]
            for (id, record) in resources {
                rows[record.context, default: []].append((id, record.blob))
            }
            grouped = rows
        }
        return grouped?[context] ?? []
    }

    // The provider and native async pin passes both require sorted IDs.
    // Do not retain empty contexts, provider uses, mappings or native pins.
    mutating func resourceIDs(_ resources: Table, context: UInt32) -> [UInt32] {
        if let ids = ascending[context] { return ids }
        var ids = pins(resources, context: context).map { $0.id }
        if !ids.isEmpty {
            ids.sort()
            ascending[context] = ids
        }
        return ids
    }
}

// The packet lives in a private host arena. Only the synchronous command
// decoder borrows its bytes. Flight ownership is by token and resource use.
extension VenusGuestBoundary {
    func submitPacket(_ packet: CWGPUPacket, bytes: UnsafeMutableRawPointer,
                      completion: @escaping (GPUCode?) -> Void) {
        guard !stopped else { completion(nil); return }
        let context = packet.context, ring = packet.ring, epoch = generation
        func reply(_ code: GPUCode) {
            guard epoch == self.generation, !self.stopped else { completion(nil); return }
            completion(code)
        }
        guard packet.kind >= 2 else { reply(.invalidParameter); return }
        guard contexts[context] != nil else { reply(.invalidContext); return }
        guard packet.kind == 3 else { reply(.invalidParameter); return }
        let stream = UnsafeMutableRawBufferPointer(start: bytes + 32, count: Int(packet.size))
        do {
            if asynchronousGPU && ring == 1 {
                guard flight == nil else { throw GPUCode.outOfMemory }
                var uses: [GPUOperation] = [], backings: [OwnedBlobBacking] = []
                do {
                    for id in owner.resourceIDs(context: context) {
                        let use = try blobs.beginProviderUse(id: id)
                        uses.append(use)
                        backings.append(try blobs.withProviderBacking(use) { $0 })
                    }
                } catch {
                    for use in uses { _ = try? blobs.finishProviderUse(use, success: false) }
                    throw error
                }
                flight = (uses, backings, { reply(.ok) })
                do { try owner.beginGPU(context: context, stream: stream) }
                catch {
                    generation += 1; stopped = true; lifecycle = .debt
                    trace("g2_venus_gpu_debt", ["phase": "begin", "pins": owner.counts.pins])
                    completion(nil); return
                }
                trace("g2_venus_gpu_pending", ["generation": generation, "token": owner.asyncToken,
                    "pins": owner.counts.pins, "maps": owner.counts.maps])
                onFlightStarted?()
                pollFlight()
            } else {
                try owner.submit(context: context, stream: stream, ring: ring)
                reply(.ok)
            }
        } catch let code as GPUCode { reply(code) }
        catch { reply(.unspecified) }
    }
}
