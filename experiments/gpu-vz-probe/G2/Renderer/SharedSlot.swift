import Darwin
import Foundation
import Metal
import Virtualization

#if G2_VULKAN_SLOT
// Only the private work queue executes the command, never the VM thread.
// Retaining the buffer keeps its mmap alive until Vulkan releases its import.
private final class SlotCompute: @unchecked Sendable {
    private let pages: MTLBuffer
    private let handle: OpaquePointer
    init(_ allocation: MTLBuffer) throws {
        guard let vk = g2_slot_vk_open(allocation.contents(), allocation.length) else { throw HostFault.path }
        pages = allocation
        handle = vk
    }
    func apply() -> Int32 { g2_slot_vk_run(handle) }
    deinit { g2_slot_vk_close(handle) }
}
#endif

// A disposable, offline trial. One producer, one boot-scoped staging allocation,
// one credit. The guest owns the pixels until its message; only completion of
// the Metal check returns the credit. No descriptor ever arrives over vsock.
final class SharedSlotProbe: NSObject, VZVirtioSocketListenerDelegate {
    private static let bytes = 1 << 20, width = 640, height = 360
    private static let warm: UInt32 = 20, last: UInt32 = 200
    private let owner: VenusWireOwner
    private let device: MTLDevice
    private let pipeline: MTLComputePipelineState
    private let queue: MTLCommandQueue
    private let check: MTLBuffer
    private let copy: MTLBuffer
    private var alias: MTLBuffer?
#if G2_VULKAN_SLOT
    private var vk: SlotCompute?
    private let worker = DispatchQueue(label: "dev.cocoaway.slot.vulkan")
    private static let transform = true
#else
    private static let transform = false
#endif
    private var textures = [MTLTexture]()
    private let listener = VZVirtioSocketListener()
    private var channel: VZVirtioSocketConnection?
    private var reader: DispatchSourceRead?
    private var packet = Data()
    private var accepted = false, busy = false, stopped = false, failed = false
    private var id: UInt32 = 0, mode: UInt32 = 0, serial: UInt32 = 0
    private var epoch: UInt64 = 0
    private var samples = [[Sample](), [Sample]()]
    private struct Sample {
        let copy, vulkan, complete: UInt64
    }
    private static let shader = """
        #include <metal_stdlib>
        using namespace metal;
        kernel void verify(texture2d<uint, access::read> pixels [[texture(0)]],
                           constant uint &serial [[buffer(0)]],
                           device atomic_uint *bad [[buffer(1)]],
                           uint2 p [[thread_position_in_grid]]) {
            uint4 b = pixels.read(p);
            uint word = b.x | b.y << 8 | b.z << 16 | b.w << 24;
            uint expected = serial * 0x9e3779b9u ^ p.x * 0x01010101u ^ p.y * 0x00010101u;
            if (\(transform ? "true" : "false"))
                expected = (expected & 0xff00ff00u) | ((expected >> 16) & 255u) | ((expected & 255u) << 16);
            if (word != expected)
                atomic_fetch_min_explicit(bad, p.y * pixels.get_width() + p.x, memory_order_relaxed);
        }
        """

    init(owner: VenusWireOwner) throws {
        guard let device = MTLCreateSystemDefaultDevice(), device.hasUnifiedMemory,
              let queue = device.makeCommandQueue(),
              let check = device.makeBuffer(length: 4, options: .storageModeShared),
              let copy = device.makeBuffer(length: Self.bytes, options: .storageModeShared),
              let fn = try device.makeLibrary(source: Self.shader, options: nil).makeFunction(name: "verify")
        else { throw HostFault.path }
        self.device = device
        self.owner = owner
        self.queue = queue
        self.check = check
        self.copy = copy
        pipeline = try device.makeComputePipelineState(function: fn)
        super.init()
        listener.delegate = self
    }

    func start(_ socket: VZVirtioSocketDevice) {
        socket.setSocketListener(listener, forPort: 5072)
    }

