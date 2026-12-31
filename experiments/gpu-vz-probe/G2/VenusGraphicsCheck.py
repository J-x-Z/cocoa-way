#!/usr/bin/env python3
"""Accept bounded stock-Venus offscreen rendering, not WSI or general GPU support."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import sys

sys.dont_write_bytecode = True
from Paths import checked, clone_record, lab_paths, stopped, worktree_root

FRAMES = 8


def expected_pixels():
    red, green = bytes((255, 0, 0, 255)), bytes((0, 255, 0, 255))
    first = b"".join(red if (x < 16) != (y < 16) else green for y in range(32) for x in range(32))
    second = b"".join(green if (x < 16) != (y < 16) else red for y in range(32) for x in range(32))
    return (first + second) * (FRAMES // 2)


def verify_pixels(raw):
    lines = re.findall(r"^G2_GRAPHICS_DATA ([A-Za-z0-9+/=]{1,72})\r?$", raw, re.MULTILINE)
    encoded_bytes = ((FRAMES * 4096 + 2) // 3) * 4
    if len(lines) != (encoded_bytes + 71) // 72:
        raise ValueError("missing or duplicated readback chunks")
    pixels = base64.b64decode("".join(lines), validate=True)
    digest = hashlib.sha256(pixels).hexdigest()
    supplied = re.findall(r"^G2_GRAPHICS_SHA256 ([0-9a-f]{64})\r?$", raw, re.MULTILINE)
    if pixels != expected_pixels() or supplied != [digest]:
        raise ValueError("readback differs from independently computed RGB pattern")
    return pixels, digest


def guest_markers(raw):
    return re.sub(r"(?m)^\[\s*\d+\.\d+\] bash\[\d+\]: (?=G2_(?:GRAPHICS_|ICD_))", "", raw)


def host_events(raw):
    # The supervisor merges stderr (guest serial) and stdout (Host JSON).
    # A serial line may not end before a complete Host record is written.
    return [json.loads(item) for item in re.findall(
        r'\{[^{}\r\n]*"event"\s*:\s*"g2_[a-z0-9_]+"[^{}\r\n]*\}', raw)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--name", required=True)
    parser.add_argument("--namespace", required=True)
    args = parser.parse_args()
    if not re.fullmatch(r"run[0-9]{1,3}", args.name) or not args.namespace.startswith("metal-vz-graphics-"):
        parser.error("owned graphics run and namespace required")
    root = worktree_root(str(Path(__file__).resolve().parent))
    build, evidence = lab_paths(root, metal=True, namespace=args.namespace)
    log = checked(root / "evidence" / (args.name + ".log"))
    job_file = checked(log.with_suffix(".log.json"))
    manifest_file = checked(evidence / (args.name + ".sources.json"))
    raw = guest_markers(log.read_text(errors="replace"))
    job = json.loads(job_file.read_text())
    manifest = json.loads(manifest_file.read_text())
    events = host_events(raw)
    def named(name):
        return [event for event in events if event.get("event") == name]
    errors = []
    def require(value, label):
        if not value: errors.append(label)
    require(job["returncode"] == 0 and job["supervisor_failure"] is None and job["seconds"] < 180
            and job["growth_limit"] == 256 * 1024**2, "bounded normal Host exit")
    starts = named("g2_vm_started")
    require(len(starts) == 1 and starts[0].get("cpus") == 2 and starts[0].get("networks") == 0
            and starts[0].get("ram_bytes") == 2 * 1024**3, "one offline bounded Arch VM")
    drivers = named("g2_venus_driver_ok")
    require(len(drivers) == 1 and drivers[0].get("device_id") == 16 and drivers[0].get("capset_id") == 4
            and drivers[0].get("blob_alignment") == 16384 and drivers[0].get("region_bytes") == 16 * 1024**2,
            "real standard virtio-GPU/Venus negotiation with the graphics-only aperture")
    require(re.search(r"(?m)^G2_GRAPHICS_DEVICE vendor=4203 type=(?!4\b)\d+ driver_id=22 name=", raw),
            "non-CPU Apple-backed Mesa Venus device")
    markers = ["G2_ICD_FORCED driver=/usr/share/vulkan/icd.d/virtio_icd.json",
               "G2_GRAPHICS_RESOURCES image_and_readback_buffer=true",
               "G2_GRAPHICS_PIPELINE stages=vertex,fragment",
               *(f"G2_GRAPHICS_FRAME frame={frame} fence=complete pixels=1024" for frame in range(FRAMES)),
               "G2_GRAPHICS_PIXEL_PASS frames=8 pixels=8192 reused=true",
               "G2_GRAPHICS_GUEST_PASS readback=32768 guest_go=false",
               "G2_ICD_GUEST_RESULT exit=0"]
    positions = [raw.find(marker) for marker in markers]
    require(all(raw.count(marker) == 1 for marker in markers)
            and positions == sorted(positions), "eight ordered Guest draw/copy/fence operations and normal completion")
    try:
        pixels, pixel_sha = verify_pixels(raw)
    except ValueError as error:
        pixels, pixel_sha = None, None
        errors.append(str(error))
    for marker in ("G2_GRAPHICS_FAIL", "g2_deadline", "g2_forced_stop", "g2_guest_error", "g2_stop_callbacks_unsettled",
                   "g2_venus_cleanup_debt", "g2_venus_queue_failed", "g2_venus_map_rejected", "Kernel panic", "Oops:", "BUG:"):
        require(marker not in raw, "failure marker: " + marker)
    replies = named("g2_venus_reply")
    require(replies and all(item["code"] < 0x1200 for item in replies), "all recorded virtio replies successful")
    summaries = named("g2_venus_summary")
    summary = summaries[0] if len(summaries) == 1 else {}
    require(summary.get("replies") == len(replies) and summary.get("renderer_closed") is True
            and summary.get("submissions", 0) > 0 and summary.get("gpu_context_fences") == FRAMES and all(
                summary.get(key) == 0 for key in ("resources", "maps", "pins", "aliases", "failures")), "renderer actually drained")
    require(8 * 1024**2 <= summary.get("peak_blob_bytes", 0) <= 16 * 1024**2
            and any(r.get("command") == 0x10c and r.get("code") == 0x1100
                    and r.get("blob_size") == 8 * 1024**2 for r in replies),
            "actual Mesa command backing accepted within graphics budget")
    quiescent = named("g2_venus_renderer_quiescent")
    stops = named("g2_guest_stopped")
    require(len(stops) == 1 and quiescent and all(events.index(q) < events.index(stops[0])
            and q.get("renderer_closed") is True and all(q.get(key) == 0 for key in (
                "close_result", "contexts", "resources", "maps", "pins", "aliases", "alias_pending"))
            for q in quiescent), "native zero-ownership receipt before normal VM stop")
    maps, unmaps = [named("g2_venus_" + kind + "_callback") for kind in ("map", "unmap")]
    settled = {event["serial"]: event for event in unmaps}
    require(len(maps) == len(unmaps) == len(settled) and len(maps) > 0
            and len({event["serial"] for event in maps}) == len(maps) and all(
                event.get("success") is True and settled.get(event["serial"], {}).get("success") is True
                and settled[event["serial"]]["monotonic_ns"] > event["monotonic_ns"]
                and all(settled[event["serial"]].get(key) == event.get(key) for key in ("host_pointer", "offset", "bytes", "aperture"))
                for event in maps), "balanced real VZ map/unmap callbacks")
    changed = [name for name, digest in manifest.items()
               if hashlib.sha256(checked(root.parent / name).read_bytes()).hexdigest() != digest]
    require(not changed, "runtime source changed: " + ", ".join(changed))
    for name in ("venus-graphics.c", "venus-graphics.vert", "venus-graphics.frag", "venus-graphics-run.sh"):
        require("G2/Guest/" + name in manifest, "missing bound Guest source: " + name)
    require(str(build / "g2-host") in manifest, "missing signed Host binding")
    clone = clone_record(root, metal=True, namespace=args.namespace)
    stopped(build / "root.ext4")
    for path in clone["protected_images"]: stopped(Path(path))
    try:
        os.kill(job["owned_pid"], 0)
        errors.append("owned Host PID still present")
    except ProcessLookupError:
        pass
    if pixels is not None:
        with (evidence / (args.name + ".rgba")).open("xb") as output: output.write(pixels)
    result = {"accepted": not errors, "errors": errors, "scope": "eight stock Venus shader draw/copy/fence/readbacks with buffer reuse, offscreen only",
              "guest_go": False, "wsi": False, "pixel_bytes": len(pixels) if pixels else 0,
              "expected_frames": FRAMES,
              "pixel_sha256": pixel_sha, "renderer_summary": summary, "real_map_count": len(maps), "real_unmap_count": len(unmaps),
              "runtime": job, "sha256": {str(p): hashlib.sha256(p.read_bytes()).hexdigest() for p in (log, job_file, manifest_file)}}
    with (evidence / (args.name + ".graphics-assessment.json")).open("x") as output:
        json.dump(result, output, indent=2)
    print(json.dumps({"accepted": result["accepted"], "errors": errors, "pixel_sha256": pixel_sha}))
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
