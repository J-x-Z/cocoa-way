"""Verify one authorized offline LibreQuake run; receive-only is not display."""
import argparse
import hashlib
import json
from pathlib import Path
import re

from Games.frames import quantiles, sections
from Games.kit import FIXTURE
from Paths import worktree_root
from VenusGraphicsCheck import host_events
from VenusGraphicsReceipt import verify_run
from VenusSessionCheck import lifecycle, require, verify_job


def stamp(text):
    if not re.fullmatch(r"[0-9]{1,10}\.[0-9]{9}", text):
        raise ValueError("invalid media clock")
    return int(text.replace(".", ""))


def gameplay(raw, laps=1):
    for marker in ("execing cwprobe.cfg", "player entered the game", "Tainted Tech Threshold",
                   "LibreQuake Version V0.09-beta"):
        require(raw.count(marker) == 1, "wrong scene: " + marker)
    for error in ("Couldn't spawn server", "Unknown command", "Network is unreachable", "Download failed:"):
        require(error not in raw, "unexpected gameplay failure: " + error)
    edges = re.findall(r": CW_TURN ([RL][01])(?=[\r\n])", raw)
    require(edges == ["R1", "R0", "L1", "L0"] * laps, "missing turn or release")
    views = re.findall(r"Viewpos: \((-?\d+) (-?\d+) (-?\d+)\) (-?\d+) (-?\d+) (-?\d+)", raw)
    require(len(views) == 4 * laps, "missing in-game camera sample")
    yaw = [int(view[4]) for view in views]
    require(all(20 <= (yaw[i]-yaw[i+1]) % 360 <= 230 and 20 <= (yaw[i+3]-yaw[i+2]) % 360 <= 230
                for i in range(0, len(yaw), 4)),
            "game did not turn in both directions")
    timing, = re.findall(r"G2_GAME_TIME elapsed=(\d+\.\d+) user=(\d+\.\d+) system=(\d+\.\d+)", raw)
    real, user, system = map(float, timing)
    require(0 < real <= 60, "invalid CPU timing")
    return dict(actions=edges, yaw_deg=yaw, elapsed_s=real, user_s=user, system_s=system,
                guest_game_and_bridge_cpu_pct_one_core=round(100*(user+system)/real, 2))


def commands(raw, arrivals, shown, receipts):
    draws = re.findall(r"CW_DRAW (\d+) ((?:[0-9.]+ ){3}[0-9.]+)(?=[\r\n{])", raw)
    require(len(draws) == receipts == raw.count("CW_DRAW "), "missing Metal timestamp")
    latest = {}
    for number, fields in draws:
        serial = int(number)
        enc, submit, start, end = map(stamp, fields.split())
        require(serial in arrivals and arrivals[serial] <= enc <= submit <= start <= end,
                "bad Metal command order")
        latest[serial] = (enc, submit, start, end)
    require(shown.keys() <= latest.keys(), "presentation without a command")
    depth, = re.findall(r"CW_VIEWER_DEPTH ([12])\b", raw)
    panel, = re.findall(r"CW_PANEL_MODE (\d+) (\d+) (\d+) (\d+)", raw)
    width, height, scale, mhz = map(int, panel)
    require("CW_VIEWER_OCCLUDED 1" not in raw and 10000 <= mhz <= 500000, "invalid visibility or refresh")
    return dict(command_limit=int(depth), retries=receipts-len(latest), output=[width, height, scale],
                refresh_mhz=mhz, receive_to_encode_ns=quantiles([v[0]-arrivals[s] for s, v in latest.items()]),
                encode_to_commit_ns=quantiles([v[1]-v[0] for v in latest.values()]),
                commit_to_gpu_ns=quantiles([v[2]-v[1] for v in latest.values()]),
                composite_gpu_ns=quantiles([v[3]-v[2] for v in latest.values()]),
                gpu_to_display_ns=quantiles([shown[s]-latest[s][3] for s in shown]))