    func listener(_ listener: VZVirtioSocketListener, shouldAcceptNewConnection incoming: VZVirtioSocketConnection,
                  from socketDevice: VZVirtioSocketDevice) -> Bool {
        guard !accepted, !stopped else { return false }
        let fd = dup(incoming.fileDescriptor)
        guard fd >= 0 else { return false }
        guard fcntl(fd, F_SETFD, FD_CLOEXEC) == 0, fcntl(fd, F_SETFL, O_NONBLOCK) == 0 else {
            close(fd); return false
        }
        accepted = true
        channel = incoming
        let events = DispatchSource.makeReadSource(fileDescriptor: fd, queue: .main)
        events.setCancelHandler { close(fd) }
        events.setEventHandler { [weak self] in self?.read(fd) }
        reader = events
        events.resume()
        return true
    }

    private func bind(_ resource: UInt32) throws {
        let file = try owner.exportAppSlot(expectedID: resource)
        defer { try? file.close() }
        var info = stat()
        guard fstat(file.fileDescriptor, &info) == 0, info.st_size == Self.bytes,
              let pages = mmap(nil, Self.bytes, PROT_READ | PROT_WRITE, MAP_SHARED, file.fileDescriptor, 0),
              pages != MAP_FAILED else { throw HostFault.path }
        // A duplicate host mapping, not a borrowed VMM pointer. The command
        // buffer retains the texture (and pages) even if the guest goes away.
        guard let buffer = device.makeBuffer(bytesNoCopy: pages, length: Self.bytes, options: .storageModeShared,
                                              deallocator: { ptr, count in munmap(ptr, count) }) else {
            munmap(pages, Self.bytes); throw HostFault.path
        }
        let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rgba8Uint, width: Self.width,
                                                                  height: Self.height, mipmapped: false)
        descriptor.storageMode = .shared
        descriptor.usage = .shaderRead
        guard buffer.contents() == pages else { throw HostFault.path }
        for backing in [buffer, copy] {
            guard let texture = backing.makeTexture(descriptor: descriptor, offset: 0, bytesPerRow: Self.width * 4),
                  texture.buffer === backing else { throw HostFault.path }
            textures.append(texture)
        }
        alias = buffer
#if G2_VULKAN_SLOT
        vk = try SlotCompute(buffer)
#endif
        id = resource
        epoch = owner.allocationEpoch
    }

    private func read(_ fd: Int32) {
        guard !stopped else { return }
        var bytes = [UInt8](repeating: 0, count: 16)
        let count = recv(fd, &bytes, 16 - packet.count, 0)
        if count < 0 && (errno == EAGAIN || errno == EINTR) { return }
        if count == 0 && serial == Self.last && !busy && packet.isEmpty {
            disconnect()
            return
        }
        guard count > 0, !busy, serial < Self.last else { return fail("stream") }
        packet.append(contentsOf: bytes.prefix(count))
        guard packet.count == 16 else { return }
        let resource = GPUWire.u32(packet, 4), next = GPUWire.u32(packet, 8), path = GPUWire.u32(packet, 12)
        guard GPUWire.u32(packet, 0) == 0x31425743, next == serial + 1, resource > 0, path <= 1
        else { return fail("message") }
        if serial == 0 {
            mode = path
            do { try bind(resource) } catch { return fail("map: \(error)") }
        }
        guard path == mode, resource == id, owner.ownsSlot(id, epoch: epoch) else { return fail("allocation") }
        busy = true
        let start = DispatchTime.now().uptimeNanoseconds
#if G2_VULKAN_SLOT
        guard let vk else { return fail("import") }
        worker.async { [weak self] in
            let result = vk.apply()
            let done = DispatchTime.now().uptimeNanoseconds
            DispatchQueue.main.async { [weak self] in
                guard let self, !self.stopped else { return }
                guard result == 0 else { return self.fail("Vulkan: \(result)") }
                self.consume(next, start: start, vulkan: done - start)
            }
        }
#else
        consume(next, start: start, vulkan: 0)
#endif
    }

    private func consume(_ next: UInt32, start: UInt64, vulkan: UInt64) {
        guard owner.ownsSlot(id, epoch: epoch), let alias, let command = queue.makeCommandBuffer(),
              let encoder = command.makeComputeCommandEncoder() else { return fail("allocation") }
        let route = [0, 1, 1, 0][Int(serial % 4)]
        check.contents().storeBytes(of: UInt32.max, as: UInt32.self)
        let copyStart = DispatchTime.now().uptimeNanoseconds
        if route == 1 { memcpy(copy.contents(), alias.contents(), Self.width * Self.height * 4) }
        let copied = route == 1 ? DispatchTime.now().uptimeNanoseconds - copyStart : 0
        var token = next
        encoder.setComputePipelineState(pipeline)
        encoder.setTexture(textures[route], index: 0)
        encoder.setBytes(&token, length: 4, index: 0)
        encoder.setBuffer(check, offset: 0, index: 1)
        encoder.dispatchThreads(MTLSize(width: Self.width, height: Self.height, depth: 1),
                                threadsPerThreadgroup: MTLSize(width: 16, height: 8, depth: 1))
        encoder.endEncoding()
        command.addCompletedHandler { [weak self] result in
            let done = DispatchTime.now().uptimeNanoseconds
            let ok = result.status == .completed
            DispatchQueue.main.async { [weak self] in
                self?.complete(next, ok: ok, route: route, sample: Sample(copy: copied, vulkan: vulkan, complete: done - start))
            }
        }
        command.commit()
    }

    private func complete(_ next: UInt32, ok: Bool, route: Int, sample: Sample) {
        guard !stopped else { return }
        let pixel = check.contents().load(as: UInt32.self)
        guard ok, busy, pixel == UInt32.max, let channel,
              owner.ownsSlot(id, epoch: epoch) else { return fail("completion pixel=\(pixel)") }
        let count = packet.withUnsafeBytes {
            send(channel.fileDescriptor, $0.baseAddress, $0.count, MSG_NOSIGNAL)
        }
        guard count == 16 else { return fail("ack") }
        serial = next
        packet.removeAll(keepingCapacity: true)
        busy = false
        if next > Self.warm { samples[route].append(sample) }
    }

    private func disconnect() {
        reader?.cancel()
        reader = nil
        channel = nil
        stopped = true
    }

    private func fail(_ reason: String) {
        g2emit("g2_slot_error", ["after": serial, "reason": reason])
        failed = true
        disconnect()
    }

    func stop() -> Bool {
        disconnect()
        guard !failed, !busy, serial == Self.last, packet.isEmpty else { return false }
        for (route, values) in samples.enumerated() {
            guard values.count == Int((Self.last - Self.warm) / 2) else { return false }
            func quantiles(_ key: KeyPath<Sample, UInt64>) -> [UInt64] {
                let ns = values.map { $0[keyPath: key] }.sorted()
                return [50, 95, 99].map { ns[($0 * ns.count + 99) / 100 - 1] }
            }
            g2emit("g2_slot_checked", [
                "mode": mode, "route": route == 0 ? "alias" : "copy", "frames": values.count,
                "checked_pixels": Self.width * Self.height * values.count, "samples_exclude_first": Self.warm,
                "explicit_bytes_per_frame": route * Self.width * Self.height * 4,
                "copy_ns_p50_p95_p99": quantiles(\.copy),
                "vulkan": Self.transform, "vulkan_ns_p50_p95_p99": quantiles(\.vulkan),
                "to_metal_completion_ns_p50_p95_p99": quantiles(\.complete)
            ])
        }
        textures.removeAll()
#if G2_VULKAN_SLOT
        vk = nil
#endif
        alias = nil
        return true
    }
}
