"""Read-only adapters for the G2 HD assessments. Never call the launch or sealing paths."""
import hashlib
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT))
from Stress import Check as stress_check
from WineControl import Check as wine_check
import VenusPresentationCheck as presentation
import VenusWSICheck as wayland
from Paths import apple_gpu, checked
from VenusGraphicsReceipt import renderer_name

HOST = "Host CACurrentMediaTime"
GUEST = "Guest CLOCK_MONOTONIC"
DIRECT = "macOS CLOCK_MONOTONIC"
HD = presentation.FHD


def require(condition, why):
    if not condition:
        raise ValueError(why)


def resources(summary):
    return {k: summary[k] for k in ("peak_blob_bytes", "resources", "submissions", "gpu_context_fences")}


def bridge(run, renderer, device, binaries, policy, sampling, series, timings, summaries, evidence):
    controls = dict(app="Arch vkcube", version=binaries["/usr/bin/vkcube"], scene="Wayland synthetic keys",
                    resolution="1920x1080", quality="stock vkcube", device=device, pacing=policy,
                    sampling=sampling, compositor=binaries["wayland-test"], layer=binaries["g2-pacing.so"])
    intervals = {"host_receipt": (HOST, series["receipt_interval"]),
                 "guest_commit": (GUEST, series["commit_interval"])}
    if series["present_interval"]:
        intervals["display"] = ("Host MTLDrawable.presentedTime", series["present_interval"])
    copies = series["guest_copy"]
    # Timed memcpy of w*4 bytes per row; excludes diagnostics and any downstream transfer.
    bandwidth = round(HD[0] * HD[1] * 4 * len(copies) / sum(copies), 6)
    telemetry = {k: v for k, v in timings.items() if k.endswith("_ms") and not k.endswith("_interval_ms")}
    telemetry.update(clocks={"guest_*, queued_to_next_acquire, acquire_to_commit": GUEST,
                             "other_ms": HOST, "present": "MTLDrawable.presentedTime"},
                     copy_bandwidth_GB_s={"guest_payload": bandwidth, "copies": len(copies), "clock": GUEST},
                     renderer_by_run=summaries)
    return dict(run=run, backend="Linux ARM64 Venus / " + renderer, controls=controls, intervals=intervals,
                telemetry=telemetry, evidence=evidence, display_feedback="display" in intervals)


def stress(tokens):
    require(all(re.fullmatch("[ap]0[0-9]{2}", t) for t in tokens), "invalid Stress token")
    blocks = [stress_check.block(t, replay=True) for t in tokens]
    check = stress_check.combine(blocks)
    pooled = check["timings"] or check["transport_only"]
    for arm, name in (("a", "trace"), ("p", "paced")):
        pairs = [(r, s) for r, s in blocks if r["arm"] == arm]
        r, first = pairs[0]
        # Concatenate already-differenced intraboot samples, never timestamps.
        series = {k: first[k] + pairs[1][1][k] for k in first}
        info = dict(order=tokens, runtime_sha256=check["runtime_sha256"],
                    log_sha256={b["name"]: b["log_sha256"] for b, _ in pairs})
        yield bridge(name, r["renderer"], r["device"], r["binaries"], "60 Hz VSync; treatment = run name",
                     "ABBA; 8 warmup frames/boot; 160 inputs/boot at 143.7 ms", series, pooled[name],
                     {b["name"]: resources(b["renderer_summary"]) for b, _ in pairs}, info)


def capture(number, namespace, kind):
    folder = ROOT / "evidence" / namespace
    log = ROOT / "evidence" / f"run{number}.log"
    manifest = folder / f"run{number}.sources.json"
    boot = ROOT / ".build" / namespace / "boot-attempt.json"
    saved = json.loads(checked(folder / f"run{number}.{kind}-assessment.json").read_bytes())
    hashes = saved["sha256"]

    def read(path):
        raw = checked(path).read_bytes()
        require(hashlib.sha256(raw).hexdigest() == hashes[str(path)], f"changed evidence: {path.name}")
        return raw

    raw = read(log).decode(errors="replace")
    job = json.loads(read(log.with_suffix(".log.json")))
    sources = json.loads(read(manifest))
    actual = renderer_name(json.loads(read(boot))["owned_environment"], raw, sources)
    require(actual == saved["renderer"], "renderer mismatch")
    return saved, raw, job, sources, manifest, hashes[str(log)]


