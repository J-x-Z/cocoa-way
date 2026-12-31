import Foundation
import Virtualization

func runSelfTests() -> Bool {
    var passed = 0
    var failed = 0
    func check(_ name: String, _ predicate: @autoclosure () -> Bool) {
        let success = predicate()
        emit("unit_test", ["name": name, "passed": success])
        if success { passed += 1 } else { failed += 1 }
    }
    func wire(opcode: UInt16 = 1, payload: Int = 0, address: UInt64 = 0, length: UInt32 = 0) -> Data {
        var data = Data(repeating: 0, count: 32 + payload)
        func store<T: FixedWidthInteger>(_ value: T, _ offset: Int) {
            for index in 0..<MemoryLayout<T>.size { data[offset + index] = UInt8(truncatingIfNeeded: value >> (index * 8)) }
        }
        store(UInt32(0x5a563047), 0); store(UInt16(1), 4); store(opcode, 6)
        store(UInt32(42), 8); store(UInt32(payload), 12); store(address, 16); store(length, 24)
        return data
    }
    func accepts(_ data: Data) -> Bool { (try? Request(data)) != nil }
    check("lab_features_userspace_transport", LabFeatures.valid(low: 5, high: 1))
    check("lab_features_kernel_transport", LabFeatures.valid(low: 0x30000005, high: 5))
    check("lab_features_optional_transport_subset", LabFeatures.valid(low: 0x10000005, high: 1))
    check("lab_features_missing_mandatory_rejected", !LabFeatures.valid(low: 1, high: 1))
    check("lab_features_unwanted_bit1_rejected", !LabFeatures.valid(low: 7, high: 1))
    check("lab_features_missing_version_rejected", !LabFeatures.valid(low: 5, high: 0))
    check("lab_features_unknown_high_rejected", !LabFeatures.valid(low: 5, high: 9))
    check("lab_features_unknown_low_rejected", !LabFeatures.valid(low: 0x80000005, high: 1))
    check("echo_minimum", accepts(wire()))
    check("echo_maximum", accepts(wire(payload: 4064)))
    check("oversize_rejected", !accepts(wire(payload: 4065)))
    check("short_rejected", !accepts(Data(repeating: 0, count: 31)))
    check("empty_rejected", !accepts(Data()))
    check("unknown_opcode_rejected", !accepts(wire(opcode: 99)))
    check("ram_mapping_valid", accepts(wire(opcode: 2, address: 0x80001000, length: 16)))
    check("ram_zero_rejected", !accepts(wire(opcode: 2, length: 16)))
    check("ram_overflow_rejected", !accepts(wire(opcode: 2, address: UInt64.max - 7, length: 16)))
    check("ram_quota_rejected", !accepts(wire(opcode: 2, address: 4096, length: 4096)))
    check("ram_payload_rejected", !accepts(wire(opcode: 2, payload: 1, address: 4096, length: 16)))
    check("echo_mapping_rejected", !accepts(wire(address: 4096)))
    check("shared_payload_rejected", !accepts(wire(opcode: 3, payload: 1)))
    check("reset_payload_rejected", !accepts(wire(opcode: 4, payload: 1)))
    var invalid = wire(); invalid[0] = 0
    check("bad_magic_rejected", !accepts(invalid))
    invalid = wire(); invalid[4] = 2
    check("bad_version_rejected", !accepts(invalid))
    invalid = wire(); invalid[12] = 1
    check("payload_length_mismatch_rejected", !accepts(invalid))
    invalid = wire(); invalid[28] = 1
    check("reserved_field_rejected", !accepts(invalid))
    check("shared_host_page_valid", SharedBounds.valid(offset: 0, size: 16384, regionSize: 65536, page: 16384))
    check("shared_end_valid", SharedBounds.valid(offset: 49152, size: 16384, regionSize: 65536, page: 16384))
    check("shared_4k_not_host_aligned", !SharedBounds.valid(offset: 0, size: 4096, regionSize: 65536, page: 16384))
    check("shared_zero_rejected", !SharedBounds.valid(offset: 0, size: 0, regionSize: 65536, page: 16384))
    check("shared_overflow_rejected", !SharedBounds.valid(offset: UInt64.max, size: 16384, regionSize: 65536, page: 16384))
    check("shared_zero_page_rejected", !SharedBounds.valid(offset: 0, size: 16384, regionSize: 65536, page: 0))
    check("shared_outside_rejected", !SharedBounds.valid(offset: 65536, size: 16384, regionSize: 65536, page: 16384))
    var seed: UInt64 = 0x20261020
    for _ in 0..<4096 {
        seed = seed &* 6364136223846793005 &+ 1
        let size = Int(seed % 4130)
        var data = Data(repeating: 0, count: size)
        for index in data.indices {
            seed = seed &* 6364136223846793005 &+ 1
            data[index] = UInt8(truncatingIfNeeded: seed >> 32)
        }
        _ = try? Request(data)
    }
    check("4096_deterministic_malformed_vectors_no_crash", true)
    let provider = DeviceProvider()
    let gpu = makeConfiguration(kernel: "/dev/null", id: 16, shared: true, provider: provider)
    check("gpu_identity_16_not_remapped_in_configuration", gpu.customVirtioDevices.first?.deviceID == 16)
    check("gpu_pci_display_class", gpu.customVirtioDevices.first?.pciClassID == 3)
    check("gpu_two_queues_identity_only", gpu.customVirtioDevices.first?.virtioQueueCount == 2)
    check("no_storage_network_or_directory_shares", gpu.storageDevices.isEmpty && gpu.networkDevices.isEmpty && gpu.directorySharingDevices.isEmpty)
    emit("unit_summary", ["passed": passed, "failed": failed])
    return failed == 0
}
