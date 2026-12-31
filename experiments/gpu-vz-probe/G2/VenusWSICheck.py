#!/usr/bin/env python3
"""Verify stock-Venus headless, Wayland-only and explicitly staged Metal bridge runs."""
import argparse
from bisect import bisect_right
import hashlib
import json
import math
from pathlib import Path
import re
import sys

sys.dont_write_bytecode = True
from Paths import lab_paths, worktree_root
from VenusGraphicsReceipt import verify_run
from VenusGraphicsCheck import host_events
from VenusPresentationCheck import percentiles

FRAMES = 8
APERTURE = 16 * 1024**2
BRIDGE_FRAMES, WARMUP = 128, 8
STRESS_FRAMES, STRESS_KEYS, STRESS_PERIOD = 1449, 160, 0.1437
STEP_PROBE = "rgb8-step-v2"
NO_PRESENTATION = "missing steady-state display feedback"


# (aperture MiB, maximum allocated backing MiB)
WAYLAND_LIMITS = {(128, 128): (16, 16), (1280, 720): (32, 24), (1920, 1080): (64, 42)}


def wayland_frames(raw, extent, need, count, timed=False):
    frames = list(re.finditer(
        r"G2_WL_FRAME index=(\d+) width=(\d+) height=(\d+) stride=(\d+) format=(\d+) "
        r"non_background=(\d+) rgb=([0-9a-f]{8})\b", raw))
    gpu = re.findall(r"Selected GPU 0: Virtio-GPU Venus \(Apple [^)]+\), type: IntegratedGpu,", raw)
    binary = re.findall(r"[0-9a-f]{64}  /usr/bin/vkcube\b", raw)
    changes = sum(left[7] != right[7] for left, right in zip(frames, frames[1:]))
    minimum = STRESS_KEYS // 2 if count == STRESS_FRAMES else 16 if timed else 51
    need(changes == count - 1 if count == FRAMES else changes >= minimum, "changing test pattern")
    markers = ["G2_ICD_FORCED driver=/usr/share/vulkan/icd.d/virtio_icd.json",
               *binary, *gpu, "G2_WL_CONFIGURE ack=1",
               f"G2_WL_RESULT status=0 frames={count} changes={changes}", "G2_ICD_GUEST_RESULT exit=0"]
    # Per-frame uniqueness follows from the exact count and ordered indices.
    # Don't rescan a multi-MiB log once for every frame.
    positions = [raw.find(m) for m in markers[:-2]] + [m.start() for m in frames] + [
        raw.find(m) for m in markers[-2:]]
    need(len(gpu) == len(binary) == 1 and all(raw.count(m) == 1 for m in markers) and
         positions == sorted(positions) and raw.count("G2_ICD_GUEST_RESULT ") == 1 and
         raw.count("G2_WL_RESULT ") == 1, "ordered stock vkcube, Venus, configure, frames and clean exit")
    need(len(frames) == raw.count("G2_WL_FRAME ") == count, "all Wayland commits")
    for i, frame in enumerate(frames):
        index, w, h, stride, fmt, varied = map(int, frame.groups()[:-1])
        need(index == i and (w, h) == extent and w * 4 <= stride <= 8192 and stride % 4 == 0 and
             fmt in (0, 1) and 64 < varied < w * h,
             "invalid, blank or stale Wayland frame " + str(i))
    return len(frames)


