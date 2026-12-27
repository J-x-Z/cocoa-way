#!/usr/bin/env python3
"""Build an isolated debug QA helper, or print a checked graphics-only env overlay.

python3 -IBS build_bridge.py baseline/Contents --receipt PATH --interactive --notify
python3 -IBS build_bridge.py --check candidate/Contents --receipt PATH --helper-sha256 SHA256

No VM entry point is called. The controller owns the lab, pass_fds, input,
display.fb, TPM state, and authorization of the new helper hash.
"""
import argparse
import json
import os
from pathlib import Path
import plistlib
import re
import runpy
import shutil
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
qa = runpy.run_path(str(ROOT / "scripts/build-winarm-runtime.py"))
w = qa["w"]
sys.path.insert(0, str(HERE))
import prepare as venus

TARGET = w.TARGET
# The receipt includes absolute paths. Relocation does not authorize a new pin.
PIN = "f4603e15eb246eab7b57e7f2b9295d28d71e2c15d7c6906c89213bae7cf41bd6"
CRYPTO_PIN = "eb4e14b7f6ef10df40a60f7a078920c44e6b24be23f76eb1f657142becfeb4e7"
ENTITLEMENTS = ROOT / "native/hvf/entitlements.plist"
BUDGET = 2 << 30


def patches(interactive, notify):
    w.require(interactive or not notify, "--notify requires --interactive")
    items = [("keyboard", qa["KEY_PATCH_SHA"]), ("nvme-setup", qa["NVME_PATCH"])]
    if interactive:
        items += [("readonly-source", qa["READ_PATCH"]), ("input-socket", qa["INPUT_PATCH"])]
    if notify:
        items.append(("frame-notify", qa["FRAME_PATCH"]))
    return items


def inspect(*cmd):
    # Read-only tool invocations. Never run the helper, even for --help.
    return subprocess.check_output(cmd, stdin=subprocess.DEVNULL, stderr=subprocess.PIPE,
                                   timeout=30, text=True,
                                   env={"PATH": "/usr/bin:/bin", "XCRUN_NO_CACHE": "1"})


def check_link(text, *, prefix=None, tpm=False):
    paths, imports = [], []
    for block in text.split("Load command ")[1:]:
        cmd = re.search(r"^\s*cmd (LC_\w+)$", block, re.M)
        w.require(cmd, "unknown Mach-O load command")
        name = cmd[1]
        w.require(name != "LC_DYLD_ENVIRONMENT", "embedded loader environment")
        if name == "LC_RPATH":
            paths.append(re.search(r"^\s*path (.*) \(offset \d+\)$", block, re.M)[1])
        elif name.endswith("_DYLIB") and name != "LC_ID_DYLIB":
            dep = re.search(r"^\s*name (.*) \(offset \d+\)$", block, re.M)[1]
            if not dep.startswith(("/usr/lib/", "/System/Library/")) or ".." in Path(dep).parts:
                imports.append(dep)
    w.require("Load command 0" in text and paths == ([str(prefix/"lib")] if prefix else []),
              "unexpected library search path")
    expected = ["@rpath/libvirglrenderer.1.dylib"] if prefix else [str(w.crypto_library())] if tpm else []
    w.require(imports == expected, "unexpected external library dependency")


def verify_binary(path, **kind):
    inspect("/usr/bin/codesign", "--verify", "--strict", path)
    check_link(inspect("/usr/bin/otool", "-arch", "arm64", "-l", path), **kind)


def stack(receipt):
    w.require(venus.REV == w.REV and w.TARGET == venus.TARGET, "wrong QA revision")
    w.node(receipt)
    prefix = receipt.parent / "prefix"
    config = venus.checked_interface(receipt, PIN)
    for subdir in (prefix.parent, prefix, prefix/"lib", prefix/"libexec"):
        w.node(subdir, directory=True)
    for name in venus.RUNTIME:
        path = prefix / name
        w.node(path)
        if name != str(venus.ICD):
            verify_binary(path)
    w.require(os.access(prefix / "libexec/virgl_render_server", os.X_OK), "server not executable")
    # The existing pinned libtpms imports exactly this file, not a search path.
    crypto = w.crypto_library()
    venus.check(crypto, CRYPTO_PIN)
    verify_binary(crypto)
    return config


def graphics_env(config):
    env = dict(config["renderer_env"])
    # The loader otherwise falls back to a bare dylib name for this optional
    # symbol probe. DXMT lacks D3D12CreateDevice; do not advertise D3D12.
    env["NPT_D3D12_LIBRARY_PATH"] = env["NPT_D3D11_LIBRARY_PATH"]
    env.update(BRIDGEVM_RAMFB="1", BRIDGEVM_VIRTIO_GPU="1", BRIDGEVM_VIRTIO_GPU_3D="1",
               BRIDGEVM_VIRTIO_GPU_PCI_DEVICE_ID="0x1050", BRIDGEVM_VIRTIO_GPU_HOSTMEM_MIB="512")
    return env


