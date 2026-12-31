#!/usr/bin/env python3
"""Fail-closed checker for this pinned host-only provider prerequisite experiment."""
import argparse
import hashlib
import json
from pathlib import Path
import sys

if not __debug__:
    raise SystemExit("must run without Python optimization")

ROOT = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT.parent))
from Paths import apple_gpu, brew_prefix, lab_root


def provider():
    return (brew_prefix() / "opt/molten-vk/lib/libMoltenVK.dylib").resolve(strict=True)


FD_NAMES = {
    "external_memory_fd": "VK_KHR_external_memory_fd",
    "dma_buf": "VK_EXT_external_memory_dma_buf",
    "external_fence_fd": "VK_KHR_external_fence_fd",
    "external_semaphore_fd": "VK_KHR_external_semaphore_fd",
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha(path):
    with Path(path).open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def events(content):
    require(len(content.encode()) <= 2 * 1024**2, "log cap")
    rows = []
    for line in content.splitlines():
        if line.startswith("{"):
            row = json.loads(line)
            require(isinstance(row, dict) and str(row.get("event", "")).startswith("provider_"), "unexpected JSON event")
            rows.append(row)
    return rows


def validate(rows, build, run, current_binary, current_library):
    for receipt in [build, run]:
        require(receipt["returncode"] == 0 and receipt["supervisor_failure"] is None, "job failed")
        require(receipt["inputs_unchanged"], "inputs changed")
        require(0 < receipt["seconds"] < 60, "job deadline")
        require(receipt["maximum_sampled_group_rss"] <= 512 * 1024**2, "sampled RSS bound")
        require(receipt["accounted_maximum"] < 10 * 1024**3 - 512 * 1024**2, "storage reserve")
        require(receipt["limits"]["file_bytes"] == 16 * 1024**2, "file bound changed")
    require(build["input_sha256"] == run["input_sha256"], "build/run inputs differ")
    require(build["command"] == ["make", "-B", "-j2"], "expected single-file bounded rebuild")
    require(run["command"] == [".build/provider-probe"], "unexpected executable")
    by_name = {}
    for row in rows:
        by_name.setdefault(row["event"], []).append(row)
    def one(name):
        values = by_name.get(name, [])
        require(len(values) == 1, "missing/duplicate " + name)
        return values[0]
    identity = one("provider_runtime_identity")
    require(identity["binary_sha256"] == current_binary, "runtime binary identity")
    require(identity["library_sha256"] == current_library, "runtime library identity")
    library = provider()
    require(identity["loaded_path"] == str(library), "unexpected loaded provider")
    require(run["input_sha256"][str(library)] == current_library, "library changed since job")
    instance, device, matrix = (one(name) for name in ["provider_instance", "provider_device", "provider_matrix"])
    require(instance["host_page"] == 16384 and instance["requested_api"] == "1.4.0", "host/API contract")
    require(instance["api"] == device["api"] == "1.4.357", "observed API drift")
    require(instance["header_api"] == "1.4.363" and instance["gpu_dispatch"] is False, "headers/scope")
    require(device["device_name"] == apple_gpu() and device["device_type"] == 1, "observed device drift")
    require(device["driver_name"] == "MoltenVK" and device["driver_info"] == "1.4.2", "driver version drift")
    extensions = {row["name"] for row in device["extensions"]}
    for field, extension in FD_NAMES.items():
        require(matrix[field] is False and extension not in extensions, "FD extension result drift")
    for field in ["opaque_fd_buffer", "dma_buf_buffer", "opaque_fd_fence", "sync_fd_fence", "opaque_fd_semaphore", "sync_fd_semaphore"]:
        require(all(matrix[field][key] == 0 for key in ["features", "compatible", "export_from_imported"]), "FD capability masks")
    require(all(matrix[key] is True for key in ["external_memory_host", "metal_objects", "external_memory_metal"]), "native extension result drift")
    for extension in ["VK_EXT_external_memory_host", "VK_EXT_metal_objects", "VK_EXT_external_memory_metal"]:
        require(extension in extensions, "native extension enumeration mismatch")
    mapped, imported = one("provider_host_visible_memory"), one("provider_host_pointer_import")
    for row, seed in [(mapped, 201), (imported, 78)]:
        require(row["pass"] is True and row["cpu_only"] is True and row["type"] == 1, "CPU mapping receipt")
        for key in ["create_result", "allocate_result", "bind_result", "map_result"]:
            require(row[key] == 0, "Vulkan mapping operation failed")
        expected = bytes(((index * 13 + seed * 29) ^ (index >> 7)) & 255 for index in range(65536))
        require(row["sha256"] == hashlib.sha256(expected).hexdigest(), "independent pattern hash mismatch")
        require(row["mapped_mod_host_page"] == 0, "observed host alignment")
        metal = row["metal_buffer"]
        require(metal["status"] == "exported" and metal["every_byte_equal"] is True, "Metal CPU byte readback")
        require(metal["length"] >= 65536 and metal["storage_mode"] == 0, "Metal shared buffer")
    require(mapped["requirement_bytes"] == imported["allocation_bytes"] == 65536, "allocation size drift")
    require(imported["minimum_import_alignment"] == imported["alignment"] == 16384, "import alignment")
    require(imported["host_pointer_result"] == 0 and imported["same_virtual_address"] == 1, "import alias observation")
    require(imported["external_buffer_properties"]["features"] == 4, "host allocation importability")
    native = one("provider_metal_external_buffer_properties")
    require(native["handle"] == native["compatible"] == native["export_from_imported"] == 65536 and native["features"] == 6, "MTLBUFFER queried properties")
    semaphores = by_name.get("provider_metal_shared_event", [])
    require(len(semaphores) == 2, "binary/timeline receipts")
    binary, timeline = semaphores
    require(binary["timeline"] is False and binary["exported_shared_event"] is False, "binary Metal observation")
    require(timeline["timeline"] is True and timeline["exported_shared_event"] is True, "timeline Metal observation")
    require(all(row["create_result"] == 0 and row["fd_export"] is False for row in semaphores), "native semaphore creation/scope")
    require(timeline["signal_wait_tested"] is True and all(timeline[key] == 0 for key in ["host_signal_result", "host_wait_result", "counter_result"]), "host timeline operations")
    require(timeline["initial_value"] == 7 and timeline["counter"] == timeline["metal_value_after_host_signal"] == 8, "timeline counter readback")
    complete = one("provider_probe_complete")
    require(rows[-1] == complete, "completion must be last JSON event")
    require(complete["physical_devices"] == complete["successful_host_visible_types"] == 1, "device/trial count")
    require(complete["device_and_instance_destroyed"] is True, "device/instance teardown")
    require(complete["tracked_live_resources"] == dict(buffers=0, memory=0, mappings=0, semaphores=0, host_allocations=0), "retained application Vulkan resources")
    require(complete["gpu_dispatch"] is False and complete["vm_boot"] is False and complete["g3_enabled"] is False, "scope exceeded")
    require(complete["g2_gate"] == "NOT_GO_PARTIAL", "gate widened")
    return {"provider_prerequisite_probe": "PASS", "g2_gate": "NOT_GO_PARTIAL", "g3_enabled": False,
            "current_upstream_linux_fd_venus_path": "NO_GO", "native_cpu_memory_and_metal_buffer": "PASS",
            "native_host_timeline_metal_event": "PASS", "guest_gpu_execution": "NOT_TESTED",
            "binary_sha256": current_binary, "library_sha256": current_library,
            "loaded_library": identity["loaded_path"], "observed_driver": device["driver_info"]}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--build", default="build3.log")
    parser.add_argument("--run", default="run4.log")
    parser.add_argument("--output", default="acceptance.json")
    args = parser.parse_args()
    require(all(Path(value).name == value for value in [args.build, args.run, args.output]), "evidence basename required")
    directory = ROOT / "evidence"
    lab_root(ROOT)
    build = json.loads(directory.joinpath(args.build + ".json").read_text())
    run = json.loads(directory.joinpath(args.run + ".json").read_text())
    for path, expected in run["input_sha256"].items():
        require(sha(path) == expected, "current build input changed: " + path)
    result = validate(events(directory.joinpath(args.run).read_text()), build, run,
                      sha(ROOT / ".build/provider-probe"), sha(provider()))
    result["evidence_sha256"] = {name: sha(directory / name) for name in [args.build, args.build + ".json", args.run, args.run + ".json"]}
    with directory.joinpath(args.output).open("x") as output:
        json.dump(result, output, indent=2)
    print(json.dumps(result))


if __name__ == "__main__":
    main()