def timeline(raw, rx, depth=None):
    require(depth in (None, 1, 2) and not (rx and depth), "invalid game depth")
    laps = 3 if depth else 1
    lines = re.findall(r"CW_GAME_([A-Z]+) ([0-9. ]+)(?=[\r\n{])", raw)
    require(0 < len(lines) == raw.count("CW_GAME_") <= 4112, "malformed or excessive frame records")
    allowed = {"START", "KEY"} | ({"RX", "RECEIVED"} if rx else {"IN", "SHOWN", "END"})
    require({name for name, _ in lines} == allowed, "mixed display endpoints")

    def collect(tag):
        return [s.split() for key, s in lines if key == tag]

    require(collect("START") == [["640", "360", "120"]], "unexpected render target")
    arrivals, signatures, shown, inputs = {}, {}, {}, []
    retained = set()
    for row in collect("RX" if rx else "IN"):
        require(len(row) == (3 if rx else 4), "unexpected image record width")
        frame, time, sig = int(row[0]), stamp(row[1]), int(row[2])
        require(frame > next(reversed(arrivals), 0) and 0 <= sig < 1 << 32, "bad frame identity")
        arrivals[frame], signatures[frame] = time, sig
        if not rx:
            require(row[3] in ("0", "1"), "bad retention marker")
            if row[3] == "1":
                retained.add(frame)
    require((1440 if depth else 360) <= len(arrivals) <= 2048, "short or overlong stream")
    for code, down, seconds in collect("KEY"):
        inputs.append((int(code), int(down), stamp(seconds)))
    require([(code, down) for code, down, _ in inputs] ==
            [(key, press) for key in [67] + [106, 105] * laps for press in (1, 0)] and
            all(a[2] < b[2] for a, b in zip(inputs, inputs[1:])) and
            min(arrivals.values()) <= inputs[0][2] < inputs[-1][2] <= max(arrivals.values()),
            "missing or reordered game input")
    out = dict(endpoint="host_receive" if rx else "metal_presented_time",
               host_receive=sections(list(arrivals.values())), metal_presented_time=None,
               input_edges=len(inputs), host_input_to_photon_ns=None, guest_to_host_ns=None)
    for sid, text in collect("SHOWN"):
        serial, t = int(sid), stamp(text)
        require(serial in arrivals and t >= arrivals[serial] and serial not in shown,
                "bad presentation receipt")
        shown[serial] = t
    if not rx:
        # Retained frames are unchanged; no new drawable is created for them.
        require(len(shown) >= 360 * laps and shown.keys().isdisjoint(retained), "missing or retained presentation")
        out["unchanged"] = len(retained)
        out["metal_presented_time"] = sections([shown[s] for s in sorted(shown)])
        out["receive_to_presented_ns"] = quantiles([t-arrivals[s] for s, t in shown.items()])
    distinct = len({signatures[s] for s in (arrivals if rx else shown)})
    require(distinct >= 64, "stationary content")
    finish, = collect("RECEIVED" if rx else "END")
    prefix = [len(arrivals)]
    if not rx:
        receipts = int(finish[1])
        require(len(shown) <= receipts <= len(arrivals)-len(retained)+raw.count("CW_VIEWER_RESUBMIT "),
                "unexpected receipt count")
        prefix += [receipts, len(shown)]
        drawable = {s: t for s, t in arrivals.items() if s not in retained}
        out["host_commands"] = commands(raw, drawable, shown, receipts)
        if depth:
            require(out["host_commands"]["command_limit"] == depth, "different command limit")
        out.update(drawables=receipts, missing_presented_time=receipts-len(shown))
    require(list(map(int, finish[:-2])) == prefix + [distinct] and finish[-2] == finish[-1] and
            (finish[-1] == "9" if rx else len(inputs) + 2 <= int(finish[-1]) <= 256),
            "unconfirmed input or frame totals")
    out.update(unique_signatures=distinct, requests_acked=int(finish[-1]))
    return out