def check_candidate(contents, expected, receipt):
    w.require(contents.name == "Contents" and contents.parent.parent == TARGET
              and re.fullmatch(r"winarm-build-[a-z0-9_]+", contents.parent.name),
              "expected isolated target/winarm-build-*/Contents")
    w.require(expected and re.fullmatch("[a-f0-9]{64}", expected), "helper SHA-256 required")
    for directory in (contents.parent, contents, contents/"Resources", contents/"Frameworks"):
        w.node(directory, 0o700, directory=True)
    exe, tpm = contents / w.HELPER, contents / w.TPMS
    w.node(exe, 0o700)
    w.pinned(exe, w.HELPER, expected=expected)
    w.pinned(tpm, w.TPMS)
    verify_binary(exe, prefix=receipt.parent / "prefix")
    verify_binary(tpm, tpm=True)
    granted = plistlib.loads(inspect("/usr/bin/codesign", "-d", "--entitlements", "-", "--xml", exe).encode())
    w.require(granted == {"com.apple.security.hypervisor": True}, "unexpected helper entitlements")
    return graphics_env(stack(receipt))


def compile_debug(work, items, config, h):
    for sub in ("home", "tmp", "modules", "cache", "cargo", "logs"):
        (work / sub).mkdir()
    venus.source(work)
    src = work / "bridgevm"
    for name, sha in items:
        patch = ROOT / "native/hvf/patches" / (name + ".patch")
        venus.check(patch, sha)
        venus.run(work, "patch-" + name, "git", "apply", "--whitespace=error", patch, cwd=src)
    epoch = h["run"]("git", "log", "-1", "--format=%ct", w.REV, cwd=w.BRIDGE)
    venus.run(work, "debug", "cargo", "build", "--offline", "--locked", "--profile", "dev",
              "-j2", "-p", "bridgevm-hvf", *config["cargo_args"], "--example", venus.HELPER,
              "--target-dir", work/"rust", cwd=src, seconds=900,
              SOURCE_DATE_EPOCH=epoch, CARGO_PROFILE_DEV_DEBUG="1",
              CARGO_PROFILE_DEV_SPLIT_DEBUGINFO="packed",
              RUSTFLAGS=f"--remap-path-prefix={src}=/cocoa-way/bridgevm",
              **config["build_env"])
    return work / "rust/debug/examples" / venus.HELPER


def uuid(path):
    text = inspect("/usr/bin/otool", "-arch", "arm64", "-l", path)
    value, = re.findall(r"^\s*uuid ([0-9A-Fa-f-]+)$", text, re.M)
    return value


def stage_symbols(binary, contents):
    # Cargo's unqualified .dSYM can be a relative symlink to the hashed bundle.
    symbols = binary.with_suffix(".dSYM").resolve(strict=True)
    w.require(symbols.is_relative_to(binary.parent) and symbols.is_dir(), "unexpected dSYM")
    dwarf, = (symbols / "Contents/Resources/DWARF").iterdir()
    w.require(uuid(dwarf) == uuid(contents / w.HELPER), "debug symbols do not match helper")
    symbols.rename(contents.parent / "bridge-hvf.dSYM")


def build(bundle, interactive, notify, receipt):
    w.external_volume()
    w.lab_paths.reference(w.BRIDGE, w.REV)
    h = qa["helper"]()
    items = patches(interactive, notify)
    w.preflight(bundle)
    w.require(h["run"]("git", "rev-parse", "HEAD", cwd=w.BRIDGE) == w.REV, "wrong checkout")
    w.require(shutil.disk_usage(TARGET).free > BUDGET, "insufficient space")
    w.require(plistlib.loads(ENTITLEMENTS.read_bytes()) == {"com.apple.security.hypervisor": True},
              "unexpected QA entitlements")
    config = stack(receipt)
    root = Path(tempfile.mkdtemp(prefix="winarm-build-", dir=TARGET))
    contents = root / "Contents"
    print("building in", root, file=sys.stderr, flush=True)
    # Keep only this candidate's build logs/symbols. Cargo and all tool caches
    # live in our own temporary directory, never next to the reference tree.
    with tempfile.TemporaryDirectory(dir=root, prefix="build-") as scratch:
        work = Path(scratch)
        old_limit = venus.LIMIT
        try:
            venus.LIMIT = BUDGET
            binary = compile_debug(work, items, config, h)
        finally:
            venus.LIMIT = old_limit
            if (work/"logs").exists():
                (work/"logs").rename(root/"logs")
        w.require(venus.size(root) < BUDGET - (32 << 20), "budget exceeded")
        exe = contents / w.HELPER
        exe.parent.mkdir(parents=True)
        (contents / w.TPMS).parent.mkdir()
        w.copy_new(binary, exe, 0o700)
        h["sign"](exe)
        w.copy_new(bundle / w.TPMS, contents / w.TPMS)
        stage_symbols(binary, contents)
        sha = h["digest"](exe)
        check_candidate(contents, sha, receipt)
    print(contents, sha)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("contents", type=Path)
    parser.add_argument("--receipt", type=Path, required=True, help="independently pinned target/venus-local-*/bridge.json")
    parser.add_argument("--interactive", action="store_true")
    parser.add_argument("--notify", action="store_true")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--helper-sha256")
    args = parser.parse_args()
    w.external_volume()
    if args.check:
        if args.interactive or args.notify:
            parser.error("--interactive and --notify are build options")
        if not args.helper_sha256:
            parser.error("--check requires --helper-sha256")
        print(json.dumps(check_candidate(args.contents.absolute(), args.helper_sha256,
                                         args.receipt.absolute()), sort_keys=True))
    else:
        if args.helper_sha256:
            parser.error("--helper-sha256 is for --check only")
        os.umask(0o077)
        build(args.contents.absolute(), args.interactive, args.notify, args.receipt.absolute())


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, ImportError, subprocess.SubprocessError) as error:
        raise SystemExit(str(error)) from None
