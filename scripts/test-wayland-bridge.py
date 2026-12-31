"""A real Linux SHM client on private VirtIO ports. No desktop or network."""
import argparse
import hashlib
import json
import os
import runpy
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TERMINAL = runpy.run_path(str(ROOT / "tests/surface/vm/terminal_pairs.py"))
PAIRS = TERMINAL["PAIRS"]
TARGET = ROOT / "target"
# Keep the pre-pointer-frame provider reproducible for earlier guest runs.
PROBE = TARGET / "lite-provider-next"
CRATE = ROOT / "graphics/wayland-lite"
ARCH = "aarch64-unknown-linux-musl"
FIELDS = ("events", "replaced", "withheld_ns", "metadata_wire_bytes", "acks_wire_bytes",
          "graphics_wire_bytes", "input_wire_bytes", "pixel_bytes")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def percentiles(values):
    n = len(values)
    ordered = sorted(values)
    return {"count": n, **{f"p{q}_ns": ordered[(q * n - 1) // 100] for q in (50, 95, 99)}}


def summarize(text, reference=False, pool=None):
    reports = {}
    samples = {}
    reads = {}
    for line in text.splitlines():
        if line.startswith("CW_READ "):
            _, case, total, crops = line.split()
            if case in reads:
                raise ValueError("duplicate snapshot counters")
            reads[case] = int(total), int(crops)
        if line.startswith("CW_WP "):
            _, count, sent, received = line.split()
            if (not reference or "waypipe" in reports or int(count) != 204
                    or min(int(sent), int(received)) <= 0):
                raise ValueError("unexpected Waypipe reference")
            reports["waypipe"] = dict(events=int(count), sent=int(sent), received=int(received))
        if line.startswith("CW_WL "):
            _, case, *numbers = line.split()
            if case in reports:
                raise ValueError("duplicate case")
            reports[case] = dict(zip(FIELDS, map(int, numbers), strict=True))
        if line.startswith("CW_NS "):
            _, case, phase, name, data = line.split(" ", 4)
            key = case, phase, name
            if key in samples:
                raise ValueError("duplicate measurements")
            samples[key] = json.loads(data)
    expected = {"full", "dirty", "crop", "held", "merged"} | ({"waypipe"} if reference else set())
    if set(reports) != expected or set(reads) != expected:
        raise ValueError("missing bridge scenario")
    for case, row in reports.items():
        held = case in ("held", "merged")
        total, crops = reads[case]
        if not 0 <= crops <= 200 or total != 185241600 - (921600 - 2560) * crops:
            raise ValueError("invalid snapshot counters")
        if case != "waypipe" and crops != {"crop": 200, "held": 121, "merged": 200}.get(case, 0):
            raise ValueError("incorrect snapshot selection")
        row.update(snapshot_read_bytes=total, packed_snapshots=crops)
        if case != "waypipe" and (row["events"] != 204 or row["replaced"] != (79 if held else 0)
                or (row["withheld_ns"] > 0) != held or row["withheld_ns"] < 0
                or min(row[f] for f in FIELDS[3:]) <= 0
                or row["graphics_wire_bytes"] < row["pixel_bytes"]
                or row["pixel_bytes"] != {"full": 185241600, "dirty": 1433600,
                                         "held": 2150400, "crop": 1433600, "merged": 1433600}[case]):
            raise ValueError(f"unexpected workload: {case}")
        phases = {"moving": 120, "withheld": 80} if held else {"moving": 200}
        for phase, count in phases.items():
            for metric in (("image",) if case == "waypipe" else ("dispatch", "client", "image")):
                values = samples.pop((case, phase, metric), None)
                size = 1 if phase == "withheld" and metric == "image" else count
                if (not isinstance(values, list) or len(values) != size
                        or any(type(v) is not int or v <= 0 for v in values)):
                    raise ValueError(f"bad samples: {case} {phase} {metric}")
                if size == 1:
                    row["recovery_ns"] = values[0]
                    continue
                if pool is not None:
                    pool.setdefault((case, phase, metric), []).extend(values)
                row.setdefault(phase, {})[metric] = percentiles(values)
    if samples:
        raise ValueError("unrecognized measurements")
    return reports


def metal_report(raw, frames):
    records = [line.split()[1:] for line in raw.splitlines() if line.startswith("CW_METAL ")]
    if len(records) != 2 * frames or frames < 2:
        raise ValueError("missing Metal pixel checks")
    data = {"full": [], "delta": []}
    for index, (number, path, uploaded, submit, gpu, read) in enumerate(records):
        frame = 1 + index // 2
        values = tuple(map(int, (uploaded, submit, gpu, read)))
        if (int(number) != frame or path != ("full", "delta")[(index + index // 2) % 2]
                or not 0 < values[0] <= 250000 or values[0] % 4
                or ((frame == 1 or path == "full") and values[0] != 250000)
                or min(values[1], values[3]) <= 0 or values[2] < 0):
            raise ValueError("invalid Metal observation")
        if frame == 1:
            continue  # initial allocation and first command
        data[path].append(values)
    result = dict(scope="Two serial paths on identical retained CPU pixels, alternate order, one outstanding command. Excludes first frame.",
                  readback="Wait and download for validation only; not scanout or application latency.",
                  verified_frames=frames, source="Guest XRGB8888 SHM via VirtIO, 250x250, 2x virtual output")
    for path, series in data.items():
        sizes, submit, gpu, read = zip(*series)
        timed = [duration for duration in gpu if duration]
        result[path] = dict(staging_bytes=sum(sizes), partial=sum(n < 250000 for n in sizes),
                            submit=percentiles(submit), wait_and_readback=percentiles(read),
                            gpu_missing=len(gpu) - len(timed), gpu=percentiles(timed) if timed else None)
    if not result["delta"]["partial"]:
        raise ValueError("no partial Metal uploads observed")
    return result


def preview_report(raw, frames, expected_slots=None, *, terminal=False):
    [line] = [s for s in raw.splitlines() if s.startswith("CW_PREVIEW ")]
    submitted, pending, invalid, skipped, staged, visible, inconsistent = map(int, line.split()[1:])
    sizes = [list(map(float, s.split()[1:])) for s in raw.splitlines() if s.startswith("CW_PREVIEW_SIZE ")]
    expected = [(1, 416, 256)] if terminal else [(1, 250, 250), (65, 400, 240)]
    for actual, (frame, width, height) in zip(sizes, expected, strict=True):
        num, w, h, scale = actual
        if num != frame or not 0 < scale <= 8 or (w, h) != (width * scale, height * scale):
            raise ValueError("incorrect drawable backing size")
    rows = [list(map(int, s.split()[1:])) for s in raw.splitlines() if s.startswith("CW_PRESENT_NS ")]
    if (min(pending, invalid, skipped) < 0 or min(staged, submitted) <= 0 or submitted + skipped != frames
            or not 0 <= visible <= frames or inconsistent < 0
            or pending + invalid + inconsistent + len(rows) != submitted
            or any(serial <= 0 or ns <= 0 for serial, ns in rows)
            or any(x[0] >= y[0] for x, y in zip(rows, rows[1:]))):
        raise ValueError("unaccounted Metal frames or invalid displayed time")
    details = [s.split()[1:] for s in raw.splitlines() if s.startswith("CW_PREVIEW_RECEIPTS ")]
    receipts = None
    if details:
        [counts] = details
        values = list(map(int, counts))
        if (len(values) != 5 or min(values) < 0
                or sum(values[:2]) != pending or sum(values[2:]) != invalid):
            raise ValueError("inconsistent Metal callback state")
        receipts = dict(zip(("command_pending", "drawable_pending", "command_failed",
                             "zero_time", "invalid_time"), values, strict=True))
    slots = [s.split()[1:] for s in raw.splitlines() if s.startswith("CW_PREVIEW_SLOTS ")]
    stages = [list(map(int, s.split()[1:])) for s in raw.splitlines() if s.startswith("CW_PREVIEW_STAGES ")]
    timings = None
    if slots or stages or expected_slots is not None:
        [(limit,)] = slots
        if limit not in ("2", "3") or (expected_slots is not None and int(limit) != expected_slots):
            raise ValueError("unexpected Metal drawable limit")
        for (serial, total), (key, update, wait, tail) in zip(rows, stages, strict=True):
            # Each component and the total are independently rounded to ns.
            if serial != key or min(update, wait, tail) < 0 or abs(total - update - wait - tail) > 2:
                raise ValueError("inconsistent drawable timing")
        if stages:
            timings = dict(zip(("update_submit", "next_drawable", "acquired_to_present"),
                               map(percentiles, list(zip(*stages))[1:]), strict=True))
    return dict(scope="host before texture update to Metal presentedTime; not physical scanout",
                drawable_limit=int(limit) if slots else None, stages=timings,
                receipts=receipts,
                sizes_frame_w_h_scale=sizes, staged_bytes=staged, submitted=submitted,
                pending=pending, no_valid_time=invalid, skipped=skipped, confirmed=len(rows),
                unoccluded_at_submit=visible, inconsistent_time=inconsistent,
                host_to_present=percentiles([ns for _, ns in rows]) if rows else None)


def build(tmp, example="bridge", metal=False, arch=ARCH, preview=False, tty_reference=False, viewer=False,
          diff_replay=False, panel_keymap=False, app_slot=False, guest_rustc=None):
    if app_slot and not (viewer and panel_keymap and arch == ARCH):
        raise ValueError("the offline slot lab needs its own ARM64 viewer kit")
    env = dict(os.environ, TMPDIR=str(tmp), CARGO_TARGET_DIR=str(PROBE))
    linux = dict(env, CARGO_NET_OFFLINE="true", RUSTUP_AUTO_INSTALL="0")
    linux.pop("MACOSX_DEPLOYMENT_TARGET", None)
    if guest_rustc is None:
        guest_rustc = Path(subprocess.check_output(
            ["rustup", "which", "--toolchain", "nightly", "rustc"], text=True, env=linux).strip())
    elif not guest_rustc.is_absolute() or not all(
            tool.is_file() and os.access(tool, os.X_OK) for tool in (guest_rustc, guest_rustc.with_name("cargo"))):
        raise ValueError("--guest-rustc requires an absolute executable path with cargo alongside it")
    linux.update(RUSTC=str(guest_rustc), RUSTDOC=str(guest_rustc.with_name("rustdoc")))
    linux[f"CARGO_TARGET_{arch.upper().replace('-', '_')}_LINKER"] = "rust-lld"
    engine = runpy.run_path(str(ROOT / "native/guest/proton/engine.py"))
    engine["check_target"](ROOT, linux, arch)
    cmd = ["build", "--offline", "--locked", "--release",
           "--manifest-path", CRATE / "Cargo.toml", "-j1"]
    extra = ["--features", "metal-check"] if metal else ["--features", "preview"] if preview else []
    if diff_replay:
        extra.extend(["--example", "diff-replay"])
    if viewer:
        subprocess.run(["cargo", "build", "--release", "--offline", "--locked", "-j1",
                        "--manifest-path", ROOT / "graphics/surface-metal/Cargo.toml",
                        "--features", "viewer,app-slot" if app_slot else "viewer",
                        "--bin", "cocoa-way-viewer"], check=True, cwd=ROOT, env=env)
    else:
        subprocess.run(["cargo", *cmd, "--example", example, *extra], check=True, cwd=ROOT, env=env)
    target = ["--example", "bridge"] if example == "bridge" else ["--bin", "cocoa-way-bridge"]
    if panel_keymap:
        target += ["--features", "panel-keymap,app-slot" if app_slot else "panel-keymap"]
    if example == "pointer" or tty_reference:
        target.extend(["--example", example])
    subprocess.run([guest_rustc.with_name("cargo"), *cmd, *target, "--target", arch],
                   check=True, cwd=ROOT, env=linux)


def check_gtk(sent, acked, width, height, light, dark, restored, *, resized=False):
    inputs_ok = sent == acked == 11 if resized else sent == 13 and sent - 2 <= acked <= sent
    if (not inputs_ok
            or not 320 <= width <= 8192 or not 200 <= height <= 8192
            or not 0 <= dark < 400 or not 600 < min(light, restored) <= max(light, restored) <= 1000
            or abs(light - restored) > 80):
        raise ValueError("incomplete GTK input or repaints")


def gtk_report(raw, hashes):
    [line] = [s for s in raw.splitlines() if s.startswith("CW_GTK ")]
    frames, events, sent, acked, width, height, light, dark, restored = map(int, line.split()[1:])
    if not 3 <= frames < events:
        raise ValueError("incomplete GTK input or repaints")
    check_gtk(sent, acked, width, height, light, dark, restored)
    return dict(sha256=hashes, client="Debian arm64 gtk3-widget-factory",
                scope="Light, dark, restored via Ctrl+D; Ctrl+Q. Guest SHM to host raster only.",
                frames=frames, surface_events=events, sent=sent, input_acks=acked, pixels=[width, height],
                bright_permille=[light, dark, restored])


def viewer_cursor_report(raw, enabled, pair):
    [line] = [s for s in raw.splitlines() if s.startswith("CW_VIEWER_CURSOR")]
    tag, lane, n = line.split(" ")
    if (tag != "CW_VIEWER_CURSOR" or lane != str(int(enabled)) or not n.isascii()
            or not n.isdecimal() or not (0 <= int(n) <= (1 << 64) - 1)):
        raise ValueError("invalid viewer cursor receipt")
    if (enabled and int(n) < (2 if pair else 1)) or (not enabled and int(n)):
        raise ValueError("missing or unexpected focused cursor feedback")
    icons = [s for s in raw.splitlines() if s.startswith("CW_VIEWER_ICON")]
    expected = ["CW_VIEWER_ICON A 1 3", "CW_VIEWER_ICON B 5 7"] if pair and enabled else []
    if icons != expected:
        raise ValueError(f"wrong GTK cursor images or hotspots: {icons}")
    return dict(negotiated=enabled, focused_reports=int(n), custom_icons=len(icons))


def viewer_text_report(raw, enabled, png=False):
    events = [s for s in raw.splitlines() if s.startswith(("CW_VIEWER_TEXT", "CW_VIEWER_PNG"))]
    tag = "CW_VIEWER_PNG" if png else "CW_VIEWER_TEXT"
    if (enabled and png) or events != ([f"{tag} A received", f"{tag} B offered"] if enabled or png else []):
        raise ValueError("missing or out-of-order guest clipboard exchange")
    return {"mode": "private-png" if png else "private-utf8" if enabled else "off", "transactions": len(events),
            "general_pasteboard": False, "physical_input": False}


def restarted_viewer(raw, manual=False):
    rows = raw.splitlines()
    marks = [r for r in rows if r.startswith(("CW_REARM", "CW_GUEST_RECOVER", "CW_GUEST_MANUAL"))]
    expected = (["CW_REARM 1 1", "CW_GUEST_MANUAL 1 1"] if manual else
                ["CW_REARM 1 1", "CW_REARM 2 1", "CW_GUEST_RECOVER 2 2"])
    if marks != expected:
        raise ValueError("missing explicit rearm, duplicate refusal or guest confirmation")
    split = rows.index(marks[-2])
    if any(r.startswith(("CW_GTK_WINDOWS", "CW_VIEWER_PNG", "CW_VIEWER_TEXT", "CW_FIREFOX", "CW_PANEL_MODE")) for r in rows[:split]):
        raise ValueError("unexpected completion before the interrupted app closed")
    # A replacement process can reuse a prior surface ID and retry sequence.
    return "\n".join(rows[split + 1:])


def playback_report(raw):
    rows = [row for row in raw.splitlines() if row.startswith("CW_AUDIO_")]
    if rows != ["CW_AUDIO_DEVICE 1 0", "CW_AUDIO_DRAIN a 48000 2 4800", "CW_AUDIO_DRAIN b 48000 2 4800"]:
        raise ValueError("expected one output, no capture and two complete ALSA drains")
    return dict(playback=1, capture=0, rate=48000, channels=2, frames_per_open=4800, drains=2,
                scope="Silent samples accepted by VirtIO Sound, no audible output or latency claim.")


def viewer_retries(raw, zeros):
    expected = ["CW_VIEWER_RETRY", "CW_VIEWER_RESUBMIT", "CW_VIEWER_DELAYED", "CW_VIEWER_RESUBMIT"]
    steps = {}
    counts = [0] * len(expected)
    for line in raw.splitlines():
        if not line.startswith(tuple(expected)):
            continue
        tag, key, generation, serial = line.split(" ")
        if not all(v.isascii() and v.isdecimal() and int(v) > 0 for v in (key, generation, serial)):
            raise ValueError("invalid retry identity")
        token = tuple(map(int, (key, generation, serial)))
        step = steps.get(token, 0)
        if step >= len(expected) or expected[step] != tag:
            raise ValueError("repeated or unexplained drawable retry")
        steps[token] = step + 1
        counts[step] += 1
    immediate, first, delayed, second = counts
    if immediate + delayed > zeros:
        raise ValueError("more retry requests than zero timestamps")
    return dict(retry_requests=immediate + delayed, retry_immediate=immediate,
                retry_delayed=delayed, retry_submitted=first + second)


def panel_mode(raw):
    [line] = [r for r in raw.splitlines() if r.startswith("CW_PANEL_MODE")]
    tag, *fields = line.split()
    if tag != "CW_PANEL_MODE" or not all(v.isascii() and v.isdecimal() for v in fields):
        raise ValueError("invalid panel output fields")
    width, height, scale, mhz = map(int, fields)
    if (not 1 <= scale <= 4 or not 1000 <= mhz <= 1000000 or
            any(not scale <= dim <= 32768 or dim % scale for dim in (width, height))):
        raise ValueError("invalid panel output")
    return dict(width=width, height=height, scale=scale, nominal_millihz=mhz)


def firefox_report(raw, hashes, replay=False):
    marks = [r.split() for r in raw.splitlines() if r.startswith("CW_FIREFOX_STAGE")]
    stages = ["page", "hover", "click", "key", "scroll"]
    if len(marks) != len(stages):
        raise ValueError("missing Firefox stage")
    for row, stage in zip(marks, stages):
        if (row[:2] != ["CW_FIREFOX_STAGE", stage] or len(row) != 4
                or not all(n.isascii() and n.isdecimal() and 1 <= int(n) <= 4096 for n in row[2:])):
            raise ValueError("unexpected Firefox page or input order")
    [line] = [s for s in raw.splitlines() if s.startswith("CW_FIREFOX ")]
    tag, version, *fields = line.split()
    if (tag != "CW_FIREFOX" or version != "1" or len(fields) != 6
            or not all(v.isascii() and v.isdecimal() for v in fields)):
        raise ValueError("invalid Firefox report")
    sent, acks, total, done, shown, zero = map(int, fields)
    expected, stages_shown, limit = (145, 73, 384) if replay else (9, 5, 128)
    if not (sent == acks == expected and stages_shown <= shown <= total <= limit
            and total == done == shown + zero):
        raise ValueError("incomplete Firefox input or presentation")
    return dict(sha256=hashes, client="Debian arm64 Firefox ESR", stages=stages,
                logical=[list(map(int, row[2:])) for row in marks], sent=sent, input_acks=acks,
                submitted=total, completed=done, presented=shown, zero=zero,
                **viewer_retries(raw, zero),
                scope="Private offline VM. Two animation frames after load, then synthetic hover, click, key and scroll with distinct displayed raster changes. Not networking or scanout.")


def firefox_resources(raw):
    def counters(row, fields):
        if len(row) != len(fields) or not all(
                n.isascii() and n.isdecimal() and len(n) <= 20 and int(n) < 2**64 for n in row):
            raise ValueError("invalid Firefox resource counters")
        return dict(zip(fields, map(int, row)))

    # These are independent accounting domains: no guest timestamp is
    # subtracted from a host timestamp, nor guest RSS added to VM memory.
    page, keys, quiet, guest = [row.split() for row in raw.splitlines() if row.startswith(
        ("CW_FIREFOX_PAGE_NS", "CW_FIREFOX_COST", "CW_FF_GUEST_USAGE"))]
    if (page[0] != "CW_FIREFOX_PAGE_NS" or keys[:2] != ["CW_FIREFOX_COST", "keys"]
            or quiet[:2] != ["CW_FIREFOX_COST", "quiet"] or guest[0] != "CW_FF_GUEST_USAGE"):
        raise ValueError("unexpected Firefox resource order")
    fields = ("wall_ns", "user_us", "system_us", "voluntary", "involuntary",
              "package_idle_wakeups", "interrupt_wakeups", "images",
              "control_rx_bytes", "pixels_rx_bytes", "end_resident_bytes", "end_footprint_bytes")
    start = counters(page[1:], ["viewer_to_page_ns"])
    guest = counters(guest[1:], ("user_ns", "system_ns", "max_rss_kib", "minor_faults",
                                "major_faults", "voluntary", "involuntary"))
    if not 0 < start["viewer_to_page_ns"] <= 16_000_000_000 or not guest["max_rss_kib"]:
        raise ValueError("missing first presentation or guest statistics")
    for row in (keys, quiet):
        costs = counters(row[2:], fields)
        wall = costs["wall_ns"]
        if not (0 < wall <= 16_000_000_000 and costs["end_resident_bytes"] and costs["end_footprint_bytes"]):
            raise ValueError("missing viewer resource statistics")
        if row[1] == "keys" and (costs["images"] < 64 or not costs["pixels_rx_bytes"]
                                 or not costs["control_rx_bytes"]):
            raise ValueError("missing browser traffic")
        if row[1] == "quiet" and wall < 2_000_000_000:
            raise ValueError("incomplete browser quiet interval")
        costs["cpu_one_core_percent"] = round(100_000 * (costs["user_us"] + costs["system_us"]) / wall, 4)
        start[row[1]] = costs
    return dict(viewer=start, guest_wait4=guest)


def firefox_trials(raw, hashes, compare_source=False, fixed_slots=3, resources=False, regions=False):
    if regions:
        fixed_slots, compare_source, resources = 2, False, True
    sections = raw.split("CW_TRIAL ")
    if len(sections) != 5 or sections[0].strip():
        raise ValueError("expected four Firefox boots")
    trials, pooled = [], {}

    def summary(samples):
        result = {}
        for lane, rows in (("local", samples[::2]), ("large", samples[1::2])):
            result[lane] = {name: percentiles([r[col] for r in rows]) for col, name in enumerate(
                ("key_to_inspected", "inspected_to_draw", "draw_cpu", "draw_to_presented", "key_to_presented"))}
            result[lane]["mean_first_damage_pixels"] = sum(r[-1] for r in rows) // len(rows)
        return result

    size = None
    for index, candidate in enumerate((False, True, True, False), 1):
        slots = fixed_slots if compare_source or regions else (2 if candidate else 3)
        demand = regions or (candidate and compare_source)
        source = "worker" if demand else "link"
        label, _, text = sections[index].partition("\n")
        flags = [s for s in text.splitlines() if s.startswith("CW_VIEWER_DEMAND")]
        if flags != (["CW_VIEWER_DEMAND 1"] if demand else []):
            raise ValueError("wrong Firefox drawable source")
        check = firefox_report(text, {}, replay=True)
        if size is None:
            size = check["logical"][0]
        marks = [r.split() for r in text.splitlines() if r.startswith("CW_FIREFOX_KEY")]
        if label != str(index) or len(marks) != 68 or check["logical"] != [size] * len(check["stages"]):
            raise ValueError("inconsistent Firefox boot, sample count or window size")
        records = []
        for seq, row in enumerate(marks):
            if (len(row) != 8 or row[:3] != ["CW_FIREFOX_KEY", str(slots), str(seq)]
                    or not all(n.isascii() and n.isdecimal() for n in row[3:])):
                raise ValueError("wrong Firefox sample or drawer order")
            examined, draw, submitted, shown, pixels = map(int, row[3:])
            if not (0 < examined <= draw <= shown <= 16_000_000_000
                    and draw <= submitted <= 16_000_000_000 and 0 < pixels <= 64 * 4096**2):
                raise ValueError("invalid Firefox clocks or damage")
            if seq >= 4:
                records.append((examined, draw-examined, submitted-draw, shown-draw, shown, pixels))
        damage = "regions" if regions and candidate else "rect-diff"
        group = damage if regions else source if compare_source else str(slots)
        pooled.setdefault(group, []).extend(records)
        trials.append(dict(slots=slots, source=source, timing=summary(records),
                           cursor=viewer_cursor_report(text, True, False),
                           **{k: v for k, v in check.items()
                              if k in ("input_acks", "presented", "zero") or k.startswith("retry_")}))
        if resources:
            if [s for s in text.splitlines() if s.startswith("CW_FF_DAMAGE")] != [f"CW_FF_DAMAGE --{damage}"]:
                raise ValueError("wrong Firefox guest damage strategy")
            trials[-1]["damage"] = damage
            trials[-1]["resources"] = firefox_resources(text)
    scope = "Host synthetic key to first sampled raster inspection and confirmed Metal presentedTime; draw_cpu includes commit return, not display. First damage area is not wire bytes. No HID or scanout."
    if resources:
        scope += (" Mac viewer only: check setup to first test page; 64 keys, 500 ms settle, then 2 s without "
                  "input (not necessarily without frames). CWT1 metadata/pixel RX through latest inspected image, "
                  "including headers. Kernel wakeup categories, not total wakes or watts. Linux wait4 covers "
                  "the bridge and reaped children for the full run; max RSS is not aggregate memory.")
    return dict(sha256=hashes, trials=trials, logical=size, warmup_per_boot=4, page_settle_ms=0, page_ready_raf=2,
                pooled={k: summary(v) for k, v in pooled.items()},
                scope=scope)


def qt_report(raw, hashes, scale):
    stages = [s for s in raw.splitlines() if s.startswith("CW_QT_STAGE")]
    if stages != ["CW_QT_STAGE red", "CW_QT_STAGE blue", "CW_QT_STAGE green"]:
        raise ValueError("missing Qt window, click or keyboard response")
    [line] = [s for s in raw.splitlines() if s.startswith("CW_QT") and not s.startswith("CW_QT_STAGE")]
    tag, version, actual, *fields = line.split(" ")
    if (tag != "CW_QT" or version != "1" or scale not in (1, 1.5, 2) or actual != str(scale)
            or len(fields) != 6 or not all(v.isascii() and v.isdecimal() for v in fields)):
        raise ValueError("invalid Qt scale or viewer report")
    sent, acks, total, done, shown, zero = map(int, fields)
    if not (sent == acks == 7 and 3 <= shown <= total <= 128 and total == done == shown + zero):
        raise ValueError("incomplete Qt input or presentation")
    return dict(sha256=hashes, client="Debian arm64 Qt Quick software", sent=sent, input_acks=acks,
                submitted=total, completed=done, presented=shown, zero=zero,
                **viewer_retries(raw, zero), scale=scale, logical=[480, 300],
                pixels=[int(480 * scale), int(300 * scale)], stages=["red", "blue", "green"],
                scope="Qt SHM to Metal, full raster checks, synthetic click and key. Not scanout.")


def gtk_tree_report(raw, hashes):
    stages = [s for s in raw.splitlines() if s.startswith("CW_TREE_STAGE")]
    if stages != ["CW_TREE_STAGE blue", "CW_TREE_STAGE green", "CW_TREE_STAGE bare"]:
        raise ValueError("missing GTK child attach, move or removal")
    [line] = [s for s in raw.splitlines() if s.startswith("CW_GTK_TREE")]
    tag, version, *fields = line.split(" ")
    if (tag != "CW_GTK_TREE" or version != "1" or len(fields) != 6
            or not all(v.isascii() and v.isdecimal() for v in fields)):
        raise ValueError("invalid GTK tree report")
    sent, acks, total, done, shown, zero = map(int, fields)
    if not (sent == acks == 8 and 3 <= shown <= total <= 128 and total == done == shown + zero):
        raise ValueError("incomplete input or child presentation")
    return dict(sha256=hashes, client="GTK3 synchronized subsurface", sent=sent, input_acks=acks,
                submitted=total, completed=done, presented=shown, zero=zero,
                **viewer_retries(raw, zero), tree_stages=["blue", "green", "bare"],
                scope="Root-clipped SHM, full image checks and synthetic clicks on child then parent. Not scanout.")


def gtk_menu_report(raw, hashes):
    red, edge, blue, menu, green = [s for s in raw.splitlines() if s.startswith("CW_MENU_STAGE")]
    if (red, blue, green) != ("CW_MENU_STAGE red", "CW_MENU_STAGE blue", "CW_MENU_STAGE green"):
        raise ValueError("missing GTK menu activation or redraw")
    rectangles = {}
    for expected, data in (("edge", edge), ("popup", menu)):
        prefix, stage, x, y, w, h = data.split(" ")
        x, y, w, h = map(int, (x, y, w, h))
        if (prefix != "CW_MENU_STAGE" or stage != expected or not 1 <= w <= 4096
                or not 1 <= h <= 4096 or not 0 <= x + w // 2 < 480 or not 0 <= y + h // 2 < 300):
            raise ValueError("unreachable menu item")
        if stage == "edge" and x <= 15 < x + w and y <= 15 < y + h:
            raise ValueError("dismissal would activate the menu")
        rectangles[stage] = [x, y, w, h]
    [line] = [s for s in raw.splitlines() if s.startswith("CW_GTK_MENU")]
    tag, version, *fields = line.split(" ")
    if (tag != "CW_GTK_MENU" or version != "1" or len(fields) != 6
            or not all(v.isascii() and v.isdecimal() for v in fields)):
        raise ValueError("invalid GTK menu report")
    sent, acks, submitted, completed, shown, zero = map(int, fields)
    if not (sent == acks == 17 and 5 <= shown <= submitted <= 128 and
            submitted == completed == shown + zero):
        raise ValueError("incomplete menu input or presentation")
    return dict(sha256=hashes, client="GTK3 context menu", sent=sent, input_acks=acks,
                submitted=submitted, completed=completed, presented=shown, zero=zero,
                **viewer_retries(raw, zero), **rectangles,
                scope="Dismiss at edge, reopen, select Apply and restore parent focus. Synthetic input; not scanout.")


def gtk_windows_report(raw, hashes):
    [line] = [s for s in raw.splitlines() if s.startswith("CW_GTK_WINDOWS")]
    tag, version, *values = line.split(" ")
    if (tag != "CW_GTK_WINDOWS" or version not in ("1", "2") or len(values) != 7
            or not all(v.isascii() and v.isdecimal() for v in values)):
        raise ValueError("invalid multi-window report")
    sent, acked, total, done, shown, zero, missing = map(int, values)
    if not (sent == acked == 8 and 4 <= total <= 128 and total == done == shown + zero + missing):
        raise ValueError("incomplete multi-window input or Metal commands")
    windows = {}
    for line in raw.splitlines():
        if not line.startswith("CW_GTK_WINDOW "):
            continue
        _, name, count, confirmed = line.split(" ")
        if (version != "2" or name not in ("A", "B") or name in windows
                or not all(n.isascii() and n.isdecimal() for n in (count, confirmed))
                or int(count) < 2 or int(confirmed) > int(count)):
            raise ValueError("invalid per-window receipt")
        windows[name] = dict(submitted=int(count), presented=int(confirmed))
    if version == "2" and (len(windows) != 2 or sum(w["presented"] for w in windows.values()) != shown
                           or sum(w["submitted"] for w in windows.values()) != total):
        raise ValueError("window receipts do not match the aggregate")
    return dict(sha256=hashes, client="GTK3 two windows", sent=sent, input_acks=acked,
                windows=windows or None, **viewer_retries(raw, zero),
                submitted=total, completed=done, presented=shown, zero=zero, missing=missing,
                scope="GTK A red to blue, B green to yellow, close B then A. Not physical scanout.")


def host_sweep_report(raw):
    [row] = [s.split() for s in raw.splitlines() if s.startswith("CW_HOST_SWEEP")]
    if (len(row) != 4 or row[:2] != ["CW_HOST_SWEEP", "8"]
            or not all(v.isascii() and v.isdecimal() for v in row[2:])):
        raise ValueError("invalid host sweep")
    submitted, presented = map(int, row[2:])
    if not 0 < presented <= submitted <= 7:
        raise ValueError("missing or inconsistent presentation during live resize")
    return dict(requests=8, submitted=submitted, presented=presented)


def host_resize_report(raw):
    rows = [s.split() for s in raw.splitlines() if s.startswith("CW_HOST_RESIZE")]
    if len(rows) != 8:
        raise ValueError("incomplete host resize cycle")
    result = []
    for index, row in enumerate(rows, 1):
        if (len(row) != 6 or row[0] != "CW_HOST_RESIZE" or row[1] != str(index)
                or not all(v.isascii() and v.isdecimal() for v in row[2:])):
            raise ValueError("invalid host resize receipt")
        w, h, pixels_w, pixels_h = map(int, row[2:])
        scale = min(index, 8-index)
        if (w, h) != (780 + 32 * scale, 460 + 24 * scale) or not (pixels_w and pixels_h):
            raise ValueError("unexpected host resize extent")
        result.append(dict(logical=[w, h], pixels=[pixels_w, pixels_h]))
    return result


def viewer_gtk_report(raw, hashes):
    [line] = [s for s in raw.splitlines() if s.startswith("CW_VIEWER_GTK")]
    tag, version, *values = line.split(" ")
    if (tag != "CW_VIEWER_GTK" or (version, len(values)) not in (("1", 12), ("2", 14))
            or not all(v.isascii() and v.isdecimal() for v in values)):
        raise ValueError("invalid GTK viewer report")
    (sent, acked, light, dark, restored, submitted, completed,
     presented, zero, missing, width, height, *final) = map(int, values)
    resized = version == "2"
    check_gtk(sent, acked, width, height, light, dark, restored, resized=resized)
    if resized:
        w, h = final
        if (final == [width, height] or not 1620 <= w <= 4096 or not 875 <= h <= 4096
                or w * h * 4 > 8 << 20):
            raise ValueError("missing GTK window resize")
    if submitted < 3 + resized or completed != submitted or presented + zero + missing != submitted:
        raise ValueError("incomplete GTK viewer receipts")
    return dict(sha256=hashes, client="Debian arm64 gtk3-widget-factory",
                scope="Guest virtual surface pixels via run-virtio; viewer Metal receipts, not physical scanout.",
                sent=sent, input_acks=acked, pixels=[width, height], bright_permille=[light, dark, restored],
                submitted=submitted, completed=completed, presented=presented, zero=zero, missing=missing,
                **viewer_retries(raw, zero),
                **(dict(resized_pixels=final, close="xdg_toplevel.close") if resized else {}))


def terminal_report(raw, hashes, rounds=0, waypipe=False):
    rows = raw.splitlines()
    if not rounds:
        TERMINAL["guest_stages"](rows)
    if any(s.startswith("CW_PTY_CAPTURE") for s in rows):
        raise ValueError("unexpected pixel capture in terminal timing run")
    [line] = [s for s in rows if s.startswith(("CW_TERM ", "CW_TTY_WAYPIPE "))]
    if waypipe != line.startswith("CW_TTY_WAYPIPE "):
        raise ValueError("unexpected terminal transport")
    fields = line.split()[1:]
    data = {k: int(v) for k, v in (f.split("=", 1) for f in fields)}
    required = {"frames", "full", "events", "keys", "focus", "prompt_ns", "response_ns",
                "exit_ns", "green", "blue", "prompt_pixels", "response_pixels",
                "prompt_ink", "response_ink", "ink_changed"}
    required.update(("sent_bytes", "received_bytes", "total_bytes", "wire_bytes") if waypipe else ("acks", "pixel_bytes"))
    tails = {key: data.pop(key, -1) for key in ("host_tail", "guest_tail")} if waypipe else {}
    if (set(data) != required or len(fields) != len(required) + len(tails) or min(data.values()) < 1
            or (waypipe and (not 0 <= tails["host_tail"] < min(4097, data["received_bytes"])
                             or not 0 <= tails["guest_tail"] < min(4097, data["sent_bytes"])))
            or not data["full"] <= data["frames"] < data["events"] or data["frames"] < 2 + rounds
            or data["keys"] != 12 + 4 * rounds
            or (not waypipe and data["acks"] != data["focus"] + data["keys"])
            or (waypipe and not data["sent_bytes"] + data["received_bytes"] == data["total_bytes"] < data["wire_bytes"])
            or not data["prompt_pixels"] // 2 < data["green"] <= data["prompt_pixels"]
            or not data["response_pixels"] // 2 < data["blue"] <= data["response_pixels"]
            or data["ink_changed"] != 1 or min(data["prompt_ink"], data["response_ink"]) < 16):
        raise ValueError("incomplete terminal evidence")
    data.update(tails)
    return dict(sha256=hashes, client="Debian arm64 weston-terminal 14.0.2-1",
                scope="guest PTY with fixed lines; host keyboard to first matching raster, not presentation",
                input_events=data.get("acks"), frames=data["frames"], terminal=data)


def capture_geometry(raw, size):
    capture, mode = raw.splitlines()
    tag, w, h, frames, rounds = capture.split()
    if (tag != "CW_PTY_CAPTURE" or mode != "CW_PTY_MODE rect" or (frames, rounds) != ("130", "128")
            or not all(v.isascii() and v.isdecimal() for v in (w, h))
            or not 256 < int(w) <= 16384 or not 128 < int(h) <= 16384
            or size != int(w) * int(h) * 4 * int(frames) or size > 1 << 30):
        raise ValueError("invalid numbered PTY capture")
    return int(w), int(h), int(frames)


def replay_report(raw, hashes, width, height, frames):
    header, *rows = raw.splitlines()
    stride = width * 4
    if header != (f"REPLAY {width}x{height} stride={stride} frames={frames} verified=true "
                  "stats=sum/p50/p95/p99 scan=both_operands_budget metadata=72+16N"):
        raise ValueError("unverified or mismatched PTY replay")
    methods = {}
    common = "scan_budget_B scratch_copy_B payload_B metadata_B commit_B cap_fallback total_ns"
    for method, row in zip(("forward", "rows", "blocks", "regions"), rows, strict=True):
        tag, name, pairs, *fields = row.split()
        if (tag, name, pairs) != ("REPLAY", f"method={method}", f"pairs={frames - 1}"):
            raise ValueError("missing replay comparisons")
        stats = methods[method] = {}
        names = common + (" scan_pack" if method == "blocks" else " scan_ns pack_ns")
        for key, field in zip(names.split(), fields, strict=True):
            label, value = field.split("=")
            if label != key:
                raise ValueError("unexpected replay metric")
            if key == "scan_pack":
                if value != "fused":
                    raise ValueError("invalid block replay")
                stats[key] = value
                continue
            numbers = value.split("/")
            if not all(v.isascii() and v.isdecimal() for v in numbers):
                raise ValueError("invalid replay statistics")
            total, p50, p95, p99 = map(int, numbers)
            if not p50 <= p95 <= p99 <= total:
                raise ValueError("inconsistent replay statistics")
            stats[key] = dict(sum=total, p50=p50, p95=p95, p99=p99)
    return dict(sha256=hashes, client="Debian arm64 weston-terminal 14.0.2-1",
                scope="Offline CPU diff only. Excludes capture, VM, transport, input and presentation.",
                source="rect: primary PTY prompt, response, then markers 1..128; packed BGRA",
                frames=frames, width=width, height=height, stride=stride, capture_bytes=frames * stride * height,
                replay=dict(verified=True, pairs=frames - 1, scan="both_operands_budget",
                            metadata="72+16N", methods=methods))


def replay_terminal(run, launch, replay, hashes):
    # TemporaryFile unlinks before capture. Closing the last descriptor after
    # replay also discards partial runs on errors, without any pathname cleanup.
    space = os.statvfs(run)
    if space.f_bavail * space.f_frsize < 1 << 30:
        raise ValueError("need 1 GiB free for the bounded PTY replay")
    with tempfile.TemporaryFile(dir=run, buffering=0) as pixels:
        raw = launch(pixels)
        w, h, frames = capture_geometry(raw, os.fstat(pixels.fileno()).st_size)
        pixels.seek(0)
        output = subprocess.check_output([replay, str(w), str(h), str(w * 4), "/dev/fd/0"],
                                         stdin=pixels, text=True, env={"LC_ALL": "C"}, timeout=120)
        result = replay_report(output, hashes, w, h, frames)
        print(output, end="")
        return result


def typed_preview(raw, frames, slots, pixels):
    stats = preview_report(raw, frames, slots, terminal=True)
    rows = raw.splitlines()
    offsets = [list(map(int, s.split()[1:])) for s in rows if s.startswith("CW_PREVIEW_KEY ")]
    # One media-clock anchor per submitted marker, including missing feedback.
    # A missing or zero-time callback is never a substitute for presentation.
    starts = dict(offsets)
    if (not stats["receipts"] or stats["inconsistent_time"]
            or stats["staged_bytes"] != stats["submitted"] * pixels * 4
            or len(offsets) != stats["submitted"] or len(starts) != len(offsets)
            or list(starts) != sorted(starts)
            or any(not 1 <= index <= frames or ns <= 0 for index, ns in offsets)):
        raise ValueError("inconsistent terminal staging or key anchors")
    observed = [None] * frames
    for row in rows:
        if row.startswith("CW_PRESENT_NS "):
            index, ns = map(int, row.split()[1:])
            if index not in starts:
                raise ValueError("unmatched terminal presentation")
            observed[index - 1] = starts[index] + ns
    return dict(**stats, key_to_update=percentiles(list(starts.values())),
                key_to_present_ns=observed)


def typed_trials(raw, hashes, comparison=None, preview_slots=None, paced=False):
    rounds = 128
    parts = raw.split("CW_TRIAL ")
    if len(parts) != 5 or parts[0].strip():
        raise ValueError("expected four terminal VM boots")
    a, b = PAIRS[comparison or "rows"]
    measured_streams = b == "vsock-fused" or TERMINAL["repaint"](comparison)
    trials, pool = [], {a: [], b: []}
    for index, mode in enumerate((a, b, b, a), 1):
        number, _, body = parts[index].partition("\n")
        rows = body.splitlines()
        if number != str(index) or [s for s in rows if s.startswith("CW_PTY_MODE ")] != ["CW_PTY_MODE " + mode]:
            raise ValueError("terminal boot order or mode mismatch")
        TERMINAL["socket_receipts"](rows, mode)
        data = terminal_report(body, hashes, rounds, mode == "waypipe")["terminal"]
        if mode != "waypipe":
            totals = [s.split()[1:] for s in rows if s.startswith("CW_PTY_WIRE ")]
            if totals or a == "waypipe" or measured_streams:
                [[total]] = totals
                data["wire_bytes"] = int(total)
                if data["wire_bytes"] <= data["pixel_bytes"]:
                    raise ValueError("missing input or control traffic")
        split = [s.split()[1:] for s in rows if s.startswith("CW_PTY_TRAFFIC ")]
        if split or (mode != "waypipe" and measured_streams):
            [counts] = split
            traffic = dict(zip(("startup", "typing", "end"), map(int, counts), strict=True))
            if (min(traffic.values()) < 0 or not traffic["typing"]
                    or sum(traffic.values()) != data["pixel_bytes"]):
                raise ValueError("inconsistent terminal channel counts")
            data["pixel_bytes_by_stage"] = traffic
        measured = [s.split()[1:] for s in rows if s.startswith("CW_TYPED ")]
        if len(measured) != rounds or any(len(row) != 2 or row[0] != str(i) or int(row[1]) <= 0
                                         for i, row in enumerate(measured, 1)):
            raise ValueError("missing or out-of-order terminal responses")
        samples = [int(row[1]) for row in measured]
        pool[mode].extend(samples)
        resources = [s.split()[1:] for s in rows if s.startswith("CW_PTY_USAGE ")]
        usage = None
        if resources or comparison:
            [metrics] = resources
            usage = dict(zip(("user_ns", "system_ns", "max_rss_kib", "minor_faults", "major_faults",
                              "voluntary_switches", "involuntary_switches"), map(int, metrics), strict=True))
            if min(usage.values()) < 0 or not usage["max_rss_kib"]:
                raise ValueError("invalid guest wait4 metrics")
        trial = dict(boot=index, mode=mode, terminal=data, samples_ns=samples, guest_wait4=usage,
                     **percentiles(samples))
        gaps = [s.removeprefix("CW_PTY_GAPS ") for s in rows if s.startswith("CW_PTY_GAPS")]
        if paced or preview_slots is not None:
            [encoded] = gaps
            intervals = json.loads(encoded)
            if (not isinstance(intervals, list) or len(intervals) != rounds - 1
                    or any(type(n) is not int or n < (31 + i * 7 % 17) * 1_000_000
                           for i, n in enumerate(intervals))):
                raise ValueError("wrong terminal input cadence")
            trial["key_intervals"] = percentiles(intervals)
        elif gaps:
            raise ValueError("unexpected pacing in continuous comparison")
        if preview_slots is not None:
            trial["preview"] = typed_preview(body, rounds, preview_slots, data["response_pixels"])
        elif any(s.startswith(("CW_PREVIEW", "CW_PRESENT_NS")) for s in rows):
            raise ValueError("unexpected preview in raster-only comparison")
        if "vsock-fused" in (a, b):
            trial["vsock_connections"] = 3 if mode == "vsock-fused" else 0
        colors = [row for row in rows if row.startswith("CW_PTY_REPAINT")]
        repaint = TERMINAL["repaint"](comparison)
        if colors != ([f"CW_PTY_REPAINT {rounds}"] if repaint else []):
            raise ValueError(f"wrong repaint evidence in boot {index}: {colors}")
        if repaint:
            trial["repaints"] = rounds
        stages = TERMINAL["guest_stages"](rows, comparison)
        if stages:
            trial["guest_stages"] = stages
        trials.append(trial)
    if len({(t["terminal"]["prompt_pixels"], t["terminal"]["response_pixels"]) for t in trials}) != 1:
        raise ValueError("terminal sizes differ across boots")
    result = dict(sha256=hashes, client="Debian arm64 weston-terminal 14.0.2-1", trials=trials,
                scope="Host synthetic character + Enter to corresponding PTY marker in host raster; no scanout",
                **(dict(guest_stages_scope="Eligible large frames only, not keyed to PTY markers. Each total_ns "
                                           "sums one stage within a boot, not end-to-end latency.")
                   if comparison == "fused-profile" else {}),
                bytes_scope="wire_bytes covers both directions on data streams including framing and QA handshakes, "
                            "excluding lower-level VirtIO/VM socket headers; "
                            "pixel_bytes is CWT1 graphics only. Waypipe has no per-key ACK; host_tail and "
                            "guest_tail count port bytes not accepted by each local socket at shutdown.",
                aggregation="ABBA; nearest rank of raw samples per mode",
                pooled={mode: dict(**percentiles(samples), **{
                    key: sum(t["terminal"][key] for t in trials if t["mode"] == mode)
                    for key in ("pixel_bytes", "frames", "full", "keys", "acks", "wire_bytes")
                    if all(key in t["terminal"] for t in trials if t["mode"] == mode)})
                    for mode, samples in pool.items()})
    if preview_slots is not None:
        panels = [t["preview"] for t in trials]
        if any(p["sizes_frame_w_h_scale"] != panels[0]["sizes_frame_w_h_scale"] for p in panels):
            raise ValueError("terminal backing scale changed between boots")
        result["preview_scope"] = ("31..47 ms synthetic spacing, full uploads on verified PTY markers. "
                                   "key_to_present spans host stimulus to Metal presentedTime on one host clock; "
                                   "null for missing times. Not physical HID or scanout.")
        for mode in pool:
            group = [t["preview"] for t in trials if t["mode"] == mode]
            times = [n for p in group for n in p["key_to_present_ns"] if n is not None]
            result["pooled"][mode]["key_to_present"] = (
                percentiles(times) if times else {"count": 0})
    return result


def pointer_report(raw, hashes):
    [line] = [s for s in raw.splitlines() if s.startswith("CW_CURSOR ")]
    rounds, moves, sent, events = map(int, line.split()[1:])
    if (rounds, moves, sent) != (64, 16, 1376) or not 2 <= events <= 4:
        raise ValueError("incomplete pointer lifecycle")
    samples = [list(map(int, s.split()[1:])) for s in raw.splitlines() if s.startswith("CW_CURSOR_NS ")]
    if len(samples) != rounds or any(len(r) != 4 or min(r) <= 0 or r[1] < r[0] for r in samples):
        raise ValueError("missing or invalid cursor timings")
    stages = ["focus_ack", "focus_to_client_shape", "grant_to_active", "burst_18_ack"]
    timings = {name: percentiles([s[i] for s in samples]) for i, name in enumerate(stages)}
    tags = [s for s in raw.splitlines() if s.startswith("CW_CURSOR_PAIRS")]
    if tags != ["CW_CURSOR_PAIRS 512 ABBA"]:
        raise ValueError("missing or invalid paired motion trial")
    for name, positions in [("single", (0, 3)), ("paired", (1, 2))]:
        timings[name + "_burst_18_ack"] = percentiles(
            [s[3] for i, s in enumerate(samples) if i % 4 in positions])
    return dict(sha256=hashes, rounds=rounds, input_events=sent, surface_events=events,
                paired_moves=rounds // 2 * moves, burst_order="ABBA",
                scope="host monotonic round trips, four virtio-console ports, first graphics credit held",
                relative_moves=rounds * moves, button_edges=2 * rounds, timing=timings,
                not_measured=["physical input", "one-way latency", "display presentation", "energy"])


def ordered_trials(raw, hashes):
    sections = raw.split("CW_TRIAL ")
    if len(sections) != 5 or sections[0].strip():
        raise ValueError("expected four independent VM runs")
    pooled, trials = {}, []
    cases = ["full", "dirty", "crop", "held", "merged", "waypipe"]
    for index, section in enumerate(sections[1:], 1):
        label, _, data = section.partition("\n")
        order = cases if index in (1, 4) else cases[::-1]
        if label != str(index):
            raise ValueError("out-of-order VM runs")
        trial = summarize(data, reference=True, pool=pooled)
        if list(trial) != order:
            raise ValueError("case order mismatch")
        trials.append(dict(boot=index, order=order, scenarios=trial))
    stats = {}
    for (case, phase, metric), values in pooled.items():
        stats.setdefault(case, {}).setdefault(phase, {})[metric] = percentiles(values)
    return dict(context(hashes), trials=trials, pooled_ns=stats,
                aggregation="ABBA, nearest rank of pooled raw samples; each boot includes all cases")


def context(hashes):
    reference = "waypipe_host" in hashes and "waypipe_guest" in hashes
    return dict(workload="one XDG toplevel, 640x360 XRGB8888, 200 motion-triggered one-row updates",
                scope="host monotonic round trips over three virtio-console ports",
                dispatch="until host receives acknowledgement of guest wl_pointer flush",
                client="until application receipt after wl_buffer.release and frame callback",
                image="until host has both the receipt and the admitted pixels",
                snapshot_read_bytes="successful SHM pixel reads in the Wayland provider (guest for native, host for Waypipe); excludes Waypipe internal copies",
                cadence="closed loop; no pacing or pointer input from the host OS",
                waypipe="Same app and VM, raw one-shot stream, no SSH, V2 relay, GPU or compression; byte counts exclude length prefixes and test receipts" if reference else None,
                unmeasured=["one-way latency", "physical input", "scanout", "Metal", "power",
                            "kernel copies", "production Waypipe/V2 performance"],
                sha256=hashes)


def report(raw, hashes):
    info = context(hashes)
    scenarios = summarize(raw, info["waypipe"] is not None)
    return dict(info, order=list(scenarios), scenarios=scenarios)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kernel", type=Path, help="approved Arch Image, or Debian Image for --viewer-audio")
    parser.add_argument("--compare-waypipe", action="store_true",
                        help="use the trusted reference pair from build-waypipe-ab.py")
    parser.add_argument("--reference-first", action="store_true", help="reverse the run order")
    parser.add_argument("--abba", action="store_true", help="compare in both orders, four separate VM boots")
    parser.add_argument("--pointer", action="store_true", help="exercise opt-in cursor feedback and relative input")
    parser.add_argument("--terminal-pair", choices=PAIRS,
                        help="terminal ABBA pair; only fused-profile collects guest SHM stage timings")
    parser.add_argument("--vsock-modules", type=Path, help="directory of pinned Arch vmw_vsock modules")
    parser.add_argument("--gtk", action="store_true", help="switch themes and quit the Debian GTK3 widget factory")
    parser.add_argument("--qt", choices=("1", "1.5", "2"), help="test Qt Quick software at this output scale")
    parser.add_argument("--firefox", action="store_true", help="test an offline Firefox ESR window and real page input")
    parser.add_argument("--viewer-resources", action="store_true", help="sample Firefox key and quiet intervals")
    parser.add_argument("--viewer", action="store_true", help="use the macOS viewer for a --gtk, --qt or --firefox boot")
    parser.add_argument("--viewer-pointer", action="store_true", help="require real guest cursor feedback in the viewer")
    parser.add_argument("--viewer-on-demand", action="store_true", help="exercise the drawable worker; --firefox --abba compares link and worker with three drawables")
    parser.add_argument("--viewer-text", action="store_true", help="use private GTK and named macOS clipboards")
    parser.add_argument("--viewer-png", action="store_true", help="check two private 257x113 PNGs including alpha")
    parser.add_argument("--viewer-audio", action="store_true", help="test silent playback only with the Debian sound kernel")
    parser.add_argument("--viewer-recover", action="store_true", help="interrupt and restart GTK without rebooting Linux")
    parser.add_argument("--viewer-manual", action="store_true", help="skip one Linux launch and approve a fresh one")
    parser.add_argument("--viewer-menu", action="store_true", help="open, click and dismiss an xdg_popup inside a GTK toplevel")
    parser.add_argument("--viewer-tree", action="store_true", help="move a synchronized SHM child and verify local input")
    parser.add_argument("--terminal", action="store_true", help="verify a real terminal and its PTY child")
    parser.add_argument("--diff-replay", action="store_true", help="offline diff of one fixed numbered PTY run")
    parser.add_argument("--weston", action="store_true",
                        help="use the pinned Debian client in target/debian-wayland")
    parser.add_argument("--rosetta-modules", type=Path,
                        help="translate Debian x86_64 Weston with the pinned Arch fuse and virtiofs modules")
    parser.add_argument("--x86-bridge", action="store_true", help="translate the bridge as well as the client")
    parser.add_argument("--guest-rustc", type=Path,
                        help="absolute guest rustc path with sibling cargo and the selected musl target (default: nightly)")
    parser.add_argument("--metal", action="store_true", help="verify full and partial Weston frames on the host GPU")
    parser.add_argument("--preview", action="store_true", help="passive AppKit preview and Metal presentation receipts")
    parser.add_argument("--paced", action="store_true", help="match PTY preview key intervals without AppKit")
    parser.add_argument("--preview-drawables", type=int, choices=(2, 3), help="limit the test layer to 2 or 3 drawables")
    parser.add_argument("--two-windows", action="store_true", help="test focus and close across two GTK windows")
    parser.add_argument("--firefox-regions", action="store_true", help="compare rect/regions in ABBA with fixed worker and two drawables; includes resource counters")
    opts = parser.parse_args()
    if opts.firefox_regions:
        if opts.preview_drawables == 3:
            parser.error("--firefox-regions fixes the drawable limit at two")
        opts.viewer_resources = True
    if opts.viewer_resources and not (opts.firefox and opts.abba and opts.viewer):
        parser.error("--viewer-resources requires --firefox --abba --viewer")
    if opts.two_windows and not opts.viewer:
        parser.error("--two-windows requires --gtk --viewer")
    if (opts.viewer_pointer or opts.viewer_on_demand) and not opts.viewer:
        parser.error("--viewer-pointer and --viewer-on-demand require --viewer")
    if opts.viewer_text and opts.viewer_png:
        parser.error("choose only one clipboard fixture")
    if opts.viewer_audio and not (opts.gtk and opts.viewer_pointer and opts.two_windows):
        parser.error("--viewer-audio requires --gtk --two-windows --viewer-pointer")
    if opts.viewer_recover and not (opts.gtk and opts.viewer_pointer and opts.two_windows):
        parser.error("--viewer-recover requires --gtk --two-windows --viewer-pointer")
    if opts.viewer_manual and (opts.viewer_recover or opts.abba or not opts.viewer_pointer
                               or not (opts.firefox or (opts.gtk and opts.two_windows))):
        parser.error("--viewer-manual requires --viewer-pointer with --firefox or --gtk --two-windows; no --viewer-recover/--abba")
    if (opts.viewer_text or opts.viewer_png) and not (opts.two_windows and opts.viewer_pointer):
        parser.error("--viewer-text or --viewer-png requires --two-windows --viewer-pointer")
    if opts.viewer_menu and (not opts.viewer_pointer or opts.two_windows):
        parser.error("--viewer-menu requires --viewer-pointer without --two-windows")
    if opts.viewer_tree and (not opts.viewer_pointer or opts.two_windows or opts.viewer_menu):
        parser.error("--viewer-tree requires --viewer-pointer without --viewer-menu or --two-windows")
    if opts.diff_replay and (not opts.terminal or opts.abba or opts.compare_waypipe or not opts.kernel
                             or not opts.kernel.is_file() or sys.platform != "darwin"):
        parser.error("--diff-replay requires --terminal --kernel FILE on macOS without ABBA or Waypipe")
    if opts.qt and (not opts.viewer_pointer or opts.gtk or opts.two_windows or opts.viewer_menu or opts.viewer_tree):
        parser.error("--qt requires --viewer --viewer-pointer without GTK fixtures")
    if opts.firefox and (not opts.viewer_pointer or opts.gtk or opts.qt or opts.two_windows or opts.viewer_menu or opts.viewer_tree):
        parser.error("--firefox requires --viewer --viewer-pointer without GTK or Qt fixtures")
    if opts.viewer and not ((opts.gtk or opts.qt or opts.firefox) and opts.kernel and opts.kernel.is_file() and sys.platform == "darwin"):
        parser.error("--viewer requires --gtk, --qt SCALE or --firefox and --kernel FILE on macOS")
    if opts.rosetta_modules and not (opts.weston and opts.kernel and sys.platform == "darwin"):
        parser.error("--rosetta-modules requires a macOS --weston boot")
    if opts.x86_bridge and not opts.rosetta_modules:
        parser.error("--x86-bridge requires --rosetta-modules")
    if opts.metal and (not opts.weston or sys.platform != "darwin"):
        parser.error("--metal requires --weston on macOS")
    typed_preview = opts.terminal and opts.abba and not TERMINAL["repaint"](opts.terminal_pair)
    if opts.preview and (not (opts.weston or typed_preview) or opts.metal or sys.platform != "darwin"):
        parser.error("--preview requires macOS --weston or --terminal --abba without --metal or repaint")
    if opts.preview_drawables and not (opts.preview or (opts.firefox and opts.abba and opts.viewer_on_demand)):
        parser.error("--preview-drawables requires --preview or --firefox --abba --viewer-on-demand")
    if opts.paced and (opts.preview or not (opts.terminal and opts.abba)):
        parser.error("--paced is a raster-only --terminal --abba control")
    if opts.terminal_pair and not (opts.terminal and opts.abba):
        parser.error("--terminal-pair requires --terminal --abba")
    if ("vsock-fused" in PAIRS[opts.terminal_pair or "rows"]) != bool(opts.vsock_modules):
        parser.error("use --vsock-modules DIR with vsock or vsock-repaint only")
    if opts.abba and (not (opts.compare_waypipe or opts.terminal or opts.firefox) or opts.reference_first or not opts.kernel):
        parser.error("--abba requires --kernel with --firefox, --terminal or --compare-waypipe, without --reference-first")
    if sum([opts.gtk, opts.qt is not None, opts.firefox, opts.terminal, opts.pointer, opts.weston, opts.compare_waypipe]) > 1:
        parser.error("select one client fixture")
    if opts.reference_first and not opts.compare_waypipe:
        parser.error("reference-first requires --compare-waypipe")
    if opts.compare_waypipe and not opts.kernel:
        parser.error("comparison requires a kernel")
    if (TARGET.resolve() != TARGET or PROBE.resolve() != PROBE
            or TARGET.stat().st_dev == Path("/").stat().st_dev):
        parser.error("expected external target directory")
    os.umask(0o077)
    run = Path(tempfile.mkdtemp(dir=TARGET, prefix="bridge-qa-"))
    print(run, flush=True)
    example = next((name for name in ("weston", "pointer", "terminal", "gtk", "qt", "firefox") if getattr(opts, name)), "bridge")
    arch = "x86_64-unknown-linux-musl" if opts.x86_bridge else ARCH
    tty_reference = PAIRS[opts.terminal_pair or "rows"][0] == "waypipe"
    # Link the same host for continuous, paced and visible PTY trials. AppKit
    # is only initialized by the explicit --preview launch argument.
    preview_build = opts.preview or (opts.terminal and opts.abba and sys.platform == "darwin")
    build(run, example, opts.metal, arch, preview_build, tty_reference, viewer=opts.viewer,
          diff_replay=opts.diff_replay, panel_keymap=opts.firefox and opts.viewer_manual,
          guest_rustc=opts.guest_rustc)
    if not opts.kernel:
        return
    guest = PROBE / arch / "release" / ("examples/bridge" if example == "bridge" else "cocoa-way-bridge")
    host = PROBE / "release/cocoa-way-viewer" if opts.viewer else PROBE / "release/examples" / example
    if opts.diff_replay:
        replay = PROBE / "release/examples/diff-replay"
        if any(p.resolve(strict=True) != p or not p.is_file() for p in (host, guest, replay)):
            parser.error("unexpected replay fixture path")
    hashes = {"host": digest(host), "guest": digest(guest), "kernel": digest(opts.kernel)}
    reference = ["--qt", opts.qt] if opts.qt else ([f"--{example}"] if example in ("weston", "gtk", "firefox") else [])
    if opts.viewer:
        reference.append("--viewer")
        if opts.viewer_resources:
            reference.append("--viewer-resources")
        if opts.firefox_regions:
            reference.append("--firefox-regions")
        if opts.viewer_on_demand:
            reference.append("--viewer-on-demand")
            if opts.preview_drawables:
                reference.extend(["--preview-drawables", str(opts.preview_drawables)])
        if opts.viewer_pointer:
            reference.append("--viewer-pointer")
        if opts.viewer_text:
            reference.append("--viewer-text")
        if opts.viewer_png:
            reference.append("--viewer-png")
        if opts.viewer_audio:
            reference.append("--viewer-audio")
        if opts.viewer_recover:
            reference.append("--viewer-recover")
        if opts.viewer_manual:
            reference.append("--viewer-manual")
        if opts.viewer_menu:
            reference.append("--viewer-menu")
        if opts.viewer_tree:
            reference.append("--viewer-tree")
        if opts.two_windows:
            reference.append("--two-windows")
    if opts.preview:
        reference.extend(["--preview", "--preview-drawables", str(opts.preview_drawables or 3)])
    if opts.paced:
        reference.append("--paced")
    if opts.terminal:
        reference.append("--terminal")
        if opts.diff_replay:
            hashes["diff_replay"] = digest(replay)
            reference.append("--diff-replay")
        if opts.terminal_pair:
            reference.extend(["--terminal-pair", opts.terminal_pair])
        if opts.vsock_modules:
            reference.extend(["--vsock-modules", opts.vsock_modules.absolute()])
            hashes.update(TERMINAL["VSOCK"])
    if opts.pointer:
        client = PROBE / arch / "release/examples/pointer"
        hashes["client"] = digest(client)
        reference.extend(["--pointer-client", client])
    if opts.rosetta_modules:
        reference.extend(["--rosetta-modules", opts.rosetta_modules.absolute()])
    if tty_reference:
        shim = PROBE / arch / "release/examples/terminal"
        hashes["terminal_relay"] = digest(shim)
        reference.extend(["--terminal-relay", shim])
    if opts.compare_waypipe or tty_reference:
        for side, target in (("host", "aarch64-apple-darwin"), ("guest", ARCH)):
            binary = TARGET / "wp-ab-pair" / target / "release/waypipe"
            if binary.resolve() != binary:
                parser.error("unexpected reference path")
            hashes["waypipe_" + side] = digest(binary)
            reference.extend(["--waypipe-" + side, binary])
        if opts.reference_first:
            reference.append("--reference-first")
    if opts.abba:
        reference.append("--abba")

    def launch(stdin=None):
        with (run / "stdout.log").open("x+") as log:
            subprocess.run([sys.executable, "-B", ROOT / "tests/surface/vm/run.py",
                            "--host", host, "--guest", guest, "--kernel", opts.kernel.resolve(), *reference],
                           cwd=ROOT, env=dict(os.environ, TMPDIR=str(run)), stdin=stdin, stdout=log, check=True)
            log.seek(0)
            return log.read()

    if not opts.diff_replay:
        raw = launch()
    if opts.weston:
        [line] = [s for s in raw.splitlines() if s.startswith("CW_WESTON ")]
        frames, changes, events, elapsed, total = map(int, line.split()[1:])
        if frames != 128 or not 0 < changes < frames or events != 4 or elapsed <= 0:
            raise ValueError("incomplete client lifecycle")
        machine = "amd64" if opts.rosetta_modules else "arm64"
        result = dict(sha256=hashes, client=f"Debian {machine} weston-simple-shm 14.0.2-1",
                      guest_kernel="aarch64", bridge=arch, rosetta=bool(opts.rosetta_modules),
                      scope="Guest SHM to host raster, no physical keyboard or display",
                      frames=frames, frame_changes=changes, surface_events=total,
                      input_events=events, focus_to_client_exit_with_credit_held_ns=elapsed)
        if opts.metal:
            result["metal"] = metal_report(raw, frames)
        if opts.preview:
            result["scope"] = "Linux guest SHM to a passive AppKit window, synthetic keyboard"
            result["preview"] = preview_report(raw, frames, opts.preview_drawables or 3)
    elif opts.firefox and opts.abba:
        result = firefox_trials(raw, hashes, opts.viewer_on_demand, opts.preview_drawables or 3,
                                resources=opts.viewer_resources, regions=opts.firefox_regions)
    elif opts.firefox:
        if opts.viewer_manual:
            raw = restarted_viewer(raw, manual=True)
        result = firefox_report(raw, hashes)
        result["cursor"] = viewer_cursor_report(raw, True, False)
        if opts.viewer_manual:
            result["manual_start"] = dict(boots=1, skipped=1, started=1, stale_refused=1, duplicate_refused=1,
                                          command="app", keyboard="embedded-us", output=panel_mode(raw),
                                          preflight=["missing_program", "cursor_permission", "retry"])
    elif opts.qt:
        result = qt_report(raw, hashes, 1.5 if opts.qt == "1.5" else int(opts.qt))
    elif opts.viewer_tree:
        result = gtk_tree_report(raw, hashes)
    elif opts.viewer_menu:
        result = gtk_menu_report(raw, hashes)
        result["cursor"] = viewer_cursor_report(raw, True, False)
    elif opts.two_windows:
        if opts.viewer_recover or opts.viewer_manual:
            raw = restarted_viewer(raw, opts.viewer_manual)
        result = gtk_windows_report(raw, hashes)
        if opts.viewer_manual:
            result["manual_start"] = dict(boots=1, skipped=1, started=1, stale_refused=1, duplicate_refused=1)
        if opts.viewer_recover:
            result["recovery"] = dict(boots=1, early_disconnects=1, interrupted=1, rearmed=2, duplicates_refused=2)
        result["cursor"] = viewer_cursor_report(raw, opts.viewer_pointer, True)
        result["clipboard"] = viewer_text_report(raw, opts.viewer_text, opts.viewer_png)
        if opts.viewer_audio:
            result["playback"] = playback_report(raw)
    elif opts.gtk:
        result = viewer_gtk_report(raw, hashes) if opts.viewer else gtk_report(raw, hashes)
        if opts.viewer:
            result["cursor"] = viewer_cursor_report(raw, opts.viewer_pointer, False)
            if opts.viewer_on_demand:
                result["host_resize"] = host_resize_report(raw)
                result["host_sweep"] = host_sweep_report(raw)
    elif opts.diff_replay:
        result = replay_terminal(run, launch, replay, hashes)
    elif opts.terminal:
        slots = (opts.preview_drawables or 3) if opts.preview else None
        result = typed_trials(raw, hashes, opts.terminal_pair, slots, opts.paced) if opts.abba else terminal_report(raw, hashes)
    elif opts.pointer:
        result = pointer_report(raw, hashes)
    elif opts.abba:
        result = ordered_trials(raw, hashes)
    else:
        result = report(raw, hashes)
    if opts.viewer and not opts.abba:
        marks = [s for s in raw.splitlines() if s.startswith("CW_VIEWER_DEMAND")]
        if marks != (["CW_VIEWER_DEMAND 1"] if opts.viewer_on_demand else []):
            raise ValueError("viewer scheduler mismatch")
        result["drawable_source"] = "worker" if marks else "link"
    with (run / "result.json").open("x") as report_file:
        report_file.write(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(run / "result.json")


if __name__ == "__main__":
    main()
