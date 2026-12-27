#!/usr/bin/env python3
"""Check a future matched pair of successful stdout captures, never run either arm."""
import hashlib
import json
from pathlib import Path
import re
import sys

OUT = Path(__file__).resolve().parent.parent / ".build/wine-control-20261226"
sys.dont_write_bytecode = True
sys.path.insert(1, str(OUT.parents[1]))
from Paths import apple_gpu
END = "G2_TIMING_PASS width=1920 height=1080 frames=600 corners=2400"


def timings(lines):
    if len(lines) != 600:
        raise ValueError("need 600 serial frames")
    retained = []
    for index, line in enumerate(lines, 1):
        match = re.fullmatch(r"G2_TIMING (\d+) (\d+) (\d+) (\d+) (\d+)", line)
        if not match:
            raise ValueError(f"malformed frame {index}")
        n, submit, wait, check, period = map(int, match.groups())
        if n != index or submit + wait == 0 or submit + wait + check > period:
            raise ValueError(f"invalid timing or order at frame {index}")
        if (index - 1) % 150 >= 15:
            retained.append(submit + wait)
    retained.sort()
    # Nearest rank on elapsed time per frame, not the sum of two percentiles.
    return {f"p{p}": retained[(p * len(retained) + 99) // 100 - 1] / 1e6 for p in (50, 95, 99)}


def arm(raw, wine):
    lines = raw.splitlines()
    role = r"CONTROL wine-x64 version=11\.0 qpc_hz=[1-9]\d*" if wine else "CONTROL native-arm64 clock=monotonic"
    device = f"G2_GRAPHICS_DEVICE vendor=4203 type=1 driver_id=14 name={apple_gpu()}"
    if (len(lines) != 607 or not re.fullmatch(role, lines[0]) or lines[1] != device or
            lines[3:5] != ["G2_GRAPHICS_RESOURCES image_and_readback_buffer=true",
                           "G2_GRAPHICS_PIPELINE stages=vertex,fragment"] or
            lines[-2:] != [END, "CONTROL complete"]):
        raise ValueError("missing or mismatched role, device, pipeline or completion")
    driver = re.fullmatch(r"CONTROL driver=10402 device=(\d+) subset=([01])", lines[2])
    if not driver or (not wine and driver[2] != "1"):
        raise ValueError("expected MoltenVK 1.4.2")
    return {"runtime": lines[0], "device_id": int(driver[1]), "portability_subset": int(driver[2]),
            "samples": 540, "submit_to_fence_ms": timings(lines[5:-2]),
            "log_sha256": hashlib.sha256(raw.encode()).hexdigest()}


def pair(native, wine):
    a, b = arm(native, False), arm(wine, True)
    if a["device_id"] != b["device_id"]:
        raise ValueError("GPU IDs differ")
    return {"offscreen_only": True, "extent": [1920, 1080], "native": a, "wine": b}


def recheck(directory):
    saved = json.loads((directory / "result.json").read_text())
    result = pair(*((directory / name).read_bytes().decode() for name in ("direct.log", "wine.log")))
    if (saved.get("exit_codes") != {"direct": 0, "wine": 0, "server": 0} or
            any(saved.get(key) != value for key, value in result.items())):
        raise ValueError("logs or status do not match the completed run")
    return result


if __name__ == "__main__":
    if len(sys.argv) != 2 or not re.fullmatch(r"pair-[0-9]+", sys.argv[1]):
        sys.exit("usage: Check.py pair-<id>")
    try:
        print(json.dumps(recheck(OUT / sys.argv[1]), indent=2))
    except (OSError, ValueError) as error:
        sys.exit(f"no comparison: {error}")