def raw_rgb_counts(events, metal):
    """v1 measured any RGB difference. v2 must retain that evidence as well."""
    windows = [e for e in events if e["event"] == "g2_present_window"]
    batches = [e for e in events if e["event"] == "g2_present_commands"]
    if len(windows) != 1 or any(e["event"] == "g2_motion_abort" for e in events):
        raise ValueError("invalid motion probe run")
    if "motion_probe" not in windows[0] and not any("raw_rgb" in b for b in batches):
        return None
    if windows[0].get("motion_probe") != STEP_PROBE:
        raise ValueError("unknown or mixed motion probe")
    counts = []
    for batch in batches:
        values = batch.get("raw_rgb")
        n = min(20, STRESS_FRAMES - len(counts))
        if (not n or not isinstance(values, list) or len(values) != 2 * n or
                type(batch.get("end")) is not int or batch["end"] != len(counts) + n):
            raise ValueError("missing or reordered raw RGB samples")
        for pixels, rows in zip(values[::2], values[1::2]):
            i = len(counts)
            m = metal[i]
            strong, lines = m["changed"], m["changed_rows"]
            if (any(type(v) is not int for v in (pixels, rows, strong, lines)) or
                    not (0 <= lines <= rows <= 9 and lines <= strong <= lines * 1920 and
                         strong + rows - lines <= pixels <= rows * 1920) or
                    (i >= WARMUP and pixels * 256 >= m["pixel_count"] and rows < 4) or
                    (i and bool(pixels) != (m["center"] != metal[i-1]["center"]))):
                raise ValueError("inconsistent raw RGB samples at frame " + str(i + 1))
            counts.append(pixels)
    if len(counts) != STRESS_FRAMES:
        raise ValueError("incomplete raw RGB samples")
    return counts


def alternating_rgb(metal, raw_rgb, coverage=None, hashes=None):
    """Dither can alternate A/B at a stop. Require a full ABAB, not just ABA.

    The primary check uses both Guest and Metal hashes and the full silhouette.
    Latency independently repeats the host-only part after that check.
    """
    edges = set()
    if raw_rgb is None:
        return edges
    for i in range(WARMUP, len(metal) - 2):
        pixels = raw_rgb[i]
        if (not pixels * 256 >= metal[i]["pixel_count"] >= pixels * 32 or
                any(raw_rgb[j] != pixels or metal[j]["changed"] or (coverage is not None and coverage[j])
                    for j in range(i, i + 3))):
            continue
        if any(metal[j]["center"] != metal[j-2]["center"] or
               (hashes is not None and hashes[j] != hashes[j-2]) for j in (i+1, i+2)):
            continue
        edges.update(range(i, i + 3))
    return edges


