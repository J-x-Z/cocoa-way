#!/usr/bin/env python3
"""Fresh, bounded Linux ELF + signed reset Host staging; never boots a VM."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

sys.dont_write_bytecode = True
G2 = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(G2))
from Paths import brew_prefix, checked, volume, worktree_root


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--name", required=True)
    parser.add_argument("--compile-receipt", required=True, type=Path)
    parser.add_argument("--source-root", required=True, type=Path,
                        help="separate retained experiments/gpu-vz-probe (read only)")
    parser.add_argument("--reuse-stage", type=Path, help="reuse only an exactly source-bound prior ELF, never its Host")
    args = parser.parse_args()
    worktree_root(str(G2))
    retained = checked(args.source_root, directory=True)
    if (retained.parts[-2:] != ("experiments", "gpu-vz-probe")
            or retained.is_relative_to(G2.parents[2]) or G2.is_relative_to(retained)
            or volume(retained)["uuid"] != volume(G2)["uuid"]):
        parser.error("separate retained experiment on the same external volume required")
    boot = [checked(retained / ".build/arch" / name) for name in ("Image", "g0-initramfs.img")]
    if not re.fullmatch(r"venus-reset-stage[0-9]{1,3}", args.name):
        parser.error("fresh owned stage required")
    compiled_file = checked(args.compile_receipt)
    if not compiled_file.is_relative_to(G2 / "evidence"):
        parser.error("owned compile receipt required")
    compiled = json.loads(compiled_file.read_text())
    if not compiled["pass"] or compiled["changed_inputs"]:
        raise SystemExit("successful build required")
    for raw, digest in compiled["hashes"].items():
        if (Path(raw).suffix in {".swift", ".c", ".h", ".sh", ".dylib"} or Path(raw).name == "Run.py") and sha(checked(raw)) != digest:
            raise SystemExit("compile source changed: " + raw)
    stage = G2 / ".build" / args.name
    os.umask(0o077)
    stage.mkdir()
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
    for key, name in (("HOME", "home"), ("TMPDIR", "tmp"), ("XDG_CACHE_HOME", "cache")):
        path = stage / name; path.mkdir(); env[key] = str(path)
    jobs = []
    def run(label, seconds, command):
        log = args.name + "-" + label + ".log"
        result = subprocess.run([sys.executable, "-B", str(G2 / "Bounded.py"), "--root", str(G2),
                                 "--seconds", str(seconds), "--log", log, "--", *command],
                                cwd=G2.parent, env=env, check=False)
        jobs.append(json.loads((G2 / "evidence" / (log + ".json")).read_text()))
        if result.returncode: raise SystemExit(result.returncode)
    old = json.loads((G2 / ".build/venus-guest-stage/receipt.json").read_text())
    sources = list(old["source_sha256"])
    sources += [".build/renderer-native-20261105/out-thread/subprojects/venus-protocol-1.1.3/vn_protocol_driver_semaphore.h",
                "Guest/venus-reset-run.sh", "Arch/guest-run.sh"]
    hashes = {name: sha(checked(G2 / name)) for name in sources}
    command = [str(brew_prefix() / "bin/zig"), "build-exe", "-j2", "-target", "aarch64-linux-musl", "-O", "safe",
               "-static", "-lc", "-fstrip", "-fsanitize-c=trap", "--cache-dir", str(stage / "zig-local"),
               "--global-cache-dir", str(G2 / ".build/venus-guest-cross1-20261105/zig-global")]
    for flag, path in (("-I", "Renderer"), ("-I", ".build/deps/virglrenderer-50282235/src"),
                       ("-isystem", ".build/deps/virglrenderer-50282235/src/drm/drm-uapi"),
                       ("-isystem", ".build/deps/vulkan-headers-local/include"),
                       ("-isystem", ".build/renderer-native-20261105/out-thread/subprojects/venus-protocol-1.1.3")):
        command += [flag, str(G2 / path)]
    binary = stage / "venus-queue.aarch64"
    command += ["-cflags", "-std=c17", "-D_GNU_SOURCE", "-O1", "-Wall", "-Wextra", "-Werror", "--",
                str(G2 / "Renderer/NativeMemory.c"), str(G2 / "Guest/venus-drm.c"),
                str(G2 / "Guest/venus-queue.c"), "-femit-bin=" + str(binary)]
    if args.reuse_stage:
        previous = checked(args.reuse_stage, directory=True)
        if not previous.is_relative_to(G2 / ".build") or not re.fullmatch(r"venus-reset-stage[0-9]{1,3}", previous.name):
            raise SystemExit("owned reuse stage required")
        receipt = json.loads(checked(previous / "receipt.json").read_text())
        compiler_inputs = {name: digest for name, digest in hashes.items() if not name.endswith(".sh")}
        prior_inputs = {name: digest for name, digest in receipt["source_sha256"].items() if not name.endswith(".sh")}
        if receipt["target"] != "aarch64-linux-musl" or prior_inputs != compiler_inputs or sha(checked(previous / binary.name)) != receipt["binary_sha256"]:
            raise SystemExit("reused ELF source mismatch")
        shutil.copyfile(previous / binary.name, binary)
    else:
        run("cross", 110, command)
    for name, digest in hashes.items():
        if sha(G2 / name) != digest: raise SystemExit("cross input changed: " + name)
    with (stage / "sources.sha256").open("x") as output:
        output.writelines(digest + "  " + name + "\n" for name, digest in hashes.items())
    with (stage / "binary.sha256").open("x") as output: output.write(sha(binary) + "  venus-queue.aarch64\n")
    with (stage / "receipt.json").open("x") as output:
        json.dump({"target": "aarch64-linux-musl", "binary_sha256": sha(binary),
                   "binary_bytes": binary.stat().st_size, "source_sha256": hashes, "executed_in_guest": False}, output, indent=2)
    unsigned = G2 / ".build" / compiled_file.parent.name / "g2-host-venus"
    if sha(unsigned) != compiled["binaries"]["g2-host-venus"]: raise SystemExit("compiled Host changed")
    host = stage / "g2-host"; shutil.copyfile(unsigned, host); host.chmod(0o700)
    run("sign", 30, ["/usr/bin/codesign", "--sign", "-", "--entitlements", str(G2.parent / "entitlements.plist"), str(host)])
    run("signature", 30, ["/usr/bin/codesign", "--verify", "--strict", "--verbose=2", str(host)])
    paths = [Path(p) for p in compiled["hashes"] if Path(p).suffix in {".swift", ".c", ".h", ".sh", ".py", ".dylib"}]
    paths += [G2 / p for p in hashes]
    paths += [host, binary, stage / "receipt.json", stage / "binary.sha256", stage / "sources.sha256", compiled_file,
              Path(__file__), G2 / "VenusResetCheck.py", G2.parent / "scripts/g2-run.py", G2.parent / "scripts/g2-prepare.py",
              G2.parent / "entitlements.plist"]
    if (G2 / "VenusFaultCheck.py").is_file(): paths.append(G2 / "VenusFaultCheck.py")
    paths += boot
    artifacts = {str(checked(p)): sha(p) for p in paths}
    readiness = G2 / "evidence" / (args.name + "-readiness.json")
    with readiness.open("x") as output:
        json.dump({"guest_go": False, "signed_host": str(host), "guest_stage": str(stage),
                   "guest_control_and_compile_receipt": str(compiled_file), "artifacts_sha256": artifacts, "jobs": jobs}, output, indent=2)
    print(json.dumps({"readiness": str(readiness), "inputs": len(artifacts), "vm_booted": False}))


if __name__ == "__main__":
    main()
