#!/usr/bin/env python3
"""Bounded, opt-in hardware checks with disposable media. Only --console opens a window."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"
sys.path.insert(0, str(ROOT / "tests/hvf"))
from esp import disk

REV = "e505c35acb14c782d678617199ea2156289d93dd"
CODE_SHA = "241ce0117723bf30008e83ce1329528c3486398ce6256d943cd1300defffd8ff"
KEY_PATCH_SHA = "9e83970e1b9f17e1dce9dd270e8bf4be733511c3520b92d6d83a9f7697997fbc"


def check(ok, message):
    if not ok:
        raise ValueError(message)


def run(*args, cwd=ROOT, env=None, seconds=30):
    proc = subprocess.run(args, cwd=cwd, env=env, check=True, timeout=seconds,
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)
    return proc.stdout.decode("utf-8", errors="replace").strip()


def sign(path):
    run("codesign", "-s", "-", "--force", "--timestamp=none", "--entitlements",
        ROOT / "native/hvf/entitlements.plist", path)
    run("codesign", "--verify", "--strict", path)


def digest(path):
    with path.open("rb") as f:
        h = sha256()
        for data in iter(lambda: f.read(65536), b""):
            h.update(data)
        return h.hexdigest()


def engine(checkout, scratch, physical=False):
    check(run("git", "rev-parse", "HEAD", cwd=checkout) == REV, "wrong BridgeVM revision")
    check(not run("git", "status", "--short", "--untracked-files=all", cwd=checkout),
          "BridgeVM must be a clean pinned checkout")
    firmware = checkout / "crates/bridgevm-hvf/firmware/edk2-aarch64-secure-code.fd"
    check(digest(firmware) == CODE_SHA, "firmware changed")
    target = TARGET / ("bridge-runtime-keys" if physical else "bridge-runtime")
    with tempfile.TemporaryDirectory(dir=scratch) as build:
        source = checkout
        if physical:
            patch = ROOT / "native/hvf/patches/keyboard.patch"
            check(digest(patch) == KEY_PATCH_SHA, "keyboard patch changed")
            source = Path(build) / "source"
            archive = Path(build) / "source.tar"
            run("git", "archive", "--prefix=source/", "-o", archive, REV, cwd=checkout)
            run("tar", "-xf", archive, "-C", build)
            run("git", "apply", "--whitespace=error", "--directory=" + str(source.relative_to(ROOT)), patch)
        run("cargo", "build", "--locked", "--offline", "-j1", "-p", "bridgevm-hvf",
            "--example", "hvf_gic_boot_probe", "--target-dir", target, cwd=source,
            env=dict(os.environ, TMPDIR=build), seconds=600)
    executable = scratch / "bridge-hvf"
    shutil.copyfile(target / "debug/examples/hvf_gic_boot_probe", executable)
    executable.chmod(0o700)
    sign(executable)
    return executable, firmware


def test_board(name, command, env, scratch, identity):
    media = scratch / "test.raw"
    expected = digest(media)
    serial = scratch / (name + ".serial")
    start = time.monotonic_ns()
    stdout = run(*command, cwd=scratch, env=env, seconds=30)
    elapsed = time.monotonic_ns() - start
    check(expected == digest(media), "unexpected writes to test image")
    check(serial.stat().st_size <= 4 << 20, "unexpected serial log size")
    data = serial.read_bytes()
    found = re.findall(rb"(?m)^CW_EFI_V1 ARCH=ARM64 ACPI2=1 GOP=(\d{3,5}x\d{3,5}) RESET=shutdown\r?$", data)
    check(len(found) == 1 and b"NVMe" in data and b"ConvertPages: failed" not in data,
          f"{name}: missing guest receipt, bad device or firmware allocation warning")
    fields = re.findall(rb"(?m)^CW_PLATFORM TCG2=([01]) BANKS=(\d+) ACTIVE=(\d+) "
                        rb"SECURE=(unknown|[01]) SETUP=(unknown|[01])(?: VAR=(\w+))?\r?$", data)
    check(len(fields) == 1, f"{name}: missing EFI platform state")
    present, banks, active, secure, setup, variable = fields[0]
    if name.startswith("bridge"):
        check("stop: PSCI 0x84000008 (system off)" in stdout, "missing guest shutdown")
    return dict(engine=identity, gop=found[0].decode(), acpi2=True, serial_sha256=digest(serial),
                tcg2=present == b"1", pcr_banks=int(banks), active_banks=int(active),
                secure_boot=None if secure == b"unknown" else secure == b"1",
                setup_mode=None if setup == b"unknown" else setup == b"1",
                probe_variable=variable.decode() or None,
                disk_sha256=expected, process_wall_ns=elapsed, os_boot=False, hardware_3d=False)


def stateful_board(exe, config, env, scratch, template, path, expected):
    """Private ephemeral board, never attach a user's flash, TPM state or disk."""
    check(not path.is_symlink() and path.is_file() and path.stat().st_size <= 16 << 20,
          "expected a local libtpms 0.10 build")
    bundle = scratch / "Contents"
    helper = bundle / "Resources/bridge-hvf"
    library = bundle / "Frameworks/libtpms.0.dylib"
    helper.parent.mkdir(parents=True)
    library.parent.mkdir()
    shutil.copy(exe, helper)
    shutil.copyfile(path, library)
    check(digest(library) == expected, "libtpms SHA-256 does not match the requested build")
    run("codesign", "--verify", "--strict", helper)
    boards = {}
    with tempfile.TemporaryDirectory(prefix="platform-", dir=scratch) as tmp:
        vars_file = Path(tmp) / "test-vars.fd"
        state = Path(tmp) / "tpm"
        state.mkdir()
        shutil.copyfile(template, vars_file)
        for action in ("written", "restored"):
            label = "bridge-" + action
            settings = config | {"TPM_STATE_DIR": state, "AARCH64_UEFI_VARS": vars_file,
                                 "AARCH64_UEFI_VARS_WRITABLE": 1,
                                 "BOOT_PROBE_SERIAL_OUT": scratch / (label + ".serial")}
            owned = env | {"BRIDGEVM_" + k: str(v) for k, v in settings.items()}
            result = test_board(label, [helper], owned, scratch, {
                "revision": REV, "bootrom": CODE_SHA, "binary": digest(helper), "libtpms": expected})
            check(result["tcg2"] and result["pcr_banks"] and result["active_banks"] & 2,
                  "UEFI did not see a TPM 2.0 device with an active SHA256 bank")
            check(result["probe_variable"] == action, "unexpected UEFI variable persistence")
            check(vars_file.stat().st_size == template.stat().st_size and
                  digest(vars_file) != digest(template), "no flash variable writeback")
            check(any(p.is_file() and p.stat().st_size for p in state.iterdir()), "no TPM state saved")
            result["state_files_present"] = True
            boards[label] = result
    return boards