def key_metrics(keys, pongs, area, metal, drawable, reserve, *, display_feedback=True, clock=None,
                sustained=False, coverage=None, screen_hz=60, raw_rgb=None, hashes=None):
    # Let the images identify the response frame independently of the command
    # sequence. A pong alone cannot prove the client has drawn the new state.
    count, total = (STRESS_FRAMES, STRESS_KEYS) if sustained else (BRIDGE_FRAMES, 32)
    ids = list(range(1, total + 1)) if clock else [i for i in range(9, 121) if i % 11]
    if (len(area) != count or [k["sequence"] for k in keys] != ids or
            [p[0] for p in pongs] != ids or any(k["reserved"] is not reserve for k in keys)):
        raise ValueError("incomplete or reordered input probes")
    responses = []
    color_only = step_only = 0
    if sustained and (not coverage or len(coverage) != count or coverage[0] != area[0] or
                      any(not abs(a - b) <= d <= min(a + b, 2 * 1920 * 1080 - a - b)
                          or (d - abs(a - b)) % 2 for a, b, d in zip(area, area[1:], coverage[1:]))):
        raise ValueError("invalid silhouette receipts")
    alternating = alternating_rgb(metal, raw_rgb, coverage, hashes) if hashes is not None else set()
    moving = False
    for i in range(WARMUP, count):
        # Stock vkcube at the two fixed extents: tolerate subpixel drift,
        # reject ambiguous motion and require color changes on Metal too.
        delta = abs(area[i] - area[i - 1])
        changed = metal[i]["changed"]
        if "changed_rows" in metal[i]:
            # Rotation can preserve total area. Require independent changes
            # across multiple verified lines, not a single drifting pixel.
            rows = metal[i]["changed_rows"]
            samples = metal[i]["pixel_count"]
            # Separate drift (<= 1/1024) from actual rotation (>= 1/256)
            # at either extent. In the gap require an exact silhouette match.
            motion = changed * 256 >= samples and rows >= 4
            still = delta <= 8 and changed * 1024 <= samples
            # Area is a signed net difference; moved contour pixels are
            # a count, so bound those by the same fraction as Metal drift.
            if sustained:
                still = still and coverage[i] * 1024 <= 1920 * 1080
                motion = motion and coverage[i] > 0
            color_drift = sustained and not still and coverage[i] == 0 and changed * 256 < samples
            if raw_rgb is not None:
                # The full Guest contour must independently separate the two
                # states. p034-037: still 0..1, rotating >=557 displaced pixels.
                raw = raw_rgb[i]
                motion = motion and coverage[i] * 8192 >= 1920 * 1080
                still = still and coverage[i] <= 8 and raw * 1024 <= samples
                color_drift = not still and coverage[i] == 0 and raw * 256 < samples
                # Only a bounded, entirely one-code excursion with an identical
                # silhouette INSIDE a stop can cross the old raw motion floor.
                # Never assign such a frame to a key, even with a timely pong.
                if i in alternating:
                    color_drift = True
                    step_only += 1
                elif (not moving and i > WARMUP and changed == 0 and coverage[i] == 0 and
                        raw * 256 >= samples and raw * 128 <= samples and
                        (len(responses) >= total or drawable[i]["received_s"] < keys[len(responses)]["ready_s"])):
                    color_drift = True
                    step_only += 1
            if not (0 <= rows <= min(9, changed) and 0 <= changed <= samples and
                    (motion or color_drift or still)):
                raise ValueError("ambiguous multi-line input response at frame " + str(i + 1))
            color_only += int(color_drift)
        else:
            if 8 < delta < 64 or (delta >= 64 and changed < 2):
                raise ValueError("ambiguous rendered input response")
            motion = delta >= 64
        if motion != moving:
            moving = not moving
            responses.append(i + 1)
    if len(responses) != len(keys):
        raise ValueError("missing or extra visible key responses")
    received = [d["received_s"] for d in drawable]
    if not all(0 < a < b for a, b in zip(received, received[1:])):
        raise ValueError("invalid Host frame receipt order")
    if sustained and (not clock or not 60 <= screen_hz <= 144 or
                      not math.isclose(clock["interval_s"], STRESS_PERIOD * (60 / screen_hz), abs_tol=1e-10) or
                      not all("changed_rows" in row and "completed_s" in row for row in metal)):
        raise ValueError("missing sustained clock or multi-line Metal validation")
    if clock and not (clock["keys"] == total and 0 < clock["interval_s"] <= (STRESS_PERIOD if sustained else 0.0397) and
                      received[7] <= clock["start_s"] < received[8]):
        raise ValueError("invalid independent clock")
    completed = [row.get("completed_s") for row in metal]
    measured = any("completed_s" in row for row in metal)
    if measured and (len(completed) != len(received) or
                     any(not isinstance(t, (float, int)) or not (r < t < math.inf)
                         for r, t in zip(received, completed)) or
                     any(a >= b for a, b in zip(completed, completed[1:]))):
        raise ValueError("incomplete or noncausal Metal completion feedback")
    ready, sent, returned, frame_gaps, dispatch, metal_done = [], [], [], [], [], []
    for key, (seq, next_frame, guest_ns), visible in zip(keys, pongs, responses):
        end = drawable[visible - 1]["presented_time"]
        pixels = drawable[visible - 1]["received_s"]
        origin = seq
        if clock:
            if abs(key["ready_s"] - (clock["start_s"] + seq * clock["interval_s"])) > 1e-6:
                raise ValueError("input trace shifted")
            origin = bisect_right(received, key["ready_s"])
        if not (0 < origin < next_frame <= visible and guest_ns > 0 and
                received[origin - 1] <= key["ready_s"] <= key["sent_s"] <
                pixels and math.isfinite(pixels) and (not display_feedback or pixels < end)):
            raise ValueError("response precedes input or client dispatch")
        if sustained and seq < total:
            deadline = keys[seq]["ready_s"]
            if completed[visible - 1] >= deadline or (display_feedback and end >= deadline):
                raise ValueError("overlapping stimulus responses")
        dispatch.append((key["sent_s"] - key["ready_s"]) * 1e9)
        returned.append((pixels - key["ready_s"]) * 1e9)
        if measured:
            metal_done.append((completed[visible - 1] - key["ready_s"]) * 1e9)
        if display_feedback:
            ready.append((end - key["ready_s"]) * 1e9)
            sent.append((end - key["sent_s"]) * 1e9)
        frame_gaps.append(visible - origin)
    series = {"key_ready_to_changed_frame": returned, "key_ready_to_metal_callback": metal_done,
              "key_ready_to_present": ready, "ready_to_send": dispatch}
    return {**({"series_ns": series, "color_only_frames": color_only} if sustained else {}),
            **({"step_only_frames": step_only, "alternating_frames": len(alternating),
                "response_frames": responses} if raw_rgb is not None else {}),
            "key_samples": len(keys), "reserve": reserve, "response_frame_gaps": sorted(set(frame_gaps)),
            "frame_counts": {str(x): frame_gaps.count(x) for x in sorted(set(frame_gaps))},
            "ready_to_send_ms": percentiles(dispatch),
            "key_ready_to_changed_frame_ms": percentiles(returned),
            "key_ready_to_metal_callback_ms": percentiles(metal_done) if metal_done else None,
            "receive_to_metal_callback_ms": percentiles(
                (t - r) * 1e9 for t, r in zip(completed[WARMUP:], received[WARMUP:])) if measured else None,
            "key_ready_to_present_ms": percentiles(ready) if ready else None,
            "key_send_to_present_ms": percentiles(sent) if sent else None,
            "guest_key_to_pong_ms": percentiles(p[2] for p in pongs)}


