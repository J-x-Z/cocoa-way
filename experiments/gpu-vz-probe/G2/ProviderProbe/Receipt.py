#!/usr/bin/env python3
"""Capture local freeze identities without executing the provider or touching VM disks."""
import json
import os
from pathlib import Path
import subprocess
import sys
sys.dont_write_bytecode = True
from Check import ROOT, provider, require, sha
from Paths import brew_prefix, budget_device, checked, lab_root

lab_root(ROOT)
os.umask(0o077)
evidence = ROOT / "evidence"
output = evidence / "closeout.json"
require(not output.exists() and not output.is_symlink(), "choose a fresh closeout name before rerunning")
experiment = ROOT.parents[1]


def command(arguments):
    result = subprocess.run(arguments, capture_output=True, text=True, timeout=10)
    return {"command": arguments, "returncode": result.returncode, "stdout": result.stdout, "stderr": result.stderr}


sources = [".gitignore", "Makefile", "Provider.m", "Bounded.py", "Check.py", "CheckTests.py", "Receipt.py", "../Paths.py"]
source_hashes = {name: sha(ROOT / name) for name in sources}
accepted = json.loads(evidence.joinpath("acceptance.json").read_text())
build = json.loads(evidence.joinpath("build3.log.json").read_text())
run = json.loads(evidence.joinpath("run4.log.json").read_text())
for path, expected in run["input_sha256"].items():
    require(sha(path) == expected, "changed build input: " + path)
require(build["input_sha256"] == run["input_sha256"], "build/run input drift")
binary = ROOT / ".build/provider-probe"
library = provider()
require(sha(binary) == accepted["binary_sha256"] and sha(library) == accepted["library_sha256"], "runtime identity drift")
for name, expected in accepted["evidence_sha256"].items():
    require(sha(evidence / name) == expected, "changed acceptance evidence")

frozen = json.loads(experiment.joinpath("G2/evidence/closeout.json").read_text())
unchanged = {path: sha(experiment / path) == expected for path, expected in frozen["source_sha256"].items()}
require(all(unchanged.values()), "frozen earlier G2 source changed")
baseline = json.loads(checked(experiment / "G1/evidence/clone-budget.json").read_text())
storage_command = command(["df", "-k", str(ROOT)])
require(storage_command["returncode"] == 0, "df failed")
fields = storage_command["stdout"].splitlines()[-1].split()
require(fields[0] == budget_device(ROOT, baseline), "external volume mismatch")
used, available = int(fields[2]) * 1024, int(fields[3]) * 1024
accounted = baseline["whole_before_bytes"] + max(0, used - baseline["volume_used_before"])
require(accounted < 10 * 1024**3 - 512 * 1024**2, "experiment safety reserve")

processes = command(["ps", "-axo", "pid=,comm="])
require(processes["returncode"] == 0, "process inventory failed")
matching = [line.strip() for line in processes["stdout"].splitlines() if Path(line.split(maxsplit=1)[-1]).name == "provider-probe"]
require(not matching, "provider process remains")
children = []
for sidecar in sorted(evidence.glob("*.log.json")):
    row = json.loads(sidecar.read_text())
    if "owned_pid" in row:
        state = command(["ps", "-p", str(row["owned_pid"]), "-o", "pid=,comm="])
        children.append({"receipt": sidecar.name, "pid": row["owned_pid"], "state": state})
        require(state["returncode"] == 1 and not state["stdout"].strip(), "recorded child PID is live; inspect before claiming cleanup")
holder = command(["/usr/sbin/lsof", "-t", str(binary)])
require(holder["returncode"] == 1 and not holder["stdout"].strip(), "probe binary still held")
package_receipts = {}
for package in ["molten-vk", "vulkan-headers"]:
    path = brew_prefix() / "opt" / package / "INSTALL_RECEIPT.json"
    package_receipts[package] = {"resolved_root": str(path.parent.resolve()), "sha256": sha(path), "receipt": json.loads(path.read_text())}
sdk = command(["xcrun", "--show-sdk-path"])
require(sdk["returncode"] == 0, "SDK lookup failed")
raw_hashes = {path.name: sha(path) for path in sorted(evidence.iterdir()) if path.is_file() and path != output}
result = {"status": "FROZEN", "g2_gate": "NOT_GO_PARTIAL", "g3_enabled": False,
          "source_sha256": source_hashes, "binary_sha256": sha(binary), "loaded_library_sha256": sha(library),
          "runtime_library_path": str(library), "accepted_prerequisites": accepted,
          "build_run_input_sha256": run["input_sha256"], "earlier_G2_sources_unchanged": unchanged,
          "package_receipts": package_receipts, "raw_evidence_sha256": raw_hashes,
          "environment": [command(["sw_vers"]), command(["xcodebuild", "-version"]), command(["xcrun", "clang", "--version"]),
                          command([sys.executable, "--version"]), sdk],
          "sdk_resolved": str(Path(sdk["stdout"].strip()).resolve()),
          "binary_linkage": command(["otool", "-L", str(binary)]),
          "library_linkage": command(["otool", "-L", str(library)]),
          "loaded_mach_uuid_crosscheck": command(["dwarfdump", "--uuid", str(library)]),
          "provider_processes": matching, "recorded_children": children, "binary_holder": holder,
          "storage": {"device": fields[0], "used_now": used, "available_now": available, "accounted_experiment_bytes": accounted,
                      "cap_bytes": 10 * 1024**3, "reserve_bytes": 512 * 1024**2,
                      "probe_subtree_du": command(["du", "-sk", str(ROOT)]),
                      "boundary": "original experiment baseline plus nonnegative whole-volume delta; conservative under growth, not exact unique extents; unrelated deletion may mask growth"},
          "allocation_boundary": "zero tracked application Vulkan allocations, buffers, maps, host imports and semaphores at completion; device and instance destroyed; ARC pool drains on exit; provider internal caches not independently leak-audited",
          "vm_boot": False, "gpu_dispatch": False, "download_bytes": 0, "new_installations": 0}
with output.open("x") as stream:
    json.dump(result, stream, indent=2)
print(json.dumps({"status": result["status"], "g2_gate": result["g2_gate"], "sources": len(source_hashes),
                  "earlier_G2_sources_verified": len(unchanged), "accounted_experiment_bytes": accounted,
                  "provider_processes": matching, "receipt": str(output)}))
