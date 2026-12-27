#!/usr/bin/env python3
"""Independent byte reconstruction; serial success alone cannot accept G1."""
if not __debug__:
    raise SystemExit("must run without Python optimization")

import argparse
import hashlib
import json
from pathlib import Path
import struct

parser = argparse.ArgumentParser()
parser.add_argument("run", type=Path)
args = parser.parse_args()
root = Path(__file__).resolve().parent
run = args.run.resolve()
if run.parent != root / "evidence": raise SystemExit("owned evidence directory required")
log = run.with_suffix(".log").read_text(errors="replace")
watchdog = json.loads(run.with_suffix(".log.json").read_text())
assert watchdog["returncode"] == 0 and watchdog["supervisor_failure"] is None
inspection = json.loads(run.parent.joinpath(f"inspect-{run.name}.log.json").read_text())
assert inspection["returncode"] == 0 and inspection["supervisor_failure"] is None
assert "G1_OFFLINE_FSCK_AND_EXPORT_PASS" in run.parent.joinpath(f"inspect-{run.name}.log").read_text()
for forbidden in ["G1_DRM_FAIL", "g1_forced_stop", "g1_deadline", "BUG:", "Oops:", "Kernel panic", "g1_queue_io_error"]:
    assert forbidden not in log, forbidden
for marker in ["G1_ACCOUNT_POLICY_PASS", "G1_DRM_ROUND_PASS round=1", "G1_DRM_ROUND_PASS round=2",
               "G1_DRIVER_UNLOAD_PASS round=1", "G1_DRIVER_UNLOAD_PASS round=2",
               "G1_STOCK_DRIVER_REINITIALIZE_PASS", "G1_GUEST_RESULT exit=0"]:
    assert marker in log, marker
events = []
for line in log.splitlines():
    start = line.find('{"')
    if start < 0: continue
    try: events.append(json.loads(line[start:]))
    except json.JSONDecodeError: pass
summaries = [event for event in events if event.get("event") == "g1_host_summary"]
assert len(summaries) == 1
summary = summaries[0]
assert summary["failures"] == summary["error_responses"] == 0
assert summary["resource_bytes_after_stop"] == summary["backing_bytes_after_stop"] == 0
assert summary["front_buffer_bytes_after_stop"] == 0
assert summary["fenced"] > 0 and summary["cursor_commands"] >= 6
# This stock driver frees backing through UNREF; explicit DETACH is covered by core tests.
for command in range(0x100, 0x107): assert summary["commands"].get(f"0x{command:04x}", 0) > 0
generations = {event["generation"] for event in events if event.get("event") == "g1_driver_ok"}
assert len(generations) >= 2
assert len([event for event in events if event.get("event") == "g1_device_reset"]) >= 2
assert any(event.get("event") == "g1_guest_stopped" for event in events)
results = []
for width, height, seed in [(640, 480, 11), (800, 600, 23)]:
    expected = bytearray()
    for y in range(height):
        for x in range(width):
            selected = seed + 8 if 16 <= x < 48 and 24 <= y < 40 else seed
            pixel = 0xff000000 | (((x * 7 + selected * 31) & 255) << 16) | (((y * 11 + selected * 17) & 255) << 8) | ((x ^ y ^ selected) & 255)
            expected.extend(struct.pack("<I", pixel))
    name = f"{width}x{height}"
    host = (run / f"scanout-{name}.raw").read_bytes()
    guest = (run / f"guest-{name}.raw").read_bytes()
    metadata = json.loads((run / f"scanout-{name}.json").read_text())
    assert host == guest == expected, f"actual host/guest pixels mismatch {name}"
    digest = hashlib.sha256(host).hexdigest()
    assert metadata["sha256"] == digest and metadata["format"] == 2
    for generation in generations:
        assert any(event.get("event") == "g1_scanout_committed" and event.get("generation") == generation
                   and event.get("width") == width and event.get("height") == height
                   and event.get("sha256") == digest for event in events), f"missing actual scanout hash generation={generation} mode={name}"
    results.append({"mode": name, "bytes": len(host), "sha256": digest, "every_byte_equal": True})
elf = run.joinpath("drm-test.elf").read_bytes()
assert elf[:4] == b"\x7fELF" and struct.unpack_from("<H", elf, 18)[0] == 183
record = {"standard_2d": "GO bounded stock driver", "hardware_vulkan": False,
          "physical_presentation": "NOT_IMPLEMENTED", "patterns": results, "generations": sorted(generations),
          "guest_elf_sha256": hashlib.sha256(elf).hexdigest(), "host_summary": summary}
with run.joinpath("acceptance.json").open("x") as stream: stream.write(json.dumps(record, indent=2) + "\n")
print(json.dumps(record))
