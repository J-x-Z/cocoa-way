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
                let start = measureSubmits ? DispatchTime.now().uptimeNanoseconds : 0
                // Control handlers may retain the packet across a mapping callback.
                let control = packet.kind == 0 ? Data(bytes: address, count: Int(packet.length)) : nil
                fifo.pending = true
                func finish(_ code: GPUCode, _ command: UInt32, _ fenced: Bool, controlReply: Data? = nil) {
                    guard self.ready, self.epoch == generation else { return }
                    if start != 0, command == 0x207, packet.ring < 2 {
                        self.ringTime[Int(packet.ring)] += DispatchTime.now().uptimeNanoseconds - start
                    }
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
                    if self.presentationLab, code == .ok || code == .mapInfo,
                       [UInt32(0x208), 0x209, 0x102].contains(command) {
                        if command == 0x208 { self.presentationMaps.insert(packet.size) }
                        else { self.presentationMaps.remove(packet.size) }
                    }
                    self.journal(code, command, fenced, packet, generation, control)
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
                         _ generation: UInt64, _ control: Data?) {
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
#endif
        if command == 0x207, packet.length >= 32 {
            let line = """
                {"code":\(status.rawValue),"command":519,"context":\(packet.context),"event":"g2_venus_reply","fenced":\(hasFence),"generation":\(generation),"request_bytes":\(packet.length),"ring":\(packet.ring),"submit_bytes":\(packet.size)}\n
                """
            FileHandle.standardOutput.write(Data(line.utf8))
            return
        }
        var fields: [String: Any] = ["command": command, "code": status.rawValue,
            "fenced": hasFence, "generation": generation, "request_bytes": packet.length,
            "context": packet.context, "ring": packet.ring]
        if command == 0x10c, let request = control, request.count >= 56 {
            fields["blob_size"] = GPUWire.u64(request, 48)
            fields["blob_id"] = GPUWire.u64(request, 40)
            fields["blob_flags"] = GPUWire.u32(request, 32)
            fields["blob_mem"] = GPUWire.u32(request, 28)
        }
        g2emit("g2_venus_reply", fields)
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