def channel_metrics(keys, echoes, arrivals):
    ids = [key["sequence"] for key in keys]
    if (not ids or [e["sequence"] for e in echoes] != ids or [i for i, _ in arrivals] != ids or
            not all(early in (0, 1) for _, early in arrivals)):
        raise ValueError("missing or reordered independent input receipt")
    trips = [(echo["returned_s"] - key["sent_s"]) * 1e9 for key, echo in zip(keys, echoes)]
    if not all(t > 0 and math.isfinite(t) for t in trips):
        raise ValueError("invalid input round trip")
    return {"input_rtt_ms": percentiles(trips), "before_ack": sum(x for _, x in arrivals)}


def pacing_metrics(raw, paced, count=BRIDGE_FRAMES, warmup=WARMUP, *, responses=None, pongs=None):
    """Child and compositor both use the Guest's CLOCK_MONOTONIC, never Host time."""
    trace = [tuple(map(int, row)) for row in re.findall(
        r"G2_PACE index=(\d+) start=(\d+) submit=(\d+) returned=(\d+) done=(\d+)\b", raw)]
    commits = list(map(int, re.findall(r"G2_WL_FRAME [^\r\n]+?commit_ns=(\d+)", raw)))
    queued = list(map(int, re.findall(r"G2_WL_INPUT [^\r\n]+?queued_ns=(\d+)", raw)))
    if (len(trace) != count or len(commits) != count or not queued or
            raw.count("G2_PACE ") != count or raw.count("G2_WL_INPUT ") != len(queued) or
            re.findall(r"G2_PACE_END frames=(\d+) paced=(\d+)\b", raw) != [(str(count), str(int(paced)))] or
            len(re.findall(r"[0-9a-f]{64}  g2-pacing\.so\b", raw)) != 1):
        raise ValueError("missing or mismatched client timing trace")
    last = 0
    for i, (n, start, submit, returned, done) in enumerate(trace):
        if not (n == i + 1 and last <= start <= submit <= returned and start > 0 and
                submit <= commits[i] and (not i or commits[i - 1] < commits[i]) and
                (max(returned, commits[i]) <= done if paced else done == 0)):
            raise ValueError("noncausal client timing trace")
        last = done or returned
    starts = [r[1] for r in trace]
    if not all(commits[warmup - 1] < q < starts[-1] for q in queued) or any(
            a >= b for a, b in zip(queued, queued[1:])):
        raise ValueError("out-of-window or reordered key timestamps")
    # A fresh frame starts after the application's input pump. Count the
    # frames already acquired / acquiring but not yet received by the server.
    lead = [bisect_right(starts, q) - bisect_right(commits, q) for q in queued]
    if paced and max(lead) > 1:
        raise ValueError("multiple paced frames outstanding")
    if responses is not None:
        for q, (_, next_frame, dispatch), visible in zip(queued, pongs, responses, strict=True):
            # Guest times only. The pong tags the first not-yet-committed
            # frame; trace can have older work queued, paced cannot.
            if not (commits[next_frame - 2] < q + dispatch < commits[next_frame - 1] and
                    q < starts[visible - 1] and (not paced or visible == next_frame)):
                raise ValueError("noncausal Guest dispatch at frame " + str(visible))
    return {"paced": paced, "started_not_committed": {str(k): lead.count(k) for k in sorted(set(lead))},
            "queued_to_next_acquire_ms": percentiles(starts[bisect_right(starts, q)] - q for q in queued),
            "acquire_to_commit_ms": percentiles(commits[i] - starts[i] for i in range(warmup, count)),
            "commit_interval_ms": percentiles(b - a for a, b in zip(commits[warmup - 1:], commits[warmup:]))}


