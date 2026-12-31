#!/usr/bin/env python3
"""Offline ARM64 helper build. Set HOMEBREW_PREFIX and a dedicated CARGO_HOME under target/."""
import argparse
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests/hvf/windows"))
import lab_paths
import winarm_lab as w

KEY_PATCH_SHA = "9e83970e1b9f17e1dce9dd270e8bf4be733511c3520b92d6d83a9f7697997fbc"
NVME_PATCH = "c84343d34164e69d5bfcfd374633d42c6bf3a1e4aa255928d6de7132e6964ec5"
INPUT_PATCH = "f6d347e1b8ba44187bf541ad345a5ec86bee6c601f27e940376ec5aa4cc37bca"
READ_PATCH = "c31d92796fdba7b0550008c72aed86a00244d9f591087902d6b51d77a01b4838"


FRAME_PATCH = "32fd05f4dc50fb8a132a52698e8d8edc15844140812277979bce81cf5c6bc74f"


def helper():
    path = ROOT / "scripts/test-hvf.py"
    lab_paths.owned(path, ROOT.stat().st_dev, directory=False)
    h = runpy.run_path(str(path))
    w.require(h.get("ROOT") == ROOT == lab_paths.ROOT and h.get("REV") == w.REV
              and h.get("KEY_PATCH_SHA") == KEY_PATCH_SHA
              and all(callable(h.get(key)) for key in ("run", "digest", "sign")),
              "missing or incompatible HVF build helper")
    return h


def build(source, bundle, *, interactive=False, notify=False):
    w.external_volume()
    lab_paths.reference(source, w.REV)
    cargo = lab_paths.target_directory(lab_paths.installation("CARGO_HOME"))
    w.require(cargo.parent == w.TARGET and cargo.name.startswith("cargo-"),
              "use a dedicated Cargo cache at target/cargo-*")
    lab_paths.target_directory(cargo / "registry")
    h = helper()
    w.preflight(bundle)
    run, target = h["run"], w.TARGET
    with tempfile.TemporaryDirectory(dir=target, prefix="hvf-setup-src-") as tmp:
        tmp = Path(tmp)
        env = dict(PATH=f"{lab_paths.brew()}/bin:/usr/bin:/bin", HOME=str(tmp), TMPDIR=str(tmp),
                   CARGO_HOME=str(cargo), CARGO_NET_OFFLINE="true", XDG_CACHE_HOME=str(tmp),
                   GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="/dev/null", GIT_OPTIONAL_LOCKS="0",
                   GIT_NO_REPLACE_OBJECTS="1", GIT_CEILING_DIRECTORIES=str(tmp), XCRUN_NO_CACHE="1")
        archive = tmp / "src.tar"
        run("/usr/bin/git", "archive", "--prefix=src/", "-o", archive, w.REV, cwd=source, env=env)
        run("/usr/bin/tar", "-xf", archive, "-C", tmp, env=env)
        src = tmp / "src"
        patches = [("keyboard", KEY_PATCH_SHA), ("nvme-setup", NVME_PATCH)]
        if interactive:
            patches.extend([("readonly-source", READ_PATCH), ("input-socket", INPUT_PATCH)])
        if notify:
            w.require(interactive, "frame notification requires the paired input runtime")
            patches.append(("frame-notify", FRAME_PATCH))
        for name, pin in patches:
            patch = h["ROOT"] / "native/hvf/patches" / (name + ".patch")
            w.require(h["digest"](patch) == pin, "patch changed: " + name)
            run("/usr/bin/git", "apply", "--whitespace=error", patch, cwd=src, env=env)
        out = tmp / "rust"
        env.update(CARGO_ENCODED_RUSTFLAGS=f"--remap-path-prefix={src}=/cocoa-way/bridgevm",
                   SOURCE_DATE_EPOCH=run("/usr/bin/git", "log", "-1", "--format=%ct", w.REV, cwd=source, env=env))
        run("cargo", "build", "--locked", "--offline", "--release", "-j2", "-p", "bridgevm-hvf",
            "--example", "hvf_gic_boot_probe", "--target-dir", out, cwd=src,
            env=env, seconds=900)
        stage = Path(tempfile.mkdtemp(dir=target, prefix="winarm-build-")) / "Contents"
        exe = stage / w.HELPER
        exe.parent.mkdir(parents=True)
        (stage / w.TPMS).parent.mkdir()
        w.copy_new(out / "release/examples/hvf_gic_boot_probe", exe, 0o700)
        h["sign"](exe)
        w.copy_new(bundle / w.TPMS, stage / w.TPMS)
        w.pinned(stage / w.TPMS, w.TPMS)
        print(stage, h["digest"](exe))


if __name__ == "__main__":
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path)
    parser.add_argument("--interactive", action="store_true")
    parser.add_argument("--notify", action="store_true")
    args = parser.parse_args()
    try:
        build(w.BRIDGE, args.bundle, interactive=args.interactive, notify=args.notify)
    except (OSError, ValueError, ImportError, subprocess.SubprocessError) as error:
        parser.error(str(error))
