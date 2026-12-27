#!/usr/bin/env python3
"""Host presentation via the application kit, distinct from the one-off WSI shim."""
import argparse
from bisect import bisect_right
import hashlib
import json
from pathlib import Path
import re

from Paths import worktree_root
from VenusGraphicsCheck import host_events
from VenusGraphicsReceipt import verify_run
from VenusSessionCheck import lifecycle, require, verify_job

CUBE = "0144bade0e3c150e95c943e1f8a07eba901ab5983465ee8b7cb746c46dfb3373"


def slot_binding(raw, events, bound, size):
    ids = re.findall(r"G2_APP_SLOT resource=([1-9][0-9]*) bytes=" + str(size) + r"(?=[\r\n])", raw)
    require(len(ids) == raw.count("G2_APP_SLOT") == 1 and int(ids[0]) <= 0xffffffff and
            type(bound.get("resource")) is int and bound["resource"] == int(ids[0]) and
            bound.get("type") == 3 and bound.get("bytes") == size,
            "mismatched app slot binding")
    maps = [e for e in events[:events.index(bound)] if e["event"] == "g2_venus_map_callback"]
    require(len(maps) == 1 and maps[0]["bytes"] == size and maps[0]["success"] is True and
            any(e["event"] == "g2_venus_unmap_callback" and e["serial"] == maps[0]["serial"]
                for e in events[events.index(bound) + 1:]), "unpaired app slot")
    return dict(resource=bound["resource"], mapping=maps[0]["serial"], bytes=bound["bytes"])


