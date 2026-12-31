#!/usr/bin/env python3
"""Bounded real host Metal tests and compile-only VZ integration; no VM/downloads."""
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

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "G2"))
from Paths import identity, usage, volume, worktree_root


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--name", required=True)
    parser.add_argument("--lifecycle", action="store_true", help="focused real-Metal cancellation slice; skip old protocol/GPU matrix")
    parser.add_argument("--host-only", action="store_true", help="compile current VZ Host only; no host test suite or VM")
    parser.add_argument("--blob-boundary", action="store_true", help="focused standard resource/provider CPU tests; no VZ/Metal workload")
    parser.add_argument("--blob-metal", action="store_true", help="one native provider Metal test; requires blob-boundary and a coordinated GPU window")
    args = parser.parse_args()
    if sum([args.lifecycle, args.host_only, args.blob_boundary]) > 1: parser.error("choose lifecycle, host-only or blob-boundary")
    if args.blob_metal and not args.blob_boundary: parser.error("blob-metal requires blob-boundary")
    if not re.fullmatch(r"metal-[a-z0-9-]{1,40}", args.name):
        parser.error("fresh metal- basename required")
    os.umask(0o077)
    experiment = Path(__file__).resolve().parent.parent
    root = worktree_root(str(experiment / "G2"))
    output, evidence = root / ".build" / args.name, root / "evidence" / args.name
    output.mkdir(); evidence.mkdir()
    for name in ["home", "tmp", "cache", "module-cache"]:
        (output / name).mkdir()
    env = dict(os.environ, HOME=str(output / "home"), TMPDIR=str(output / "tmp") + "/",
               XDG_CACHE_HOME=str(output / "cache"), CLANG_MODULE_CACHE_PATH=str(output / "module-cache"))
    files = ["G1/Core.swift", "G2/Lifetime.swift", "G2/LifetimeTests.swift", "G2/LabProtocol.swift",
             "G2/LabProtocolTests.swift", "G2/MetalBacking.swift", "G2/MetalTests.swift", "G2/Device.swift",
             "G2/Host.swift", "G2/BlobProvider.swift", "G2/BlobDevice.swift", "G2/MetalCheck.py", "scripts/g2-metal.py"]
    if args.blob_boundary: files += ["G2/BlobBoundaryTests.swift"]
    if args.blob_metal: files += ["G2/BlobMetalTests.swift"]
    if args.lifecycle:
        files += ["G2/MetalLifecycleTests.swift", "G2/MetalLifecycleCheckTests.py"]
    inputs = {name: sha(experiment / name) for name in files}
    fs = volume(root); initial = usage(root, fs["device"])
    jobs = []
    receipt = {"sources": inputs, "jobs": jobs, "passed": False, "g2_gate": "NOT_GO_PARTIAL",
               "vm_boot": False, "guest_vulkan": False, "volume": fs, "storage_before": initial,
               "metal_workload": args.blob_metal or not (args.host_only or args.blob_boundary),
               "slice": "standard-blob-boundary" if args.blob_boundary else "host-compile-only" if args.host_only else "metal-lifecycle" if args.lifecycle else "metal-prerequisite",
               "started_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}
    if args.lifecycle or args.host_only or args.blob_boundary:
        historical = json.loads((root / ("evidence/metal-closeout-final-vz-20261104.json" if args.blob_boundary else "evidence/metal-closeout.json")).read_text())
        protected = dict(historical["preserved_cpu_sha256"])
        protected.update({name: digest for name, digest in historical["evidence_sha256"].items()
                          if "run101" in name or "run102" in name or args.blob_boundary and "run105" in name})
        protected[".build/metal-vz-final-20261104/g2-host" if args.blob_boundary else ".build/metal-vz/g2-host"] = historical["signed_host_sha256"]
        receipt["preserved_history"] = protected
        receipt["preserved_disk_stats"] = historical["disk_stats"]

        def preserve_history():
            for name, digest in protected.items():
                if sha(root / name) != digest: raise RuntimeError("historical artifact changed: " + name)
            for path, info in historical["disk_stats"].items():
                if identity(path) != info: raise RuntimeError("historical disk stat changed: " + path)
        preserve_history()

    def limits():
        resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
        resource.setrlimit(resource.RLIMIT_CPU, (20, 25))
        resource.setrlimit(resource.RLIMIT_FSIZE, (16 * 1024**2, 16 * 1024**2))
        signal.signal(signal.SIGXFSZ, signal.SIG_IGN)

    def run(name, command, seconds=60):
        log = evidence / (name + ".log")
        started = time.monotonic()
        failure = None
        max_rss = 0
        def interrupted(signum, frame):
            raise InterruptedError(f"supervisor signal {signum}")
        previous = signal.signal(signal.SIGTERM, interrupted)
        try:
            with log.open("xb") as stream:
                child = subprocess.Popen(command, cwd=experiment, env=env, stdout=stream, stderr=subprocess.STDOUT,
                                         start_new_session=True, preexec_fn=limits)
                try:
                    sample_at = started
                    while child.poll() is None:
                        now = time.monotonic()
                        if now - started > seconds - 8: raise TimeoutError("job deadline")
                        if log.stat().st_size > 2 * 1024**2: raise RuntimeError("log cap")
                        if now >= sample_at:
                            rows = subprocess.check_output(["ps", "-axo", "pgid=,rss="], text=True, timeout=3).splitlines()
                            rss = sum(int(row.split()[1]) * 1024 for row in rows if len(row.split()) == 2 and int(row.split()[0]) == child.pid)
                            max_rss = max(max_rss, rss)
                            if rss > 512 * 1024**2: raise RuntimeError("sampled RSS cap")
                            current = usage(root, fs["device"])
                            if current["available"] < 2 * 1024**3 or current["used"] - initial["used"] > 256 * 1024**2:
                                raise RuntimeError("storage reserve/growth cap")
                            sample_at = now + 0.2
                        time.sleep(0.025)
                except BaseException as error:
                    failure = repr(error)
                finally:
                    signal.signal(signal.SIGTERM, signal.SIG_IGN)
                    try: os.killpg(child.pid, signal.SIGTERM)
                    except ProcessLookupError: pass
                    try: child.wait(timeout=4)
                    except subprocess.TimeoutExpired:
                        os.killpg(child.pid, signal.SIGKILL); child.wait(timeout=3)
                    try: os.killpg(child.pid, signal.SIGKILL)
                    except ProcessLookupError: pass
                    jobs.append({"name": name, "command": command, "returncode": child.returncode,
                        "supervisor_failure": failure, "seconds": time.monotonic() - started,
                        "owned_pid": child.pid, "maximum_sampled_group_rss": max_rss, "log_sha256": sha(log)})
        finally:
            signal.signal(signal.SIGTERM, previous)
        print(json.dumps(jobs[-1]), flush=True)
        if failure or child.returncode: raise RuntimeError("failed job " + name + ": " + str(failure))

    compiler = ["xcrun", "swiftc", "-j", "2", "-target", "arm64-apple-macos27.0", "-swift-version", "5",
                "-warnings-as-errors", "-O", "-module-cache-path", str(output / "module-cache")]
    try:
        for name, command in [("os", ["sw_vers"]), ("xcode", ["xcodebuild", "-version"]),
                              ("swift", ["xcrun", "swiftc", "--version"]), ("sdk", ["xcrun", "--show-sdk-path"])]:
            run(name, command)
        suites = [] if args.lifecycle or args.host_only or args.blob_boundary else [("lifetime", ["G2/Lifetime.swift", "G2/LifetimeTests.swift"])]
        if args.lifecycle:
            suites += [("metal-lifecycle", ["G2/Lifetime.swift", "G2/LabProtocol.swift", "G2/MetalBacking.swift", "G2/MetalLifecycleTests.swift"])]
        elif args.blob_boundary:
            suites += [("blob-boundary", ["G1/Core.swift", "G2/Lifetime.swift", "G2/BlobProvider.swift", "G2/BlobDevice.swift", "G2/BlobBoundaryTests.swift"])]
            if args.blob_metal:
                suites += [("blob-metal", ["G1/Core.swift", "G2/Lifetime.swift", "G2/BlobProvider.swift", "G2/BlobDevice.swift", "G2/BlobMetalTests.swift"])]
        elif not args.host_only:
            suites += [("protocol", ["G2/Lifetime.swift", "G2/LabProtocol.swift", "G2/LabProtocolTests.swift"]),
                       ("metal", ["G2/Lifetime.swift", "G2/LabProtocol.swift", "G2/MetalBacking.swift", "G2/MetalTests.swift"])]
        for name, sources in suites:
            binary = output / name
            run(name + "-build", compiler + sources + ["-o", str(binary)], 110)
            run(name + "-test", [str(binary)])
        run("host-build", compiler + ["G1/Core.swift", "G2/Lifetime.swift", "G2/LabProtocol.swift", "G2/MetalBacking.swift",
            "G2/BlobProvider.swift", "G2/BlobDevice.swift", "G2/Device.swift", "G2/Host.swift", "-o", str(output / "g2-host")], 110)
        if args.lifecycle:
            run("lifecycle-check-tests", [sys.executable, "-B", "G2/MetalLifecycleCheckTests.py", "--name", args.name])
        receipt["binaries"] = {name: sha(output / name) for name in [*[name for name, _ in suites], "g2-host"]}
        if inputs != {name: sha(experiment / name) for name in files}: raise RuntimeError("inputs changed")
        if args.lifecycle or args.host_only or args.blob_boundary: preserve_history()
        receipt["passed"] = True
    finally:
        receipt["storage_after"] = usage(root, fs["device"])
        with (evidence / "receipt.json").open("x") as stream: json.dump(receipt, stream, indent=2)
    print(json.dumps({"passed": receipt["passed"], "evidence": str(evidence)}))


if __name__ == "__main__":
    main()