def display_feedback(samples):
    # A virtual screen can report zero for every drawable. Do not let a
    # broken clock, reordering or partial loss take this telemetry-only path.
    received = [r["received_s"] for r in samples]
    presented = [r["presented_time"] for r in samples]
    if (not received or not all(t > 0 and math.isfinite(t) for t in received)
            or any(a >= b for a, b in zip(received, received[1:]))):
        raise ValueError("invalid frame arrival timestamps")
    if all(t == 0 for t in presented):
        return False
    if (not all(start < end and math.isfinite(end) for start, end in zip(received, presented))
            or any(a >= b for a, b in zip(presented, presented[1:]))):
        raise ValueError("partial or noncausal steady-state display feedback")
    return True


def bridge_metrics(raw, events, extent, reserve, split=False, timed=False, paced=None, sustained=False):
    width, height = extent
    acks = [tuple(map(int, row)) for row in re.findall(
        r"G2_WL_ACK sequence=(\d+) center=(\d+) copy_ns=(\d+)\b", raw)]
    count = STRESS_FRAMES if sustained else BRIDGE_FRAMES
    expected = list(range(1, count + 1))
    def rows(key):
        return [row for row in events if row["event"] == key]
    metal = rows("g2_wayland_metal")
    drawable = sorted(rows("g2_present_drawable"), key=lambda r: r["sequence"])
    if ([row[0] for row in acks] != expected or [row["sequence"] for row in metal] != expected or
            [row["sequence"] for row in drawable] != expected or raw.count("G2_WL_ACK ") != len(expected)):
        raise ValueError("missing or repeated Wayland, Metal or display receipt")
    lines = 9 if all("changed_rows" in row for row in metal) else 1
    if (any(row["center"] != digest or row["pixel_count"] != width * lines or ns <= 0 or
            ("changed_rows" in row) != (lines == 9)
            for row, (_, digest, ns) in zip(metal, acks)) or len({row["center"] for row in metal}) < 2):
        raise ValueError("drawable scanlines do not match the changing wl_shm frames")
    samples = drawable[WARMUP:]
    presented = [row["presented_time"] for row in samples]
    feedback = display_feedback(samples)
    pongs = [tuple(map(int, row)) for row in re.findall(
        r"G2_WL_PONG key=(\d+) next_frame=(\d+) dispatch_ns=(\d+)\b", raw)]
    area = list(map(int, re.findall(r"G2_WL_FRAME [^\r\n]+?non_background=(\d+)", raw)))
    keys = rows("g2_wayland_key")
    clocks = rows("g2_input_clock")
    if len(clocks) != int(timed):
        raise ValueError("missing or unexpected input trace")
    coverage = list(map(int, re.findall(r"G2_WL_FRAME [^\r\n]+?coverage_delta=(\d+)\b", raw))) if sustained else None
    windows = rows("g2_present_window")
    if sustained and len(windows) != 1:
        raise ValueError("need exactly one display profile")
    raw_rgb = raw_rgb_counts(events, metal) if sustained else None
    hashes = None
    if raw_rgb is not None:
        hashes = re.findall(r"G2_WL_FRAME [^\r\n]+?rgb=([0-9a-f]{8})\b", raw)
        if (not timed or not split or paced is None or len(hashes) != count or len(coverage) != count or
                any((raw_rgb[i] or coverage[i]) and hashes[i] == hashes[i-1] for i in range(1, count))):
            raise ValueError("missing or inconsistent full Guest RGB evidence")
    inputs = key_metrics(keys, pongs, area, metal, drawable, reserve, display_feedback=feedback,
                         screen_hz=windows[0]["screen_hz"] if sustained else 60,
                         clock=clocks[0] if clocks else None, sustained=sustained, coverage=coverage,
                         raw_rgb=raw_rgb, hashes=hashes)
    echoes = rows("g2_wayland_key_echo")
    arrivals = [tuple(map(int, row)) for row in re.findall(r"G2_WL_INPUT key=(\d+) before_ack=(\d)\b", raw)]
    if split:
        inputs.update(channel_metrics(keys, echoes, arrivals))
        if sustained:
            inputs["series_ns"].update({
                "input_rtt": [(echo["returned_s"] - key["sent_s"]) * 1e9 for key, echo in zip(keys, echoes)],
                "guest_key_to_pong": [p[2] for p in pongs],
                "guest_copy": [ack[2] for ack in acks[WARMUP:]],
            })
    elif echoes or arrivals:
        raise ValueError("unexpected independent input channel")
    if paced is not None:
        inputs.update(pacing_metrics(raw, paced, count=count, responses=inputs.pop("response_frames", None),
                                     pongs=pongs))
    elif "G2_PACE" in raw:
        raise ValueError("unexpected client timing layer")
    return {**inputs, "samples": len(samples), "metal_verified_rows": len(metal) * lines, "display_feedback": feedback,
            "startup_missing": [r["sequence"] for r in drawable[:WARMUP] if not r["presented_time"]],
            "guest_copy_ms": percentiles(row[2] for row in acks[WARMUP:]),
            "host_notice_to_present_ms": percentiles((r["presented_time"] - r["received_s"]) * 1e9 for r in samples) if feedback else None,
            "present_interval_ms": percentiles((b - a) * 1e9 for a, b in zip(presented, presented[1:])) if feedback else None}