def quantiles(ns):
    values = sorted(ns)
    return {f"p{p}": values[(p*len(ns)+99)//100-1] for p in (50, 95, 99)}


def profile(raw, frames, pixels, slot, area=640*360):
    if "CW_SHM_" not in raw:
        return None
    payload = re.findall(r"CW_SHM_PAYLOAD ([0-9]+)(?=[\r\n{])", raw)
    require(len(payload) == raw.count("CW_SHM_PAYLOAD") == 1 and
            frames * 16384 <= int(payload[0]) <= frames * area * 4,
            "missing guest image payload")
    if not slot:
        overhead = pixels - int(payload[0])
        require(0 < overhead <= 4096 * frames and overhead % 32 == 0, "unexpected inline overhead")
    result = dict(payload=int(payload[0]))
    for name, count in (("read", frames), ("queue", frames), ("compare", frames-1),
                        ("pack", frames-1), ("transfer", frames)):
        key = "CW_SHM_STAGE " + name
        rows = re.findall(key + r" ((?:[0-9]+ ){5}[0-9]+)(?=[\r\n{])", raw)
        require(len(rows) == raw.count(key) == 1, "expected one " + name)
        n, total, p50, p95, p99, high = map(int, rows[0].split())
        require(n == count and 0 < p50 <= p95 <= p99 <= high <= total <= n * high,
                "unexpected stage samples: " + name)
        result[name] = dict(n=n, total=total, p50=p50, p95=p95, p99=p99, high=high)
    if "CW_SHM_TRANSFER_NS" in raw:
        blocks = re.findall(r"CW_SHM_TRANSFER_NS ([0-9]+) ((?:[0-9]+ ){15}[0-9]+)(?=[\r\n{])", raw)
        require(raw.count("CW_SHM_TRANSFER_NS") == len(blocks) and
                [int(i) for i, _ in blocks] == list(range(frames//16)), "missing transfer trace")
        samples = [int(x) for _, line in blocks for x in line.split()]
        require(min(samples) > 0 and result["transfer"] ==
                dict(n=len(samples), total=sum(samples), high=max(samples), **quantiles(samples)),
                "transfer trace disagrees with guest summary")
        result["transfer_ns"] = samples
    return result


def key_responses(raw, sent):
    logs = re.findall(r"CW_CUBE_KEY ((?:[0-9]+ ){10}[0-9]+)(?=[\r\n{])", raw)
    require(len(logs) == raw.count("CW_CUBE_KEY") == 48 and sent == 41 + 4 * len(logs),
            "missing workload, input edges or visible responses")
    rows = []
    prev_visible = prev_time = 0
    for i, log in enumerate(logs):
        index, base, first, visible, ready, sent_at, image, shown, changed, lines, contour = map(int, log.split())
        require(index == i and prev_visible < base < first <= visible and
                prev_time < ready <= sent_at < image < shown and
                4 <= lines <= 63 and 6 <= contour <= changed <= 63*1920 <= 256 * changed,
                "unbound key response, ambiguous motion or nonmonotonic time")
        rows.append(dict(base=base, first=first, visible=visible, ready=ready, sent=sent_at, image=image,
                         shown=shown, rgb=changed, lines=lines, contour=contour))
        prev_visible, prev_time = visible, shown
    return dict(samples=rows,
                first_not_shown=sum(r["first"] != r["visible"] for r in rows),
                **{f"{a}_to_{b}": quantiles([r[b]-r[a] for r in rows]) for a, b in
                   [("ready", "sent"), ("sent", "image"), ("image", "shown"),
                    ("sent", "shown"), ("ready", "shown")]})


def viewer(raw, events, bridge_digest, *, slot=False, hd=False, keys=False):
    labels = ["G2_ICD_FORCED driver=/usr/share/vulkan/icd.d/virtio_icd.json",
              "G2_APP_PORTS 4", bridge_digest + "  bridge", CUBE + "  /usr/bin/vkcube",
              "G2_APP_UID 61191", "Local US keymap and four VirtIO port permissions OK.",
              "CW_VIEWER_DEMAND 1", "CW_PANEL_MODE ", "Selected GPU 0: Virtio-GPU Venus (Apple",
              "G2_ICD_GUEST_RESULT exit=0"]
    require(all(raw.count(label) == 1 for label in labels) and
            sorted(labels, key=raw.index) == labels, "unexpected guest boot, app, GPU or launch order")
    require(not re.search(r"llvmpipe|lavapipe|VK_ERROR|Error: Custom|SIGABRT|VULKAN ERROR|G2_VKR_UNSUPPORTED",
                          raw, re.I), "unexpected driver, viewer or renderer failure")
    offers = [e for e in events if e["event"].startswith("g2_app_")]
    stops = [e for e in events if e["event"] == "g2_guest_stopped"]
    expected = ["g2_app_accepted", "g2_app_exit", "g2_app_released"]
    if slot:
        expected.insert(1, "g2_app_slot_bound")
    else:
        require("G2_APP_SLOT" not in raw, "unexpected staging allocation")
    require([e["event"] for e in offers] == expected
            and type(offers[0].get("ports")) is int and offers[0]["ports"] == 4
            and type(offers[-2].get("status")) is int and offers[-2]["status"] == 0
            and len(stops) == 1 and events.index(offers[-1]) < events.index(stops[0]),
            "missing viewer success or complete port release")

    def read(key, n):
        rows = re.findall(key + r" ((?:[0-9]+ ){" + str(n - 1) + r"}[0-9]+)(?=[\r\n{])", raw)
        require(len(rows) == 1 and raw.count(key) == 1, "invalid " + key)
        return list(map(int, rows[0].split()))

    mode = read("CW_PANEL_MODE", 4)
    extent = [1920, 1080] if hd else [640, 360]
    area = extent[0]*extent[1]
    target = None
    if hd or "CW_CUBE_EXTENT" in raw or "CW_CUBE_TARGET" in raw:
        require(read("CW_CUBE_EXTENT", 2) == extent, "wrong client image extent")
        target = read("CW_CUBE_TARGET", 2)
        fit = min(1100 / extent[0], 760 / extent[1], 1)
        require(all(abs(a * fit * mode[2] - b) <= 1 for a, b in zip(extent, target)),
                "window size differs from mapped client")
    opening = None
    if "CW_CUBE_OPEN" in raw:
        early, pipeline, image, window, first = read("CW_CUBE_OPEN", 5)
        require(early in (0, 1) and min(pipeline, image, window) > 0 and
                (pipeline <= image if early else pipeline + image < first) and
                image + window + (0 if early else pipeline) <= first + 2, "unexpected viewer timing")
        opening = dict(early=bool(early), pipeline=pipeline, image=image, window=window, first=first)
        if "CW_CUBE_SHELL" in raw:
            hidden, elapsed = read("CW_CUBE_SHELL", 2)
            require(early == hidden == 1 and 0 < elapsed <= image - pipeline + 2, "expected hidden window")
            opening["shell"] = elapsed
    require(read("CW_PANEL_PACING", 1) == mode[3:], "guest clock differs from the negotiated mode")
    cursor, reports = read("CW_VIEWER_CURSOR", 2)
    fields = read("CW_VKCUBE", 11)
    sent, acks, frames, commands, shown, distinct, metadata, pixels, p50, p95, p99 = fields
    retained = read("CW_CUBE_RETAINED", 1)[0] if "CW_CUBE_RETAINED" in raw else 0
    require(0 <= retained < frames and distinct <= frames - retained,
            "retained commits cannot contribute a new image")
    binding = slot_binding(raw, events, offers[1], (8 if hd else 1) << 20) if slot else None
    if keys:
        require(hd and frames == 640 and sent == acks, "incorrect timed cube mode")
        key_us = key_responses(raw, sent)
    else:
        require("CW_CUBE_KEY" not in raw and sent == acks == 5 and frames == 96,
                "unexpected key trace or test length")
        key_us = None
    if slot and keys:
        # Stationary frames can carry no pixels or a small inline patch.
        require(0 < pixels <= frames * (16384 + 32), "unexpected timed staging traffic")
    elif slot:
        require(pixels == frames * 56, "expected exactly one slot notification per frame")
    else:
        require(metadata < pixels <= frames * (area*4 + 4096), "unexpected inline pixel traffic")
    require(all(mode) and cursor == 1 and reports >= 1 and
            32 <= distinct <= shown <= commands <= (704 if keys else 128) and
            (48 if keys else 40) <= shown <= frames and
            metadata > 0 and 0 < p50 <= p95 <= p99,
            "missing frame variation, real presentation, bytes or input acknowledgements")
    return dict(panel_mode=mode, input_acks=acks, cursor_reports=reports, frames=frames, slot=binding,
                guest_ns=profile(raw, frames, pixels, slot, area), opening_us=opening,
                client_extent=extent, window_pixels=target, key_us=key_us,
                commanded=commands, shown=shown, distinct=distinct, retained=retained,
                presented_intervals_us=dict(p50=p50, p95=p95, p99=p99), metadata=metadata, pixels=pixels)


def guest_clock(raw, paced, responses, frames=640):
    """Linux CLOCK_MONOTONIC only. Link to host observations by ordinal, not time."""
    def tuples(tag, width, count):
        blocks = re.findall(tag + r" ([0-9: ]+)(?=[\r\n{])", raw)
        values = [tuple(map(int, row.split(":"))) for block in blocks for row in block.split()]
        require(len(blocks) == raw.count(tag) and len(values) == count and
                all(len(t) == width for t in values), "broken " + tag + " trace")
        return values

    layer = tuples("G2_PCS", 5, frames)
    image = tuples("CW_GUEST_IMAGE", 2, frames)
    inputs = tuples("CW_GUEST_INPUT", 2, 41 + 4 * len(responses))
    require(re.findall(r"G2_PACE_END frames=(\d+) paced=(\d+)\b", raw) ==
            [(str(frames), str(int(paced)))] and
            len(re.findall(r"[0-9a-f]{64}  g2-pacing\.so\b", raw)) == 1,
            "missing Vulkan timing layer")
    # Serial 1/2 are the surface and toplevel records before the first image.
    for events, first in ((image, 3), (inputs, 1)):
        require(all(n == i + first and stamp > (events[i - 1][1] if i else 0)
                    for i, (n, stamp) in enumerate(events)), "reordered guest events")
    last = 0
    for i, (n, start, submit, returned, done) in enumerate(layer):
        require(n == i+1 and 0 < start >= last and start <= submit <= returned and
                submit <= image[i][1] and
                (done >= max(returned, image[i][1]) if paced else done == 0),
                "inconsistent Vulkan and Linux frame order")
        last = done or returned

    started = [r[1] for r in layer]
    forwarded = [t for _, t in image]
    samples = []
    for i, response in enumerate(responses):
        press = inputs[41 + 4*i][1]   # right down after focus and 20 left taps
        frame = response["first"] - 3
        require(0 <= response["base"] - 3 < frame <= response["visible"] - 3 < frames and
                forwarded[response["base"] - 3] < press < forwarded[frame],
                "guest feedback did not bracket input")
        lead = bisect_right(started, press) - bisect_right(forwarded, press)
        require(0 <= lead <= (1 if paced else frames), "too many outstanding paced images")
        samples.append(dict(lead=lead, dispatch_to_image=forwarded[frame] - press,
                            acquire_to_image=forwarded[frame] - started[frame]))
    return dict(paced=paced, samples=samples,
                **{k: quantiles([s[k] for s in samples]) for k in samples[0]})


def check(root, trial, *, slot=False, hd=False, keys=False, layer=None):
    require(not keys or hd, "key tests require --hd")
    require(layer is None or keys and layer in ("trace", "pace"), "layer requires --keys")
    namespace = ("metal-vz-graphics-app-" + ("slot-" if slot else "") +
                 (layer + "-" if layer else "") + ("keys-" if keys else "") + ("hd-" if hd else "") + trial)
    devices = root / ".build" / namespace
    bridge, view = (devices / f"cocoa-way-{name}" for name in ("bridge", "viewer"))
    required = {str(bridge), str(view), str(root / "Renderer/AppWindow.swift"), "G2/Guest/app-window.sh",
                "G2/Renderer/GuestBoundary.swift", "G2/Renderer/Shim.c"}
    if slot:
        required.add("G2/Guest/app-slot.c")
    if layer:
        required.add("G2/Guest/venus-pacing.c")
    log, executed, manifest, attempt, job = verify_run(
        root, namespace, "run" + trial, "venus-graphics", required)
    verify_job(job, "MoltenVK")
    raw = log.read_text(errors="replace")
    events = host_events(raw)
    inputs = json.loads(manifest.read_text())
    result = dict(namespace=namespace, host=lifecycle(events, cube=True, hd=hd),
                  viewer=viewer(raw, events, inputs[str(bridge)], slot=slot, hd=hd, keys=keys),
                  hashes={f.name: hashlib.sha256(f.read_bytes()).hexdigest()
                          for f in (log, executed, manifest, attempt, bridge, view, Path(__file__),
                                    root / "VenusSessionCheck.py", root / "VenusGraphicsReceipt.py")},
                  scope="Arch vkcube to wl_shm, CWT1, Metal presentedTime. Input ACKs are not key-to-photon latency.")
    if layer:
        result["guest_clock_ns"] = guest_clock(raw, layer == "pace", result["viewer"]["key_us"]["samples"])
    else:
        require("G2_PACE_END" not in raw and "CW_GUEST_IMAGE" not in raw, "unrequested tracing")
    path = root / "evidence" / namespace / "app-window.json"
    with path.open("x") as f:
        json.dump(result, f, indent=2, allow_nan=False)
    print(path)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trial")
    parser.add_argument("--slot", action="store_true")
    parser.add_argument("--hd", action="store_true")
    parser.add_argument("--keys", action="store_true")
    parser.add_argument("--layer", choices=("trace", "pace"))
    args = parser.parse_args()
    if not re.fullmatch(r"[0-9]{3}", args.trial):
        parser.error("expected three-digit trial")
    check(worktree_root(str(Path(__file__).resolve().parent)), args.trial,
          slot=args.slot, hd=args.hd, keys=args.keys, layer=args.layer)
