#!/usr/bin/env python3
"""Source-bound native boot-contract preflight; no image, VM or GPU workload."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

sys.dont_write_bytecode = True
from MetalCheck import require
from Paths import worktree_root


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--name", required=True)
    args = parser.parse_args()
    require(re.fullmatch(r"metal-[a-z0-9-]{1,40}", args.name), "build basename")
    os.umask(0o077)
    root = worktree_root(str(Path(__file__).resolve().parent))
    build, evidence = root / ".build" / args.name, root / "evidence" / args.name
    receipt_file = evidence / "receipt.json"
    receipt = json.loads(receipt_file.read_text())
    require(receipt["passed"] and receipt["slice"] == "host-compile-only" and receipt["vm_boot"] is False,
            "successful compile-only receipt")
    for name, digest in receipt["sources"].items():
        require(sha(root.parent / name) == digest, "compiled input changed: " + name)
    binary = build / "g2-host"
    require(sha(binary) == receipt["binaries"]["g2-host"], "compiled binary changed")
    job = next(job for job in receipt["jobs"] if job["name"] == "host-build")
    require(job["returncode"] == 0 and job["supervisor_failure"] is None
            and job["command"][job["command"].index("-j") + 1] == "2", "bounded two-worker compile")
    environment = dict(os.environ, HOME=str(build / "home"), TMPDIR=str(build / "tmp") + "/",
                       XDG_CACHE_HOME=str(build / "cache"), CLANG_MODULE_CACHE_PATH=str(build / "module-cache"))
    command = [str(binary), "--check-boot-contract"]
    result = subprocess.run(command, capture_output=True, text=True, env=environment, check=True, timeout=5)
    events = [json.loads(line) for line in result.stdout.splitlines()]
    expected = {"event": "g2_offline_boot_contract_pass", "networks": 0, "rejects_networked": True,
                "deadline_seconds": 140, "stop_grace_seconds": 8, "vm_created": False, "image_opened": False,
                "command_line": "console=hvc0 root=/dev/vda rw rootwait panic=0 pci=nomsi g2.phase=coherence "
                                "systemd.mask=systemd-networkd-wait-online.service"}
    require(events == [expected] and not result.stderr, "exact native offline boot contract")
    record = {"scope": "PASS source-bound host-only preflight; VM lifecycle still unverified", "vm_boot": False,
              "g2_gate": "NOT_GO_PARTIAL", "command": command, "result": events[0],
              "binary_sha256": sha(binary), "build_receipt_sha256": sha(receipt_file),
              "source_sha256": receipt["sources"], "checker_sha256": sha(Path(__file__))}
    with (evidence / "boot-preflight.json").open("x") as output: json.dump(record, output, indent=2)
    print(json.dumps(record))


if __name__ == "__main__":
    main()
