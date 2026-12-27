#!/usr/bin/env python3
"""Independently reconstruct all GPU output bytes from fresh source-bound receipts."""
import argparse
import hashlib
import json
from pathlib import Path


def require(value, reason):
    if not value: raise ValueError(reason)


def page_hash(logical, offset, seed):
    require(logical in [4096, 8192, 12288, 16384] and offset >= 0 and offset % 4096 == 0
            and offset <= 16384 - logical, "output geometry")
    data = bytearray(16384)
    for i in range(logical): data[offset + i] = ((i * 13 + seed * 29) ^ (i >> 7)) & 255
    return hashlib.sha256(data).hexdigest()


def check_completion(item):
    require(item["status"] == 4 and item["same_allocation"] is True, "actual completed/no-copy buffer")
    require(0 < item["gpu_start"] <= item["gpu_end"], "GPU timestamps")
    require(item["next_seed"] == (item["seed"] + 1) & 0xffffffff, "u32 wrap")
    require(item["page_sha256"] == page_hash(item["logical"], item["buffer_offset"], item["next_seed"]), "independent GPU output")
    require(int(item["host_pointer"]) % 16384 == 0, "actual host pointer alignment")


def validate_host(events):
    def named(name): return [item for item in events if item.get("event") == name]
    providers = named("g2_metal_provider")
    require(len(providers) == 1 and providers[0]["unified_memory"] is True
            and providers[0]["gpu_feature_bits"] == 0 and providers[0]["g2_gate"] == "NOT_GO_PARTIAL", "real isolated Metal provider")
    cases = named("g2_metal_host_case")
    expected = {(logical, offset, seed) for logical in [4096, 8192, 12288, 16384]
                for offset in range(0, 16384 - logical + 1, 4096) for seed in [0, 17, 0xffffffff]}
    require(len(cases) == 30 and {(i["logical"], i["buffer_offset"], i["seed"]) for i in cases} == expected, "all GPU cases exactly once")
    require([i["submission"] for i in cases] == list(range(1, 31)), "submission sequence")
    for item in cases: check_completion(item)
    retained = named("g2_metal_host_retained_completion")
    require(len(retained) == 1 and retained[0]["owner_dropped"] is True and retained[0]["submission"] == 31, "retained completion")
    check_completion(retained[0])
    reject = named("g2_metal_host_rejections")
    require(len(reject) == 1 and reject[0]["count"] == 11 and reject[0]["submitted"] == 30 and reject[0]["unchanged"] is True, "pre-submit rejects")
    drops = named("g2_metal_host_owner_drop")
    require(len(drops) == 1 and drops[0]["backpressure_rejected"] is True
            and drops[0]["gpu_waiting_on_event"] is True and drops[0]["backing_pinned"] is True, "owned command backpressure")
    final = named("g2_metal_host_pass")
    require(len(final) == 1 and final[0]["cases"] == 30 and final[0]["rejections"] == 12
            and final[0]["submissions"] == 31 and final[0]["cleanup"] == {"allocations": 0, "metal_buffers": 0, "munmap_failures": 0}
            and final[0]["g2_gate"] == "NOT_GO_PARTIAL" and final[0]["guest_vulkan"] is False, "clean bounded host result")
    require(not any(i.get("event", "").endswith("failed") for i in events), "failure event")
    return {"gpu_submissions": 31, "host_cases": 30, "rejections": 12, "cleanup": final[0]["cleanup"]}