def wsi(token):
    require(re.fullmatch("[ap][0-9]{3}", token), "invalid short Wayland token")
    ns = f"metal-vz-graphics-present-wl-{token[0]}-{token[1:]}-hd"
    saved, raw, job, _, _, digest = capture(token[1:], ns, "wsi")
    result = wayland.assess(raw, job, wayland_extent=HD, bridge=True, reserve=True, timed=True,
                            split=True, paced=token[0] == "p")
    # Old assessments used a broader error string. Apply today's stricter feedback check.
    require(result["errors"] in ([], [wayland.NO_PRESENTATION]) and all(
        saved[k] == result[k] for k in ("accepted", "transport_only", "timings", "renderer_summary")),
        "failed Wayland replay: " + token)
    data = result["timings"] or result["transport_only"]
    events = wayland.host_events(raw)
    window, = [e for e in events if e["event"] == "g2_present_window"]
    require(window["screen_hz"] == 60, "unexpected screen profile")
    frames = sorted((e for e in events if e["event"] == "g2_present_drawable"),
                    key=lambda e: e["sequence"])[wayland.WARMUP:]
    commits = list(map(int, re.findall(r"G2_WL_FRAME [^\r\n]+?commit_ns=(\d+)", raw)))
    copies = list(map(int, re.findall(r"G2_WL_ACK [^\r\n]+?copy_ns=(\d+)", raw)))
    gaps = stress_check.intervals
    series = dict(receipt_interval=gaps([f["received_s"] for f in frames], 1e9),
                  commit_interval=gaps(commits[wayland.WARMUP:], 1), guest_copy=copies[wayland.WARMUP:],
                  present_interval=gaps([f["presented_time"] for f in frames], 1e9) if data["display_feedback"] else [])
    binaries = {k: v for v, k in re.findall(r"([0-9a-f]{64})  (g2-pacing\.so|wayland-test|/usr/bin/vkcube)\b", raw)}
    policy = "60 Hz VSync; " + ("paced" if data["paced"] else "trace")
    return bridge(token, saved["renderer"], window["device"], binaries, policy,
                  "128 frames; 8 warmup; 32 inputs at 39.7 ms", series, data,
                  {token: resources(result["renderer_summary"])}, dict(log_sha256=digest, key_samples=data["key_samples"]))


def serial(label, backend, clock, raw, controls, checked_stats, evidence):
    samples = re.findall(r"G2_TIMING (\d+) (\d+) (\d+) (\d+) (\d+)(?=\s|\{|$)", raw)
    rows = [tuple(map(int, row)) for i, row in enumerate(samples)
            if i % presentation.BLOCK >= presentation.WARMUP]
    fence = presentation.percentiles(row[1] + row[2] for row in rows)
    require(len(rows) == checked_stats["samples"] == 540 and fence == checked_stats["submit_to_fence_ms"],
            "serial sample mismatch")
    return dict(run=label, backend=backend, controls=controls, evidence=evidence,
                intervals={"serial_period": (clock, [r[4] for r in rows])},
                telemetry=dict(clock=clock, submit_ms=presentation.percentiles(r[1] for r in rows),
                               submit_to_fence_ms=fence), display_feedback=False)


def serial_controls(workload, sources):
    return dict(app="G2 Vulkan", version=workload, scene="serial offscreen draw and readback",
                resolution="1920x1080", device=apple_gpu(), pacing="one fence per iteration",
                quality="/".join(sources[s] for s in ("vert.spv", "frag.spv")),
                sampling="4 x 150; first 15 excluded per block")


def wine(pair):
    require(re.fullmatch("pair-[0-9]+", pair), "invalid Wine pair ID")
    directory = checked(wine_check.OUT / pair, directory=True)
    saved = json.loads(checked(directory / "result.json").read_bytes())
    result = wine_check.recheck(directory)
    require(sorted(saved["order"]) == ["direct", "wine"], "invalid Wine order")
    controls = serial_controls(saved["inputs"]["workload.c"], saved["inputs"])
    for key, backend, log in (("native", "macOS arm64 MoltenVK 1.4.2", "direct.log"),
                              ("wine", "macOS Wine x64 MoltenVK 1.4.2", "wine.log")):
        data = result[key]
        raw = checked(directory / log).read_bytes()
        require(hashlib.sha256(raw).hexdigest() == data["log_sha256"], "changed Wine log")
        clock = DIRECT if key == "native" else "Wine QPC " + data["runtime"].split()[-1]
        yield serial(pair + "/" + key, backend, clock, raw.decode(), controls, data,
                     dict(order=saved["order"], **data))


def venus(number):
    require(re.fullmatch("[0-9]{3}", number), "invalid Venus run number")
    ns = f"metal-vz-graphics-offscreen-bench-{number}-hd"
    saved, raw, job, sources, manifest, digest = capture(number, ns, "presentation")
    result = presentation.assess(raw, job, benchmark=True, offscreen=True, extent=HD)
    renderer = saved["renderer"]
    native, files = presentation.native_control(ROOT, "native-timing" + number, manifest, HD,
                                                kosmickrisp=renderer == "KosmicKrisp")
    require(result["accepted_telemetry"] and saved["accepted_telemetry"] and saved["offscreen"]
            and result["timings"] == saved["timings"] and native == saved["native_submit_control"]
            and all(p.is_relative_to(ROOT) and stress_check.digest(p) == saved["sha256"][str(p)] for p in files),
            "failed offscreen replay: " + number)
    direct = files[0].read_text()
    gpu = apple_gpu()
    require(f"name={gpu}\n" in direct and f"name=Virtio-GPU Venus ({gpu})" in raw, "unexpected device")
    controls = serial_controls(sources["G2/Guest/venus-graphics.c"], {Path(k).name: v for k, v in sources.items()})
    order = "native first" if json.loads(files[1].read_bytes())["started_utc"] < job["started_utc"] else "Venus first"
    yield serial(number + "/native", "macOS arm64 " + renderer, DIRECT, direct, controls, native,
                 dict(order=order, log_sha256=saved["sha256"][str(files[0])]))
    guest = serial(number + "/venus", "Linux ARM64 Venus / " + renderer, GUEST, raw, controls,
                   result["timings"]["venus"], dict(order=order, log_sha256=digest))
    guest["telemetry"]["renderer_by_run"] = {number: resources(result["renderer"])}
    yield guest