def game(raw, events, rx, depth=None):
    for marker in ("G2_GAME_BEGIN uid=61191 driver=/usr/share/vulkan/icd.d/virtio_icd.json",
                   "Initializing vkQuake 1.38.0", "SDL Video Driver: wayland", "Using Vulkan 1.1",
                   "vkQuake 1.38.0 Server", "G2_GAME_EXIT clean", "G2_ICD_GUEST_RESULT exit=0"):
        require(raw.count(marker) == 1, "missing or duplicate " + marker)
    require("Using FIFO present mode" in raw and "Allocating lightmap compute surface data" in raw and
            "QUAKE ERROR:" not in raw and "G2_ICD_GUEST_RESULT exit=" in raw and
            raw.count("G2_ICD_GUEST_RESULT") == 1 and
            len(re.findall(r": CW_VQ_KEY(?=[\r\n])", raw)) == 1,
            "missing map, FIFO, successful exit or in-game marker")
    driver, = re.findall(r": Device: (Virtio-GPU Venus \([^\r\n]+\))(?=[\r\n])", raw)
    command, = re.findall(r": Command line: ([^\r\n]+/vkquake [^\r\n]+)", raw)
    require("-window -width 640 -height 360" in command and "-noaddons" in command and
            command.endswith("+exec cwprobe.cfg"), "scene settings differ")
    app = [e for e in events if e["event"].startswith("g2_app_")]
    require(app == [{"event": "g2_app_accepted", "ports": 4}, {"event": "g2_app_exit", "status": 0},
                    {"event": "g2_app_released"}], "application not fully released")
    return dict(scene="LibreQuake lite v0.09-beta start", engine="vkQuake 1.38.0 ARM64", device=driver,
                cap_fps=72, present="FIFO", extent=[640, 360], addon_check_disabled="-noaddons" in command,
                application_key_marker=True, play=gameplay(raw, 3 if depth else 1), **timeline(raw, rx, depth))


def namespace(trial, rx, depth):
    require(re.fullmatch(r"[0-9]{3}", trial), "expected three-digit trial")
    require(depth in (None, 1, 2) and not (rx and depth), "invalid game depth")
    return "metal-vz-graphics-app-play-" + ("rx-" if rx else {None:"", 1:"one-", 2:"two-"}[depth]) + trial


def check(root, trial, rx, depth=None):
    ns = namespace(trial, rx, depth)
    build = root / ".build" / ns
    required = {"G2/Games/play.sh", "G2/Games/kit.py", "G2/Games/cwprobe.cfg",
                "G2/Renderer/GuestBoundary.swift", "G2/Renderer/Shim.c",
                str(build / "cocoa-way-bridge"), str(build / "cocoa-way-viewer"), "G2/.build/play/vkquake"}
    log, job_file, manifest, attempt, job = verify_run(root, ns, "run" + trial, "venus-graphics", required)
    verify_job(job, job["renderer"])
    raw = log.read_text(errors="replace")
    hashes = json.loads(manifest.read_text())
    for name, expected in FIXTURE.items():
        require(hashes["G2/.build/play/" + name] == expected and raw.count(".build/play/" + name + ": OK") == 1,
                "wrong fixture " + name)
    require(raw.count(".build/play/vkquake: OK") == 1, "missing guest executable verification")
    events = host_events(raw)
    result = dict(namespace=ns, renderer=job["renderer"], host=lifecycle(events, game=True),
                  viewer=game(raw, events, rx, depth), game_sha256=hashes["G2/.build/play/vkquake"],
                  evidence={f.name: hashlib.sha256(f.read_bytes()).hexdigest()
                            for f in (log, job_file, manifest, attempt, Path(__file__), root / "Games/frames.py",
                                      root / "VenusGraphicsReceipt.py", root / "VenusSessionCheck.py")},
                  scope="Host media clock only. Signature changes are not pixel equivalence or input latency.")
    path = root / "evidence" / ns / "game.json"
    with path.open("x") as f:
        json.dump(result, f, indent=2, allow_nan=False)
    print(path)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trial")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--receive-only", action="store_true")
    mode.add_argument("--depth", choices=(1, 2), type=int)
    args = parser.parse_args()
    check(worktree_root(str(Path(__file__).resolve().parent)), args.trial, args.receive_only, args.depth)