def pool_rollover(events):
    """Require two transport SHM allocations and two concurrently live maps."""
    size = 8 * 1024**2
    live = set()
    pools = 0
    for event in events:
        kind = event["event"]
        if (kind == "g2_venus_reply" and event.get("command") == 268
                and event.get("code") == 0x1100 and event.get("blob_size") == size
                and event.get("blob_id") == 0 and event.get("blob_flags") == 1
                and event.get("blob_mem") == 2):
            pools += 1
        if event.get("bytes") != size or event.get("success") is not True:
            continue
        if kind == "g2_venus_map_callback":
            live.add(event["serial"])
            if pools >= 2 and len(live) >= 2:
                return True
        elif kind == "g2_venus_unmap_callback":
            live.discard(event["serial"])
    return False


def assess(raw, job, *, wayland_extent=None, bridge=False, reserve=False, split=False, timed=False, paced=None,
           sustained=False):
    if sustained and not (bridge and reserve and split and timed and isinstance(paced, bool)
                          and wayland_extent == (1920, 1080)):
        raise ValueError("sustained profile requires 1080p timed split trace/pace bridge")
    aperture, budget = WAYLAND_LIMITS[wayland_extent] if wayland_extent else (16, 16)
    if bridge:
        budget += {(1280, 720): 4, (1920, 1080): 8}[wayland_extent]
    count = STRESS_FRAMES if sustained else BRIDGE_FRAMES if bridge else FRAMES
    events = host_events(raw)
    errors = []

    def need(test, label):
        if not test:
            errors.append(label)

    def only(name):
        matches = [event for event in events if event["event"] == name]
        need(len(matches) == 1, "exactly one " + name)
        return matches[0] if len(matches) == 1 else {}

    need(job["returncode"] == 0 and job["owned_child_reaped"] is True and
         job["supervisor_failure"] is None and not job["cleanup_errors"] and
         0 < job["seconds"] < 180 and
         0 <= job["whole_volume_growth_maximum"] <= job["growth_limit"] == 256 * 1024**2,
         "normal stop within resource guardrails")
    vm, driver = only("g2_vm_started"), only("g2_venus_driver_ok")
    need(vm.get("cpus") == 2 and vm.get("ram_bytes") == 2 * 1024**3 and vm.get("networks") == 0,
         "bounded offline guest")
    need(driver.get("device_id") == 16 and driver.get("capset_id") == 4 and
         driver.get("blob_alignment") == 16384 and driver.get("region_bytes") == aperture * 1024**2,
         "real standard Venus negotiation")
    if wayland_extent:
        frame_count = wayland_frames(raw, wayland_extent, need, count, timed)
        chain = (None, *wayland_extent)
    else:
        headers = ["G2_ICD_FORCED driver=/usr/share/vulkan/icd.d/virtio_icd.json", "G2_WSI_SURFACE headless"]
        device = re.findall(r"G2_WSI_DEVICE vendor=4203 type=(?!4\b)\d+ driver_id=22\b", raw)
        swapchains = list(re.finditer(r"G2_WSI_SWAPCHAIN images=(\d+) width=(\d+) height=(\d+)", raw))
        frames = list(re.finditer(r"G2_WSI_FRAME frame=(\d+) image=(\d+)", raw))
        chain = tuple(map(int, swapchains[0].groups())) if len(swapchains) == 1 else (0, 0, 0)
        numbers = [tuple(map(int, frame.groups())) for frame in frames]
        markers = headers + device + [match.group() for match in swapchains + frames] + [
            "G2_WSI_PASS frames=8", "G2_ICD_GUEST_RESULT exit=0"]
        positions = [raw.find(marker) for marker in markers]
        need(len(device) == 1 and all(raw.count(marker) == 1 for marker in markers) and
             positions == sorted(positions), "ordered stock-ICD, headless, GPU, frame and exit markers")
        need(1 <= chain[0] <= 8 and all(1 <= extent <= 128 for extent in chain[1:]),
             "one bounded swapchain")
        need([frame for frame, _ in numbers] == list(range(1, FRAMES + 1)) and
             all(index < chain[0] for _, index in numbers), "every acquired image rendered and presented in order")
        frame_count = len(numbers)
    replies = [event for event in events if event["event"] == "g2_venus_reply"]
    stop, summary = only("g2_guest_stopped"), only("g2_venus_summary")
    if bridge and wayland_extent == (1920, 1080) and pool_rollover(events):
        budget += 8
    quiet = only("g2_venus_renderer_quiescent")
    zero = ("resources", "maps", "pins", "aliases")
    need(stop and summary and quiet and events.index(quiet) < events.index(stop) < events.index(summary) and
         quiet.get("renderer_closed") is True and
         all(quiet.get(key) == 0 for key in (*zero, "contexts", "alias_pending", "close_result")),
         "native resource closure before VM stop")
    need(replies and summary.get("replies") == len(replies) and all(
         0x1100 <= reply.get("code", 0) < 0x1200 for reply in replies), "every virtio reply successful")
    need(summary.get("renderer_closed") is True and summary.get("native_opens") == summary.get("native_closes") == 1 and
         all(summary.get(key) == 0 for key in (*zero, "failures")) and
         summary.get("gpu_context_fences", 0) >= count and 0 < summary.get("peak_blob_bytes", 0) <= budget * 1024**2,
         "real GPU fences with zero retained ownership and bounded backing")
    metrics = {}
    if bridge:
        only("g2_present_window")
        size, end = only("g2_present_texture"), only("g2_present_disconnected")
        need((size.get("width"), size.get("height")) == wayland_extent and end.get("reason") == "eof"
             and end.get("frames") == count, "matching drawable extent and normal end")
        try:
            metrics = bridge_metrics(raw, events, wayland_extent, reserve, split, timed, paced, sustained)
            need(metrics["display_feedback"], NO_PRESENTATION)
        except (KeyError, ValueError, TypeError) as exc:
            errors.append("bridge: " + str(exc))
    else:
        need("g2_present_window" not in raw, "unexpected native window")
    for marker in ("G2_WSI_FAIL", "G2_WL_FAIL", "G2_GRAPHICS_DATA", "g2_deadline", "g2_forced_stop",
                   "g2_guest_error", "g2_venus_cleanup_debt", "g2_venus_queue_failed", "Kernel panic", "Oops:"):
        need(marker not in raw, "unexpected marker: " + marker)
    return {"accepted": not errors, "errors": errors, "submitted_frames": frame_count,
            "swapchain_images": chain[0], "extent": chain[1:], "renderer_summary": summary,
            "headless": not wayland_extent, "wayland_wsi": bool(wayland_extent), "bridge": bridge,
            "timings": metrics if not errors else {},
            "transport_only": metrics if errors == [NO_PRESENTATION] else {},
            "physical_display": False, "guest_go": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--name", required=True)
    parser.add_argument("--namespace", required=True)
    args = parser.parse_args()
    bridge = bool(re.fullmatch(r"metal-vz-graphics-present-wl-([ritsap]-)?[0-9]{1,3}-(720|hd)", args.namespace))
    wayland = bridge or args.namespace.startswith("metal-vz-graphics-wayland-")
    if not re.fullmatch(r"run[0-9]{1,3}", args.name) or not (
            wayland or args.namespace.startswith("metal-vz-graphics-wsi-")):
        parser.error("owned run and WSI namespace required")
    root = worktree_root(str(Path(__file__).resolve().parent))
    build, evidence = lab_paths(root, metal=True, namespace=args.namespace)
    extent = None
    if wayland:
        extent = {"hd": (1920, 1080), "720": (1280, 720)}.get(args.namespace.split("-")[-1], (128, 128))
        extras = {"G2/Guest/venus-wayland.c", str(build / "xdg-shell.xml")}
    else:
        extras = {"G2/Guest/venus-wsi-smoke.c"}
    if bridge:
        extras.update({"G2/Guest/venus-present.h", "G2/Renderer/Presentation.swift"})
    arm = args.namespace.removeprefix("metal-vz-graphics-present-wl-").split("-")[0]
    paced = (arm == "p") if arm in ("a", "p") else None
    if paced is not None:
        extras.add("G2/Guest/venus-pacing.c")
    profile = "venus-presentation" if bridge else "venus-wayland" if wayland else "venus-headless-wsi"
    log, job_file, manifest, attempt, job = verify_run(root, args.namespace, args.name, profile, extras)
    split = arm in ("i", "s", "a", "p")
    report = assess(log.read_text(errors="replace"), job, wayland_extent=extent, bridge=bridge, split=split,
                    timed=arm in ("s", "t", "a", "p"), reserve=split or arm in ("r", "t"), paced=paced)
    report["renderer"] = job["renderer"]
    report["sha256"] = {str(path): hashlib.sha256(path.read_bytes()).hexdigest()
                        for path in (log, job_file, manifest, attempt)}
    output = evidence / f"{args.name}.wsi-assessment.json"
    with output.open("x") as out:
        json.dump(report, out, indent=2)
    print(json.dumps(report))
    return 0 if report["accepted"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
