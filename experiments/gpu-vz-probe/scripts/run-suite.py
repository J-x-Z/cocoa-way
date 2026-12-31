#!/usr/bin/env python3
"""Fail-closed G0 smoke suite. Passing tests do not waive the open acceptance gates."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import subprocess
import sys

parser = argparse.ArgumentParser()
parser.add_argument("--kernel", type=Path, required=True)
parser.add_argument("--collect", action="store_true", help="refresh official source/header receipts")
args = parser.parse_args()
root = Path(__file__).resolve().parent.parent
kernel = args.kernel.resolve(strict=True)
out = root / "evidence" / ("suite-" + datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ"))
out.mkdir(parents=True)
results = []

def run(name, command, seconds=30, expected=0, required=(), forbidden=()):
    log = out / (name + ".log")
    bounded = [sys.executable, str(root / "scripts/bounded.py"), "--seconds", str(seconds),
               "--log", str(log), "--", *map(str, command)]
    result = subprocess.run(bounded, cwd=root, capture_output=True, text=True, timeout=seconds + 15)
    text = log.read_text(errors="replace")
    success = result.returncode == expected and all(token in text for token in required) and not any(token in text for token in forbidden)
    item = {"name": name, "passed": success, "expected_exit": expected, "exit": result.returncode,
            "required": list(required), "forbidden": list(forbidden)}
    results.append(item)
    print(json.dumps(item), flush=True)
    if not success:
        print(text[-6000:], file=sys.stderr)
        save()
        raise SystemExit(1)
    return text

def save():
    summary = {"tests": results, "test_suite_passed": all(item["passed"] for item in results),
               "G0": "CONDITIONAL", "full_gate_go": False,
               "scope": "standalone baseline only; see check-advancement.py for separate IRQ/package receipts",
               "not_exercised_by_this_suite": ["Guest CPU IRQ handler", "real containerization package VM lifecycle"],
               "kernel_sha256": hashlib.file_digest(kernel.open("rb"), "sha256").hexdigest()}
    (out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")

if args.collect:
    run("collect", ["bash", "scripts/collect.sh"], seconds=180)
run("build-host", ["bash", "scripts/build.sh"], seconds=120)
for mode in ["inspect", "echo", "reject", "hold"]:
    run("build-guest-" + mode, ["bash", "scripts/build-guest.sh", mode], seconds=180)
run("host-unit", [".build/gpu-vz-probe", "selftest"], required=('"failed":0', '"event":"unit_summary"'))
validation = run("configuration-matrix", [".build/gpu-vz-probe", "validate", kernel],
                 required=('"device_id":16,"event":"configuration_accepted"',),
                 forbidden=('"event":"configuration_rejected"',))
accepted = [json.loads(line) for line in validation.splitlines() if line.startswith("{")]
assert len([item for item in accepted if item["event"] == "configuration_accepted"]) == 8
run("containerization-source-contract", ["bash", "scripts/test-containerization-contract.sh"], seconds=120,
    required=('"event":"containerization_source_contract_pass"', '"actual_package_linked":false'))
vm = [".build/gpu-vz-probe", "boot", kernel]
required = ["G0_GUEST_PASS", "G0_GUEST_RAM_MAPPING_OK", "G0_SHARED_BIDIRECTIONAL_UNMAP_REMAP_OK",
            "G0_MALFORMED_REJECTED cases=4", "G0_TIMEOUT_EXPECTED", "G0_TIMEOUT_RECOVERY_OK",
            "G0_RESET_RENEGOTIATION_ECHO_OK", "G0_PENDING_RESET_CANCEL_OK",
            '"event":"delayed_completion_cancelled"', '"features_high":1,"features_low":5',
            '"completed":71', '"rejected":4', '"ram_mappings":1', '"shared_cycles":1',
            '"failures":0', '"event":"guest_stopped"']
for index in range(1, 4):
    run("echo-" + str(index), [*vm, ".build/echo.cpio.gz"], required=required,
        forbidden=["G0_GUEST_FAIL", '"event":"operation_failed"', '"event":"timeout"', "Kernel panic"])
run("standard-id16-passive", [*vm, ".build/inspect.cpio.gz", "16"],
    required=["PCI_ID=1AF4:1050", "PCI_CLASS=30000", "MODALIAS=virtio:d00000010", "G0_INSPECT_DONE"],
    forbidden=["G0_GUEST_FAIL", '"event":"driver_ok"', "Kernel panic"])
run("mandatory-feature-rejection", [*vm, ".build/reject.cpio.gz"],
    required=["G0_NEGOTIATION_REJECTION_OK", '"completed":0', '"failures":0'],
    forbidden=['"event":"driver_ok"', "G0_GUEST_FAIL", "Kernel panic"])
run("owned-vm-deadline-cleanup", [*vm, ".build/hold.cpio.gz"], expected=2,
    required=["G0_HOLD", '"event":"timeout"', '"event":"vm_stop_completed"', '"error":"nil"',
              '"event":"host_summary"'], forbidden=['"event":"operation_failed"'])
save()
sources = sorted(path for directory in ["Sources", "Guest", "Integration", "Tests", "scripts"]
                 for path in (root / directory).rglob("*") if path.is_file() and "__pycache__" not in path.parts)
with (out / "source-sha256.txt").open("w") as manifest:
    for path in sources:
        manifest.write(hashlib.sha256(path.read_bytes()).hexdigest() + "  " + str(path.relative_to(root)) + "\n")
(out / "kernel-receipt.json").write_text(json.dumps({"path": str(kernel), "size": kernel.stat().st_size,
    "sha256": hashlib.file_digest(kernel.open("rb"), "sha256").hexdigest(), "opened_read_only": True}, indent=2) + "\n")
processes = subprocess.run(["ps", "-axo", "pid,ppid,comm"], capture_output=True, text=True, check=True).stdout
(out / "processes-after.txt").write_text(processes)
owned = [line for line in processes.splitlines() if str(root / ".build/gpu-vz-probe") in line]
assert not owned, "owned probe process survived the suite"
print(json.dumps({"test_suite_passed": True, "G0": "CONDITIONAL", "evidence": str(out)}))