def validate_lifecycle(events):
    def named(name): return [item for item in events if item.get("event") == name]
    providers = named("g2_metal_provider")
    require(len(providers) == 1 and providers[0]["unified_memory"] is True and providers[0]["max_pending"] == 1
            and providers[0]["gpu_feature_bits"] == 0 and providers[0]["g2_gate"] == "NOT_GO_PARTIAL", "isolated bounded provider")
    owned, cancelled, current = (named("g2_metal_delivery_ownership"), named("g2_metal_cancelled_completion"),
                                 named("g2_metal_current_completion"))
    require(len(owned) == 1 and owned[0]["submission"] == 1 and owned[0]["concurrent_rejects"] == 6
            and owned[0]["callback_readback"] is True and owned[0]["pre_submit_rollback"] is True, "delivery lifetime/backpressure/rollback")
    expected = {(action, phase) for action in ["reset", "stop", "retire"] for phase in ["gpu-waiting", "delivery-queued"]}
    require(len(cancelled) == 6 and {(i["action"], i["phase"]) for i in cancelled} == expected, "six cancellation schedules")
    require(len(current) == 4 and {(i["action"], i["phase"]) for i in current} == {i for i in expected if i[0] != "stop"}, "four current-ID reuses")
    for item in cancelled:
        require(item["cancelled"] is True and item["reply_success"] is False and item["duplicate_rejected"] is True,
                "no stale/duplicate ACK")
        require(item["gpu_pending"] == item["provider_pending"] == item["resident"] == 1 and item["unmap_blocked"] is True,
                "allocation and one slot pinned across cancellation")
        require(item["pending_after"] == item["resident_after"] == 0, "ledger cleanup")
        require(item["gpu_completed_before_cancel"] is (item["phase"] == "delivery-queued"), "actual completion ordering")
        generation = {"reset": 2, "stop": 3, "retire": 0}[item["action"]]
        require(item["old_generation"] == 0 and item["current_generation"] == generation, "cancellation generation")
        require(item["resident_at_delivery"] == (0 if item["action"] == "stop" else 2), "stop waits for GPU ticket")
        require(item["reused_before_delivery"] is (item["action"] != "stop"), "ID reuse before late delivery")
        if item["action"] != "stop":
            require(item["cleanup_retry"] is True, "failed unmap quarantines backing")
            matches = [i for i in current if (i["action"], i["phase"]) == (item["action"], item["phase"])]
            new = matches[0]
            require(new["reply_success"] is True and new["duplicate_rejected"] is True and new["generation"] == generation
                    and new["current_handle"] != new["old_handle"] == item["old_handle"]
                    and new["submission"] == item["submission"] + 1, "current ticket isolated from stale completion")
    completions = owned + cancelled + current
    require(sorted(i["submission"] for i in completions) == list(range(1, 12)), "eleven real completions, exactly once")
    for item in completions: check_completion(item)
    final = named("g2_metal_lifecycle_pass")
    require(len(final) == 1, "one final result")
    final = final[0]
    require(final["scenarios"] == 6 and final["submissions"] == 11
            and final["provider"] == {"submissions": 11, "gpu_completed": 11, "pending": 0}
            and final["cleanup"] == {"allocations": 0, "metal_buffers": 0, "munmap_failures": 0}
            and final["totals"] == {"created": 12, "released": 12}, "exactly-once bounded cleanup")
    require(final["g2_gate"] == "NOT_GO_PARTIAL" and final["guest_vulkan"] is False and final["vm_boot"] is False
            and final["vz_callbacks_executed"] is False, "host-only scope")
    require(not any(i.get("event", "").endswith("failed") for i in events), "failure event")
    return {"gpu_submissions": 11, "cancellation_schedules": 6, "current_id_reuses": 4, "concurrent_rejects": 6,
            "cleanup": final["cleanup"], "totals": final["totals"], "vz_callbacks_executed": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--name", required=True)
    args = parser.parse_args()
    root = Path(__file__).resolve().parent
    require(Path(args.name).name == args.name and args.name.startswith("metal-"), "evidence basename")
    evidence = root / "evidence" / args.name
    receipt = json.loads((evidence / "receipt.json").read_text())
    require(receipt["passed"] is True and receipt["vm_boot"] is False and receipt["guest_vulkan"] is False, "host-only run receipt")
    for name, digest in receipt["sources"].items():
        require(hashlib.sha256((root.parent / name).read_bytes()).hexdigest() == digest, "source changed: " + name)
    for job in receipt["jobs"]:
        require(job["returncode"] == 0 and job["supervisor_failure"] is None and job["seconds"] < 110, "bounded job")
        require(hashlib.sha256((evidence / (job["name"] + ".log")).read_bytes()).hexdigest() == job["log_sha256"], "log hash")
    for name, digest in receipt["binaries"].items():
        require(hashlib.sha256((root / ".build" / args.name / name).read_bytes()).hexdigest() == digest, "binary hash")
    lifecycle = receipt.get("slice") == "metal-lifecycle"
    events = [json.loads(line) for line in (evidence / ("metal-lifecycle-test.log" if lifecycle else "metal-test.log")).read_text().splitlines()]
    result = dict((validate_lifecycle if lifecycle else validate_host)(events), g2_gate="NOT_GO_PARTIAL", guest_vulkan=False, vm_boot=False,
                  receipt_sha256=hashlib.sha256((evidence / "receipt.json").read_bytes()).hexdigest())
    with (evidence / "acceptance.json").open("x") as output: json.dump(result, output, indent=2)
    print(json.dumps(result))


if __name__ == "__main__":
    main()
