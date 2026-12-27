#!/usr/bin/env python3
"""Validate an offline Zink trial. A clean shutdown alone is not a frame receipt."""
import argparse
import hashlib
import json
from pathlib import Path
import re

from Paths import worktree_root
from VenusGraphicsCheck import host_events
from VenusGraphicsReceipt import verify_run
from VenusPresentationCheck import percentiles
from VenusSessionCheck import ZINK_FRAMES as FRAMES, lifecycle, require, verify_job


def setup_stages(raw, total):
    names = ["display", "initialize", "context", "current", "programs", "buffers"]
    stages = re.findall(r"G2_ZINK_STAGE (\w+) ((?:[0-9]+ ){6}[0-9]+)(?=[\s{])", raw)
    require([name for name, _ in stages] == names and raw.count("G2_ZINK_STAGE ") == len(names),
            "incomplete initialization timing")
    fields = ["ns", "cpu_us", "in_blocks", "major_faults", "minor_faults", "voluntary", "preemptions"]
    data = {name: dict(zip(fields, map(int, row.split()), strict=True)) for name, row in stages}
    require(all(s["ns"] > 0 for s in data.values()) and sum(s["ns"] for s in data.values()) == total,
            "setup duration disagrees with stages")
    return data


def residency(raw, requested):
    records = re.findall(r"G2_ZINK_PAGES (\w+) (\d+) (\d+)(?=[\s{])", raw)
    require(len(records) == 2 and raw.count("G2_ZINK_PAGES ") == 2 and
            [r[0] for r in records] == ["before", "after"] and records[0][2] == records[1][2],
            "missing or inconsistent LLVM cache measurements")
    before, after, size = int(records[0][1]), int(records[1][1]), int(records[0][2])
    require(0 <= before <= size and 0 <= after <= size and 0 < size <= 65536, "invalid page counts")
    knobs = re.findall(r"G2_ZINK_RA before=(\d+) active=(\d+)(?=[\s{])", raw)
    require(len(knobs) == 1 and raw.count("G2_ZINK_RA ") == 1 and
            re.findall(r"G2_ZINK_RESTORED (\d+)(?=[\s{])", raw) == [knobs[0][0]],
            "missing or inconsistent read-ahead restoration")
    original, active = map(int, knobs[0])
    require(active == (requested or original), "read-ahead policy mismatch")
    markers = ["G2_ZINK_RA ", "G2_ZINK_PAGES before", "G2_ZINK_STAGE display", "G2_ZINK_SETUP ",
               "G2_ZINK_PAGES after", "G2_ZINK_FRAME 0 ", "G2_ZINK_PASS ", "G2_ZINK_RESTORED ", "G2_ICD_GUEST_RESULT "]
    idx = [raw.index(k) for k in markers]
    require(idx == sorted(idx), "out-of-order sampling")
    return dict(original_kib=original, active_kib=active, llvm_before=before, llvm_after=after,
                llvm_pages=size, page_bytes=4096)


def measured(raw):
    prefixes = ["G2_ICD_FORCED driver=/usr/share/vulkan/icd.d/virtio_icd.json",
                "G2_ZINK_CAPS vendor=4203 type=1 driver=22 ext=1 khr=1 null=1 ",
                "G2_ZINK_EGL 1.5 vendor=Mesa Project", "G2_ZINK_RENDERER zink Vulkan ",
                "G2_ZINK_GL OpenGL ES ", "G2_ZINK_SETUP ns=",
                "G2_ZINK_PASS frames=120 width=320 height=180 checked=6912000",
                "G2_ICD_GUEST_RESULT exit=0"]
    positions = [raw.find(p) for p in prefixes]
    require(all(raw.count(p) == 1 for p in prefixes) and positions == sorted(positions),
            "missing, duplicate or out-of-order Guest result")
    renderer = re.findall(r"G2_ZINK_RENDERER ([^{}\n\r]+)", raw)
    require(len(renderer) == 1 and "Virtio-GPU Venus (Apple" in renderer[0] and
            "MESA_KOSMICKRISP" in renderer[0], "wrong GPU")
    require(not re.search(r"llvmpipe|lavapipe|VK_ERROR|ZINK: .*failed|G2_ZINK_(?:ERROR|PIXEL_MISMATCH)"
                          r"|G2_VKR_UNSUPPORTED|Kernel panic|Oops:", raw, re.I), "driver or pixel failure")
    times = re.findall(r"G2_ZINK_FRAME (\d+) (\d+) (\d+)(?=[\s{])", raw[positions[5]:positions[6]])
    rows = [tuple(map(int, t)) for t in times]
    require(raw.count("G2_ZINK_FRAME ") == FRAMES and [i for i, _, _ in rows] == list(range(FRAMES))
            and all(0 < a + b < 30_000_000_000 and b > 0 for _, a, b in rows),
            "incomplete ordered Guest readbacks")
    setup = re.findall(r"G2_ZINK_SETUP ns=(\d+)", raw)
    require(len(setup) == 1 and 0 < int(setup[0]) < 30_000_000_000, "unbounded setup")
    phases = setup_stages(raw[:positions[5]], int(setup[0]))
    steady = rows[12:]
    return dict(gles=re.search(r"G2_ZINK_GL ([^{}\n\r]+)", raw)[1], renderer=renderer[0],
                missing_custom_border_color="have_EXT_custom_border_color" in raw,
                checked_pixels=FRAMES * 320 * 180, frames=FRAMES, warmup=12,
                setup_stages=phases, retried_display="failed to create dri2 screen" in raw,
                setup_ms=int(setup[0]) / 1e6, first_frame_ms=sum(rows[0][1:]) / 1e6,
                draw_calls_ms=percentiles(a for _, a, _ in steady),
                readback_ms=percentiles(b for _, _, b in steady),
                draw_to_readback_ms=percentiles(a + b for _, a, b in steady))


def check(root, trial, ra):
    namespace = "metal-vz-graphics-zink-" + (f"ra{ra}-" if ra else "") + trial
    log, job_file, manifest, attempt, job = verify_run(
        root, namespace, "run" + trial, "venus-graphics",
        {"G2/Guest/zink.c", "G2/Guest/zink-caps.c", "G2/Renderer/GuestBoundary.swift",
         "G2/Renderer/Shim.c", str(root / "KosmicKrisp.patch")})
    verify_job(job)
    raw = log.read_text(errors="replace")
    result = dict(namespace=namespace, guest=measured(raw), host=lifecycle(host_events(raw)),
                  cold=residency(raw, ra),
                  hashes={p.name: hashlib.sha256(p.read_bytes()).hexdigest()
                          for p in (log, job_file, manifest, attempt, Path(__file__))},
                  scope="Offscreen ES2, two shader passes, blocking RGBA readback. Not a displayed game or scanout.")
    output = root / "evidence" / namespace / "zink.json"
    with output.open("x") as f:
        json.dump(result, f, indent=2, allow_nan=False)
    print(output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trial")
    parser.add_argument("--ra", type=int, choices=(128, 512), help="disposable guest read-ahead limit (KiB)")
    args = parser.parse_args()
    if not re.fullmatch(r"[0-9]{3}", args.trial):
        parser.error("expected three-digit trial")
    check(worktree_root(str(Path(__file__).resolve().parent)), args.trial, args.ra)
