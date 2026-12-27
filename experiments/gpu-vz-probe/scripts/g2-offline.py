#!/usr/bin/env python3
"""Build/test G2 without signing or executing a VM/provider binary. No downloads."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import resource
import signal
import subprocess
import sys
import time


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--name", required=True, help="fresh local evidence basename")
    args = parser.parse_args()
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,63}", args.name):
        parser.error("simple basename required")
    root = Path(__file__).resolve().parent.parent
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(root / "G2"))
    from Paths import lab_root
    lab_root(root / "G2", create=True)
    os.umask(0o077)
    output = root / "G2/.build" / args.name
    evidence = root / "G2/evidence" / args.name
    for path in [output.parent, evidence.parent, output, evidence]:
        if path.is_symlink():
            raise SystemExit("output symlink refused")
    output.mkdir()
    evidence.mkdir()
    for name in ["home", "tmp", "module-cache"]:
        (output / name).mkdir()
    environment = dict(os.environ, HOME=str(output / "home"), TMPDIR=str(output / "tmp") + "/")
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    source_names = ["G1/Core.swift", "G2/Lifetime.swift", "G2/LifetimeTests.swift", "G2/LabProtocol.swift",
                    "G2/LabProtocolTests.swift", "G2/MetalBacking.swift", "G2/BlobProvider.swift", "G2/BlobDevice.swift",
                    "G2/Device.swift", "G2/Host.swift", "G2/Paths.py", "scripts/g2-offline.py"]
    sources = {name: sha(root / name) for name in source_names}
    jobs = []
    receipt = {"sources": sources, "jobs": jobs, "vm_boot": False, "gpu_dispatch": False,
               "g2_gate": "NOT_GO_PARTIAL", "host_binary_executed": False, "passed": False}

    def run(name, command, marker=None):
        log = evidence / (name + ".log")
        started = time.monotonic()
        with log.open("xb") as stream:
            child = subprocess.Popen(command, cwd=root, env=environment, stdout=stream,
                                     stderr=subprocess.STDOUT, start_new_session=True)
            try:
                while child.poll() is None:
                    if time.monotonic() - started >= 110 or log.stat().st_size > 2 * 1024**2:
                        raise RuntimeError("job deadline/log cap")
                    time.sleep(0.05)
            finally:
                # Only this job's process group; also reap descendants after a failed driver.
                try:
                    os.killpg(child.pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
                try:
                    child.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    os.killpg(child.pid, signal.SIGKILL)
                    child.wait(timeout=3)
                try:
                    os.killpg(child.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                jobs.append({"name": name, "command": command, "returncode": child.returncode,
                             "seconds": time.monotonic() - started, "log_sha256": sha(log)})
        text = log.read_text(errors="replace")
        print(text, end="", flush=True)
        if child.returncode != 0 or (marker and marker not in text):
            raise RuntimeError("failed job: " + name)

    compiler = ["xcrun", "swiftc", "-j", "2", "-target", "arm64-apple-macos27.0", "-swift-version", "5",
                "-warnings-as-errors", "-module-cache-path", str(output / "module-cache")]
    try:
        run("compiler", ["xcrun", "swiftc", "--version"])
        run("sdk", ["xcrun", "--show-sdk-path"])
        for name, inputs, marker in [
            ("lifetime", ["G2/Lifetime.swift", "G2/LifetimeTests.swift"], "G2_LIFETIME_TESTS_PASS"),
            ("protocol", ["G2/Lifetime.swift", "G2/LabProtocol.swift", "G2/LabProtocolTests.swift"], "G2_LAB_PROTOCOL_TESTS_PASS"),
        ]:
            binary = output / name
            run(name + "-build", compiler + ["-O", *inputs, "-o", str(binary)])
            run(name + "-test", [str(binary)], marker)
        host = output / "g2-host-compile-only"
        run("host-build", compiler + ["G1/Core.swift", "G2/Lifetime.swift", "G2/LabProtocol.swift",
                                     "G2/MetalBacking.swift", "G2/BlobProvider.swift", "G2/BlobDevice.swift",
                                     "G2/Device.swift", "G2/Host.swift", "-o", str(host)])
        receipt["binaries"] = {name: sha(output / name) for name in ["lifetime", "protocol", "g2-host-compile-only"]}
        if sources != {name: sha(root / name) for name in source_names}:
            raise RuntimeError("sources changed during tests")
        receipt["passed"] = True
    finally:
        with (evidence / "receipt.json").open("x") as stream:
            json.dump(receipt, stream, indent=2)
        print(json.dumps({"evidence": str(evidence), "passed": receipt["passed"], "g2_gate": receipt["g2_gate"]}))


if __name__ == "__main__":
    main()
