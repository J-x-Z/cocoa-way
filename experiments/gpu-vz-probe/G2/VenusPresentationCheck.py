#!/usr/bin/env python3
"""Check the bounded linear Venus surface lab, not arbitrary Vulkan WSI."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import sys

sys.dont_write_bytecode = True
from Paths import checked, lab_paths, worktree_root
from VenusGraphicsCheck import host_events
from VenusGraphicsReceipt import verify_run

FRAMES = 1200
BLOCK, WARMUP = 150, 15
BENCH_FRAMES = BLOCK * 4
HD, FHD = (1280, 720), (1920, 1080)


def percentiles(ns):
    values = sorted(ns)
    return {f"p{p}": round(values[math.ceil(len(values) * p / 100) - 1] / 1e6, 6) for p in (50, 95, 99)}


def validate_challenges(host, reverse):
    scheduled = "scheduled_s" in host[0]
    previous = 0
    due = None
    for i, row in enumerate(host[1:], 1):
        late = (i // BLOCK in (1, 2)) != reverse
        if ((row["pre_wait_ns"] > 0) != late or (row["drawable_wait_ns"] > 0) == late or
                row["pre_wait_ns"] < 0 or row["challenge"] not in range(4)):
            raise ValueError("invalid drawable order or challenge")
        sample, returned = row["sampled_s"], row["returned_s"]
        if not (0 < host[i-1]["returned_s"] <= sample <= returned and math.isfinite(returned)):
            raise ValueError("invalid Host sample or frame return")
        transition = True
        if scheduled:
            event = row["scheduled_s"]
            transition = bool(event)
            if due is None:
                due = sample
            if event:
                if not (0 < event <= sample and abs(event - due) < 1e-6):
                    raise ValueError("missing or reordered scheduled input")
                due += 0.0275
            elif due < sample - 1e-6:
                raise ValueError("delayed scheduled input")
        if transition != (row["challenge"] != previous):
            raise ValueError("input challenge did not match transition")
        previous = row["challenge"]


def response_times(rows):
    def delta(items, start, end):
        return percentiles((r[end] - r[start]) * 1e9 for r in items)

    if any(not r["returned_s"] < r["presented_s"] for r in rows):
        raise ValueError("missing or noncausal presentation timestamp")
    data = {"sample_to_return_ms": delta(rows, "sampled_s", "returned_s"),
            "sample_to_present_ms": delta(rows, "sampled_s", "presented_s")}
    if "scheduled_s" in rows[0]:
        events = [r for r in rows if r["scheduled_s"]]
        if not events:
            raise ValueError("no stimulus transitions in measurement blocks")
        data.update(transitions=len(events), event_to_sample_ms=delta(events, "scheduled_s", "sampled_s"),
                    event_to_present_ms=delta(events, "scheduled_s", "presented_s"))
    return data


def timings(raw, host=None, *, latency=False, reverse=False, offscreen=False, extent=HD, native_kk=False):
    # A frame period is measured on one clock. Host substeps overlap Guest
    # waits, so never add Host durations to the Guest's elapsed time.
    rows = [tuple(map(int, r)) for r in re.findall(
        r"G2_TIMING (\d+) (\d+) (\d+) (\d+) (\d+)(?=\s|\{|$)", raw)]
    order = list(range(1, BENCH_FRAMES + 1))
    if ([r[0] for r in rows] != order or raw.count("G2_TIMING ") != BENCH_FRAMES or
            raw.count(f"G2_TIMING_PASS width={extent[0]} height={extent[1]} frames=600 corners=2400") != 1 or
            any(s + w <= 0 or s + w + e > t for _, s, w, e, t in rows)):
        raise ValueError("incomplete, out-of-order or inconsistent Vulkan samples")
    if host is None:
        driver = 22 if offscreen else (28 if native_kk else 14)
        if not re.search(rf"G2_GRAPHICS_DEVICE vendor=4203 type=(?!4\b)\d+ driver_id={driver} name=", raw):
            raise ValueError("unexpected Vulkan driver for serial control")
        groups = {"venus" if offscreen else "native": range(4)}
    else:
        fields = ["ring0", "ring1", "drawable_wait", "composite", "gpu"]
        if any("main_turn_ns" in r for r in host):
            fields.append("main_turn")
        if ([r.get("sequence") for r in host] != order or
                any(not math.isfinite(r["presented_s"]) or r["presented_s"] < 0 or
                    any(type(r.get(k + "_ns")) is not int or r[k + "_ns"] < 0 for k in fields) or
                    r["drawable_wait_ns"] > r["composite_ns"] for r in host)):
            raise ValueError("missing, reordered or invalid Host timings")
        if latency:
            if raw.count("G2_LATENCY_PASS challenge_bits=2") != 1:
                raise ValueError("missing input response validation")
            validate_challenges(host, reverse)
            early, ready = ((1, 2), (0, 3)) if reverse else ((0, 3), (1, 2))
            groups = {"early_sample": early, "ready_sample": ready}
        else:
            groups = {"paced": (0, 3), "vsync_only": (1, 2)}
    result = {}
    for group, blocks in groups.items():
        # The last drawable callbacks may still be pending at EOF. Trim every
        # block identically, including the two internal control boundaries.
        trim = 5 if latency else 0
        indices = [i for b in blocks for i in range(b * BLOCK + WARMUP, (b + 1) * BLOCK - trim)]
        subset = [rows[i] for i in indices]
        data = {"samples": len(indices),
                "submit_ms": percentiles(r[1] for r in subset),
                "submit_to_fence_ms": percentiles(r[1] + r[2] for r in subset)}
        if host is None:
            data["period_ms"] = percentiles(r[4] for r in subset)
            data["serial_iterations_per_second"] = round(1e9 * len(subset) / sum(r[4] for r in subset), 3)
        else:
            if group == "paced" and any(t - s - w - e < 30_000_000 for _, s, w, e, t in subset):
                raise ValueError("missing control delay")
            data["check_and_exchange_ms"] = percentiles(r[3] for r in subset)
            data["ack_interval_ms"] = percentiles(r[4] for r in subset)
            for field in fields:
                data[field + "_ms"] = percentiles(host[i][field + "_ns"] for i in indices)
            # Do not bridge a missing timestamp or cross a block boundary.
            pairs = [(host[i-1]["presented_s"], host[i]["presented_s"])
                     for i in indices if i % BLOCK > WARMUP]
            gaps = [(end - start) * 1e9 for start, end in pairs if 0 < start < end]
            data["valid_present_pairs"] = len(gaps)
            data["expected_present_pairs"] = len(pairs)
            if len(gaps) == len(pairs):
                data["present_interval_ms"] = percentiles(gaps)
                data["presents_per_second"] = round(1e9 * len(gaps) / sum(gaps), 3)
            if latency:
                if len(gaps) != len(pairs):
                    raise ValueError("missing or reordered display sample")
                data.update(response_times([host[i] for i in indices]))
        result[group] = data
    return result


def bounded_exit(job):
    return (job["returncode"] == 0 and job["owned_child_reaped"] and not job["supervisor_failure"] and
            not job["cleanup_errors"] and job["whole_volume_growth_maximum"] <= job["growth_limit"] <= 256 * 1024**2)


def native_control(root, name, manifest, extent, *, kosmickrisp=False):
    if not re.fullmatch(r"native-timing[0-9]{1,3}", name):
        raise ValueError("expected a bounded native-timing log")
    log = checked(root / "evidence" / (name + ".log"))
    receipt = checked(log.with_suffix(".log.json"))
    job = json.loads(receipt.read_text())
    command = job["command"]
    flag = "--native-kk" if kosmickrisp else "--native"
    if not bounded_exit(job) or len(command) != 4 or command[-1] != flag:
        raise ValueError("invalid native control job")
    sources = json.loads(manifest.read_text())
    files = [log, receipt, checked(Path(command[0]))]
    for path, shader in zip(command[1:3], ("vert.spv", "frag.spv")):
        path = checked(Path(path))
        if (path.name != shader or not path.is_relative_to(root / ".build") or
                {v for k, v in sources.items() if Path(k).name == shader} != {hashlib.sha256(path.read_bytes()).hexdigest()}):
            raise ValueError("SPIR-V differs from the Guest benchmark")
        files.append(path)
    return timings(log.read_text(), extent=extent, native_kk=kosmickrisp)["native"], files


class HostChecks:
    """Shared VM and fence evidence, independent of the selected workload."""

    def __init__(self, raw):
        self.events = host_events(raw)
        self.errors = []

    def named(self, name):
        return [item for item in self.events if item["event"] == name]

    def need(self, condition, label):
        if not condition:
            self.errors.append(label)

    def single(self, name):
        records = self.named(name)
        self.need(len(records) == 1, "one " + name)
        return records[0] if len(records) == 1 else {}


def host_checks(raw, job, *, benchmark, extent):
    checks = HostChecks(raw)
    named, need, single = checks.named, checks.need, checks.single
    frames = BENCH_FRAMES if benchmark else FRAMES
    need(bounded_exit(job), "bounded normal Host exit")
    vm, driver = single("g2_vm_started"), single("g2_venus_driver_ok")
    need(vm.get("networks") == 0 and vm.get("cpus") == 2 and vm.get("ram_bytes") == 2 * 1024**3,
         "offline bounded VM")
    aperture, quota = (32, 18) if extent == FHD else (16, 16)
    need(driver.get("device_id") == 16 and driver.get("capset_id") == 4 and
         driver.get("region_bytes") == aperture * 1024**2, "standard Venus with expected graphics aperture")
    need(re.search(r"G2_GRAPHICS_DEVICE vendor=4203 type=(?!4\b)\d+ driver_id=22 name=", raw) and
         raw.count("G2_GRAPHICS_PIPELINE stages=vertex,fragment") == 1, "hardware Vulkan shader pipeline")
    single("g2_guest_stopped")
    summary = single("g2_venus_summary")
    replies = named("g2_venus_reply")
    if benchmark:
        need(0 < summary.get("peak_blob_bytes", 0) <= quota * 1024**2 and
             all(r.get("blob_size", 0) <= 8 * 1024**2 for r in replies), "graphics allocation quota")
    need(summary.get("replies") == len(replies) and replies and all(item["code"] < 0x1200 for item in replies),
         "every virtio reply accounted for and successful")
    need(summary.get("gpu_context_fences") == frames and summary.get("renderer_closed") is True and
         summary.get("native_opens") == summary.get("native_closes") == 1 and
         all(summary.get(key) == 0 for key in ("maps", "pins", "aliases", "resources", "failures")),
         "all Vulkan fences and zero retained renderer resources")
    for marker in ("G2_PRESENT_FAIL", "G2_GRAPHICS_FAIL", "g2_venus_queue_failed", "g2_venus_cleanup_debt",
                   "g2_deadline", "g2_forced_stop", "g2_guest_error", "G2_GRAPHICS_DATA"):
        need(marker not in raw, "unexpected failure or pixel serialization: " + marker)
    return checks, summary


def assess(raw, job, *, benchmark=False, latency=False, reverse=False, offscreen=False, extent=HD):
    checks, summary = host_checks(raw, job, benchmark=benchmark, extent=extent)
    named, need, single = checks.named, checks.need, checks.single
    errors = checks.errors
    frames = BENCH_FRAMES if benchmark else FRAMES
    if offscreen:
        need(benchmark and raw.count("G2_OFFSCREEN_PASS") == 1 and raw.count("G2_ICD_GUEST_RESULT exit=0") == 1
             and not named("g2_present_window") and not named("g2_bench_host"), "no window or display clock")
        measurements = timings(raw, offscreen=True, extent=extent)
        return {"accepted_telemetry": not errors, "errors": errors, "renderer": summary,
                "benchmark": True, "interactive_test": False, "timings": measurements if not errors else {},
                "physical_scanout_timing": False, "standard_wsi": False, "offscreen": True}
    window, bound = single("g2_present_window"), single("g2_present_surface_bound")
    need(bool(window.get("device")) and bound.get("resource", 0) > 0 and
         bound.get("pixel_bytes") == (extent[0] * extent[1] * 4 if benchmark else 4096),
         "native window and one bound shared allocation")
    acks = named("g2_present_ack")
    sequences = [a["sequence"] for a in acks]
    need(sequences == sorted(set(sequences)) and {1, *range(120, frames + 1, 120)} <= set(sequences) and
         all(a.get("zero_copy") is True and a.get("vulkan_fence") == a["sequence"] for a in acks),
         "ordered native import ACKs after Vulkan and Metal completion")
    need([int(n) for n in re.findall(r"G2_PRESENT_PROGRESS frame=(\d+)", raw)] == list(range(120, frames + 1, 120)),
         "sustained Guest receipt progression")
    inputs = [tuple(map(int, entry)) for entry in
              re.findall(r"G2_PRESENT_INPUT frame=(\d+) clicks=(\d+) drags=(\d+) location=(\d+)", raw)]
    extents = [(event["width"], event["height"]) for event in named("g2_present_extent")]
    measurements = {}
    if benchmark:
        need(not inputs and extents == [extent], "noninteractive benchmark with one matched drawable")
        try:
            measurements = timings(raw, named("g2_bench_host"), latency=latency, reverse=reverse, extent=extent)
        except (KeyError, TypeError, ValueError) as exc:
            errors.append(str(exc))
    else:
        need(len(inputs) >= 2 and len({p[3] for p in inputs}) >= 2 and
             any(p[0] > 1 and p[1] > inputs[0][1] for p in inputs) and
             any(p[0] > 1 and p[2] > inputs[0][2] for p in inputs) and
             all(any((a["sequence"], a["clicks"], a["drags"], a["location"]) == p for a in acks) for p in inputs),
             "live click and drag delivered to Guest after startup")
        need(len(set(extents)) >= 2 and all(w > 0 and h > 0 for w, h in extents), "native drawable resize")
    guest_pass = re.findall(r"G2_PRESENT_GUEST_PASS frames=(\d+) clicks=(\d+) drags=(\d+)", raw)
    clicks, drags = inputs[-1][1:3] if inputs else (0, 0)
    need(guest_pass == [(str(frames), str(clicks), str(drags))] and
         raw.count("G2_ICD_GUEST_RESULT exit=0") == 1, "normal Guest completion")
    end = single("g2_present_disconnected")
    need(end.get("reason") == "eof" and end.get("frames") == frames, "normal channel close")
    drawables = named("g2_bench_host") if benchmark else named("g2_present_drawable")
    return {"accepted_telemetry": not errors, "errors": errors, "renderer": summary, "input": inputs,
            "benchmark": benchmark, "interactive_test": not benchmark, "timings": measurements if not errors else {},
            "extents": extents, "acked_frames": end.get("frames"), "elapsed_boot_to_exit_s": job["seconds"],
            "drawable_callbacks": None if benchmark else len(drawables),
            "nonzero_drawable_times": sum(r.get("presented_s" if benchmark else "presented_time", 0) > 0
                                          for r in drawables),
            "physical_scanout_timing": False, "standard_wsi": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--name", required=True)
    parser.add_argument("--namespace", required=True)
    parser.add_argument("--native-name", help="also validate a matching direct Vulkan control")
    args = parser.parse_args()
    offscreen = args.namespace.startswith("metal-vz-graphics-offscreen-bench-")
    if not re.fullmatch(r"run[0-9]{1,3}", args.name) or not (
            offscreen or args.namespace.startswith("metal-vz-graphics-present-")):
        parser.error("owned presentation run and namespace required")
    root = worktree_root(str(Path(__file__).resolve().parent))
    build, evidence = lab_paths(root, metal=True, namespace=args.namespace)
    prefix = "metal-vz-graphics-present-bench-"
    benchmark = offscreen or args.namespace.startswith(prefix)
    extras = {"G2/Guest/venus-graphics.c", "G2/Renderer/Presentation.swift"}
    if benchmark:
        extras.update(str(build / shader) for shader in ("vert.spv", "frag.spv"))
    profile = "venus-graphics" if offscreen else "venus-presentation"
    log, job_file, manifest, attempt, job = verify_run(root, args.namespace, args.name, profile, extras)
    extent = FHD if args.namespace.endswith("-hd") and benchmark else HD
    report = assess(log.read_text(errors="replace"), job,
                    benchmark=benchmark, offscreen=offscreen, extent=extent,
                    latency=args.namespace.startswith(prefix + "latency-"),
                    reverse=args.namespace.startswith(prefix + "latency-r-"))
    report["renderer"] = job["renderer"]
    files = [log, job_file, manifest, attempt]
    if args.native_name:
        if not report["benchmark"]:
            parser.error("--native-name requires a benchmark")
        native, controls = native_control(root, args.native_name, manifest, extent,
                                          kosmickrisp=job["renderer"] == "KosmicKrisp")
        report["native_submit_control"] = native
        files.extend(controls)
    report["sha256"] = {str(p): hashlib.sha256(p.read_bytes()).hexdigest() for p in files}
    output = evidence / (args.name + ".presentation-assessment.json")
    with output.open("x") as f:
        json.dump(report, f, indent=2)
    print(output)
    return 0 if report["accepted_telemetry"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