def console_board(exe, config, env, scratch, physical=False):
    viewer = scratch / "board-console"
    options = ["-D", "CW_PHYSICAL_KEYS"] if physical else []
    run("xcrun", "swiftc", "-parse-as-library", "-swift-version", "5", "-warnings-as-errors",
        "-target", "arm64-apple-macos15.0", "-O", *options,
        *(ROOT / "native/hvf/console" / name for name in
          ("BridgeInput.swift", "BridgeSurface.swift", "ConsoleView.swift")),
        ROOT / "tests/hvf/console/BoardTest.swift", "-o", viewer, seconds=120)
    commands = scratch / "input.ctl"
    commands.touch(mode=0o600, exist_ok=False)
    settings = config | {"DISPLAY_EXPORT_FB": scratch / "display.fb", "DISPLAY_EXPORT_MS": 33,
                         "RAMFB_DISPLAY_EXPORT_MS": 33, "INPUT_CONTROL": commands,
                         "BOOT_PROBE_WATCHDOG_MS": 25000}
    owned = env | {"BRIDGEVM_" + k: str(v) for k, v in settings.items()}
    # Neither helper may outlive the other after a test failure.
    with subprocess.Popen([viewer], cwd=scratch, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as ui:
        try:
            result = test_board("bridge", [exe], owned, scratch, {
                "revision": REV, "bootrom": CODE_SHA, "binary": digest(exe), "console": digest(viewer),
                "keyboard_patch": KEY_PATCH_SHA if physical else None})
            raw, _ = ui.communicate(timeout=3)
            check(ui.returncode == 0, "console did not draw and acknowledge the guest patterns")
        finally:
            if ui.poll() is None:
                ui.kill()
    frames = json.loads(raw)
    check([f["stage"] for f in frames] == list(range(4)) and
          all(f"{f['width']}x{f['height']}" == result["gop"] for f in frames) and
          all(b["sequence"] > a["sequence"] for a, b in zip(frames, frames[1:])), "invalid console receipts")
    data = (scratch / "bridge.serial").read_bytes()
    proof = re.findall(rb"(?m)^CW_(PATTERN \d+|KEY \d+|CONSOLE \w+)\r?$", data)
    check(proof == [b"PATTERN 0", b"KEY 97", b"PATTERN 1", b"KEY 122",
                    b"PATTERN 2", b"KEY 13", b"PATTERN 3", b"CONSOLE PASS"], "wrong guest acknowledgement")
    result["console"] = dict(frames=frames, input="synthetic AppKit to UEFI ConIn", keys=[97,122,13],
                             scanout="GOP RAMFB", hardware_3d=False)
    return result


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--bridgevm", type=Path, help="trusted local checkout of " + REV)
    cli.add_argument("--qemu", action="store_true", help="include Homebrew QEMU/HVF")
    cli.add_argument("--tpms", type=Path, help="opt-in local libtpms.0.dylib for two disposable boots")
    cli.add_argument("--tpms-sha256", help="expected content digest of that exact libtpms build")
    cli.add_argument("--console", action="store_true", help="test AppKit, RAMFB and USB on the disposable board")
    cli.add_argument("--physical-keys", action="store_true", help="test a patched copy with USB key holds")
    args = cli.parse_args()
    if args.physical_keys and not args.console:
        cli.error("--physical-keys requires --console")
    if args.console and (not args.bridgevm or args.qemu or args.tpms):
        cli.error("--console is a standalone interactive check; use only with --bridgevm")
    if bool(args.tpms) != bool(args.tpms_sha256) or (args.tpms and not args.bridgevm):
        cli.error("--tpms requires --tpms-sha256 and --bridgevm")
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        cli.error("A native Apple Silicon host with Hypervisor.framework GIC is required")
    os.umask(0o077)
    TARGET.mkdir(exist_ok=True)
    scratch = Path(tempfile.mkdtemp(prefix="board-", dir=TARGET))
    out = scratch / "cw-hvf"
    run("xcrun", "clang", "-target", "arm64-apple-macos15.0", "-std=c17", "-O2",
        "-Wall", "-Wextra", "-Werror", "native/hvf/Session.c", "native/hvf/Probe.c", "native/hvf/Guest.S",
        "-framework", "Hypervisor", "-o", out)
    sign(out)
    report = {"hvf": json.loads(run(out)), "boards": {}}
    if args.bridgevm or args.qemu:
        flags = ["-DCW_DISPOSABLE_VARS"] if args.tpms else []
        if args.console:
            flags.append("-DCW_CONSOLE_TEST")
        run("xcrun", "clang", "-target", "aarch64-windows-msvc", "-ffreestanding", *flags,
            "-fno-stack-protector", "-Wall", "-Wextra", "-Werror", "-Oz",
            "-c", ROOT / "tests/hvf/Boot.c", "-o", "boot.obj", cwd=scratch)
        run("lld-link", "/subsystem:efi_application", "/base:0", "/entry:efi_main",
            "/nodefaultlib", "/machine:arm64", "/timestamp:0", "/out:boot.efi", "boot.obj",
            cwd=scratch)
        media = scratch / "test.raw"
        media.write_bytes(disk((scratch / "boot.efi").read_bytes()))
        media.chmod(0o400)
        env = {"PATH": "/usr/bin:/bin", "TMPDIR": str(scratch)}
        qroot = Path("/opt/homebrew/share/qemu")
        template = qroot / "edk2-arm-vars.fd"
        nvram = scratch / "vars.fd"
        shutil.copyfile(template, nvram)
        report["template_sha256"] = digest(nvram)
        if args.bridgevm:
            exe, firmware = engine(args.bridgevm.resolve(strict=True), scratch, args.physical_keys)
            config = {"AARCH64_UEFI_CODE": firmware, "AARCH64_UEFI_VARS": nvram,
                      "NVME_DISK": media, "RAM_MIB": 512, "SMP_CPUS": 2, "RAMFB": 1,
                      "BOOT_PROBE_SERIAL_OUT": scratch / "bridge.serial",
                      "BOOT_PROBE_WATCHDOG_MS": 20000, "EXIT_ON_RESET": 1}
            if args.console:
                report["boards"]["bridge"] = console_board(exe, config, env, scratch, args.physical_keys)
            elif args.tpms:
                report["boards"].update(stateful_board(exe, config, env, scratch, template,
                                                        args.tpms, args.tpms_sha256))
            else:
                settings = env | {"BRIDGEVM_" + k: str(v) for k, v in config.items()}
                report["boards"]["bridge"] = test_board("bridge", [exe], settings, scratch, {
                    "revision": REV, "bootrom": CODE_SHA, "binary": digest(exe)})
        if args.qemu:
            exe = "/opt/homebrew/bin/qemu-system-aarch64"
            code = qroot / "edk2-aarch64-code.fd"
            version = run(exe, "--version").splitlines()[0]
            report["boards"]["qemu"] = test_board("qemu", [
                exe, "-machine", "virt,gic-version=3", "-accel", "hvf", "-cpu", "host",
                "-smp", "2", "-m", "512", "-nodefaults", "-no-user-config", "-display", "none",
                "-nic", "none", "-serial", "file:qemu.serial", "-no-reboot",
                "-drive", f"if=pflash,format=raw,file={code},readonly=on",
                "-drive", "if=pflash,format=raw,file=vars.fd,snapshot=on",
                "-drive", "if=none,id=disk,file=test.raw,format=raw,readonly=on",
                "-device", "nvme,drive=disk,serial=CWHVFTEST", "-device", "ramfb"],
                env, scratch, {"version": version, "bootrom": digest(code)})
        check(digest(nvram) == report["template_sha256"], "variables were persisted")
        nvram.unlink()
        media.unlink()
    (scratch / "receipt.json").write_text(json.dumps(report, indent=2) + "\n")
    print(scratch / "receipt.json")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        raise SystemExit(str(error))
