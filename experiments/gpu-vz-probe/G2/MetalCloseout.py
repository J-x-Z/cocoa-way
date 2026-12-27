#!/usr/bin/env python3
"""Append-only closeout binding local Metal evidence and preserved CPU acceptance."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import time

sys.dont_write_bytecode = True
from MetalCheck import require
from Paths import checked, clone_record, identity, lab_paths, stopped, usage, volume, worktree_root


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--host", required=True)
    parser.add_argument("--vm", required=True)
    parser.add_argument("--output", default="metal-closeout.json")
    parser.add_argument("--namespace", help="fresh metal-vz- basename for current VM evidence")
    parser.add_argument("--failed-vm", action="store_true", help="cleanup inventory only; never creates VM acceptance")
    parser.add_argument("--diagnostic-vm", action="store_true", help="bind workload diagnostic, not strict VM acceptance")
    parser.add_argument("--preserve-closeout", help="earlier closeout basename whose evidence/images must remain unchanged")
    args = parser.parse_args()
    require(Path(args.output).name == args.output and args.output.startswith("metal-closeout")
            and args.output.endswith(".json"), "closeout basename")
    root = worktree_root(str(Path(__file__).resolve().parent))
    experiment = root.parent
    require(not (args.failed_vm and args.diagnostic_vm), "choose failed or diagnostic inventory")
    prior = {".build/g2-host": "176d873cf25cb171d89998de08446167d7507144d65e32921ad28cfe08859a27",
             "evidence/run101.sources.json": "17d5f13bc1f0c64105665439d4a37140a61f8c9dc6f04268f9eefda9a7a7176d",
             "evidence/run101/acceptance.json": "647bbb6017700dfeaa40c420c7ecf7d8ef91407ea6b7eb638fb827d81306bf9d",
             "evidence/run101/g2_shared62.ko": "299de389e0a9531b420660e8b5e35ebb3cc5ba67e20e9a3f05a4ce37ef283108",
             "evidence/run101/gpu-contract.elf": "0c56713211b1bd9ed6b563be94b628444d3c545a279b632eb1f94b576df6ca2d"}
    for name, expected in prior.items(): require(sha(root / name) == expected, "preserved CPU artifact: " + name)
    history = {}
    if args.namespace:
        retained = json.loads((root / "evidence/metal-lifecycle2/receipt.json").read_text())
        history = retained["preserved_history"]
        for name, expected in history.items(): require(sha(root / name) == expected, "preserved historical artifact: " + name)
        for path, expected in retained["preserved_disk_stats"].items():
            require(identity(path) == expected, "preserved historical disk: " + path)
    cpu, metal = clone_record(root), clone_record(root, metal=True)
    disks = {Path(cpu["writable_clone"]), Path(metal["writable_clone"])}
    disks.update(Path(path) for path in metal["protected_images"])
    preserved_closeout = None
    if args.preserve_closeout:
        require(Path(args.preserve_closeout).name == args.preserve_closeout
                and args.preserve_closeout.startswith("metal-closeout") and args.preserve_closeout.endswith(".json")
                and args.preserve_closeout != args.output, "prior closeout basename")
        baseline = checked(root / "evidence" / args.preserve_closeout)
        retained = json.loads(baseline.read_text())
        for name, expected in retained["evidence_sha256"].items():
            require(sha(checked(root / name)) == expected, "preserved prior evidence: " + name)
            history[name] = expected
        for path, expected in retained["disk_stats"].items():
            require(identity(path) == expected, "preserved prior disk: " + path)
            disks.add(Path(path))
        preserved_closeout = {"path": str(baseline), "sha256": sha(baseline),
                              "evidence_files": len(retained["evidence_sha256"]), "disk_stats": len(retained["disk_stats"])}
    build, evidence = lab_paths(root, metal=True, namespace=args.namespace)
    if args.namespace:
        current = clone_record(root, metal=True, namespace=args.namespace)
        disks.add(Path(current["writable_clone"]))
    for disk in disks: stopped(disk)
    processes = subprocess.run(["pgrep", "-fl", r"/G2/\.build/(metal-[^/]+/)?(metal|g2-host)|scripts/g2-metal.py|scripts/g2-run.py"],
                               capture_output=True, text=True, timeout=10)
    require(processes.returncode == 1 and not processes.stdout and not processes.stderr, "no owned build/GPU/VM process")
    host = root / "evidence" / args.host / "acceptance.json"
    vm = evidence / args.vm / ("workload-diagnostic.json" if args.diagnostic_vm else "acceptance.json")
    for accepted in [host] if args.failed_vm else [host, vm]:
        require(json.loads(accepted.read_text())["g2_gate"] == "NOT_GO_PARTIAL", "prerequisite only")
    if args.diagnostic_vm:
        diagnostic = json.loads(vm.read_text())
        require(diagnostic["vm_accepted"] is False and diagnostic["strict_lifecycle_issues"]
                and not (vm.parent / "acceptance.json").exists(), "diagnostic cannot replace strict acceptance")
    failure = None
    if args.failed_vm:
        require(args.namespace and not vm.exists(), "failed named VM must have no acceptance")
        lifecycle = root / "evidence" / (args.vm + ".log.json")
        failure = json.loads(lifecycle.read_text())
        require(failure["returncode"] != 0 or failure["supervisor_failure"] is not None, "actual failed lifecycle required")
        manifest = json.loads((evidence / (args.vm + ".sources.json")).read_text())
        for name, expected in manifest.items():
            require(sha(experiment / name) == expected, "failed runtime source/binary: " + name)
    sources = [path for path in root.rglob("*") if path.is_file()
               and not any(part in {".build", "evidence"} for part in path.relative_to(root).parts)]
    sources += list((experiment / "scripts").glob("g2-*"))
    sdk = Path(subprocess.check_output(["xcrun", "--show-sdk-path"], text=True, timeout=10).strip())
    headers = {}
    for framework, names in [("Metal", ["MTLDevice.h", "MTLBuffer.h", "MTLCommandBuffer.h", "MTLEvent.h"]),
                             ("Virtualization", ["VZVirtioSharedMemoryRegion.h", "VZCustomVirtioDeviceDelegate.h"])]:
        for name in names:
            path = sdk / "System/Library/Frameworks" / (framework + ".framework") / "Headers" / name
            headers[str(path)] = sha(path)
    logs = [path for path in (root / "evidence").rglob("*") if path.is_file()
            and (path.relative_to(root / "evidence").parts[0].startswith("metal-") or path.name.startswith(("run102.", "inspect-run102.", args.vm + ".", "inspect-" + args.vm + ".")))
            and path.name != args.output]
    fs = volume(root)
    record = {"g2_gate": "NOT_GO_PARTIAL", "guest_vulkan": False,
              "finished_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
              "source_sha256": {str(path.relative_to(experiment)): sha(path) for path in sorted(sources)},
              "sdk_headers": headers,
              "evidence_sha256": {str(path.relative_to(root)): sha(path) for path in sorted(logs)},
              "preserved_cpu_sha256": prior, "disk_stats": {str(path): identity(path) for path in sorted(disks)},
              "preserved_history_sha256": history,
              "preserved_closeout": preserved_closeout,
              "disk_holders": 0, "owned_processes": 0, "volume": fs, "storage": usage(root, fs["device"]),
              "host_acceptance_sha256": sha(host), "vm_acceptance_sha256": None if args.failed_vm or args.diagnostic_vm else sha(vm),
              "vm_diagnostic_sha256": sha(vm) if args.diagnostic_vm else None,
              "vm_accepted": not (args.failed_vm or args.diagnostic_vm), "failed_vm_lifecycle": failure,
              "signed_host_sha256": sha(build / "g2-host"),
              "host_acceptance_scope": "retained host-only evidence, not current-binary acceptance; see vm_accepted" if args.namespace else "host-only prerequisite",
              "branch": subprocess.check_output(["git", "branch", "--show-current"], cwd=root, text=True, timeout=5).strip()}
    destination = root / "evidence" / args.output
    with destination.open("x") as output: json.dump(record, output, indent=2)
    print(json.dumps({"g2_gate": record["g2_gate"], "vm_accepted": record["vm_accepted"], "disk_holders": 0, "owned_processes": 0,
                      "preserved_cpu_artifacts": len(prior), "source_files": len(sources),
                      "closeout_sha256": sha(destination)}))


if __name__ == "__main__": main()
