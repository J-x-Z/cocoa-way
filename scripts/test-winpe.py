#!/usr/bin/env python3
"""Boot one read-only ARM64 WinPE installer, capture its RAMFB, power down. No install."""
import argparse
import json
import os
from pathlib import Path
import runpy
import shutil
import stat
import subprocess
import tempfile
import time

hv = runpy.run_path(str(Path(__file__).with_name("test-hvf.py")))
ROOT, TARGET = hv["ROOT"], hv["TARGET"]
digest, run, check = hv["digest"], hv["run"], hv["check"]


def external(path):
    return (path.resolve(strict=True) == path and path.is_relative_to(TARGET) and
            path.stat().st_dev == TARGET.stat().st_dev != Path("/").stat().st_dev)


def capture(reader, lab, samples, start):
    if not (lab / "display.fb").exists():
        return
    frame = subprocess.run([reader], cwd=lab, timeout=10, stdout=subprocess.PIPE)
    if frame.returncode == 3:
        return
    frame.check_returncode()
    seq, width, height = map(int, frame.stdout.split())
    if samples and samples[-1]["sequence"] == seq:
        return
    image = lab / f"frame-{seq}.png"
    samples.append(dict(sequence=seq, width=width, height=height, sha256=digest(image),
                        elapsed=round(time.monotonic() - start, 3)))
    print(image, flush=True)


def supervise(helper, lab, env, reader, seconds, report):
    start = time.monotonic()
    samples = report["frames"]
    with (lab / "engine.log").open("xb") as log, subprocess.Popen(
            [helper], cwd=lab, env=env, stdin=subprocess.DEVNULL,
            stdout=log, stderr=subprocess.STDOUT) as vm:
        try:
            while vm.poll() is None:
                remaining = start + seconds - time.monotonic()
                if remaining <= 0:
                    break
                try:
                    vm.wait(timeout=min(remaining, 6 if len(samples) < 8 else 15))
                except subprocess.TimeoutExpired:
                    capture(reader, lab, samples, start)
                check(log.tell() <= 32 << 20, "engine log exceeded limit")
        finally:
            if vm.poll() is None:
                with (lab / "input.ctl").open("ab") as control:
                    control.write(b"POWERBUTTON\n")
                for stop in (vm.terminate, vm.kill):
                    try:
                        vm.wait(timeout=7)
                        break
                    except subprocess.TimeoutExpired:
                        stop()
            vm.wait(timeout=4)
    if (lab / "display.fb").is_file():
        capture(reader, lab, samples, start)
    report.update(exit=vm.returncode, elapsed=round(time.monotonic() - start,3),
                  power_off=b"stop: PSCI 0x84000008 (system off)" in (lab / "engine.log").read_bytes())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bridgevm", type=Path, required=True)
    parser.add_argument("--tpms", type=Path, required=True)
    parser.add_argument("--tpms-sha256", required=True)
    parser.add_argument("--installer", type=Path, required=True)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--tools-sha256", help="attach the fixed offline QA media read-only in slot 2")
    parser.add_argument("--tools-kind", choices=("gfx", "npt2"),
                        help="fixed tool image (default: npt2; gfx for the previous image)")
    parser.add_argument("--seconds", type=int, default=180)
    args = parser.parse_args()
    if args.tools_kind and not args.tools_sha256:
        parser.error("--tools-kind requires --tools-sha256")
    os.umask(0o077)
    check(30 <= args.seconds <= 600, "time limit must be between 30 and 600 seconds")
    media = args.installer.absolute()
    check(external(media) and stat.S_ISREG(media.lstat().st_mode) and
          media.lstat().st_nlink == 1 and 256 << 20 <= media.stat().st_size <= 32 << 30,
          "expected an external installer disk")
    check(external(args.tpms.absolute()) and args.tpms.is_file() and args.tpms.stat().st_size < 16 << 20,
          "expected local libtpms 0.10")
    check(shutil.disk_usage(TARGET).free > 12 << 30, "external volume low on space")
    lab = Path(tempfile.mkdtemp(dir=TARGET, prefix="winpe-"))
    print(lab, flush=True)
    stat0 = media.stat()
    tools = TARGET / ("winpe-tools-" + (args.tools_kind or "npt2")) / "tools.raw" if args.tools_sha256 else None
    if tools:
        check(external(tools) and stat.S_ISREG(tools.lstat().st_mode)
              and tools.stat().st_nlink == 1 and tools.stat().st_dev == stat0.st_dev
              and not os.path.samefile(media, tools) and tools.stat().st_uid == os.geteuid()
              and not tools.stat().st_mode & 0o022 and 1 << 20 <= tools.stat().st_size <= 64 << 20,
              "expected the private FAT QA disk")
        tools0 = tools.stat()
        check(digest(tools) == args.tools_sha256, "unexpected QA disk hash")
    check(digest(media) == args.sha256, "unexpected installation media hash")
    exe, firmware = hv["engine"](args.bridgevm.resolve(strict=True), lab)
    reader = lab / "read-frame"
    run("xcrun", "swiftc", "-parse-as-library", "-swift-version", "5", "-warnings-as-errors",
        "-module-cache-path", TARGET / "worker-qa/modules", "-O",
        "native/hvf/console/BridgeSurface.swift", "tests/hvf/windows/Frame.swift",
        "-o", reader, seconds=120, env=dict(os.environ, TMPDIR=str(lab)))
    helper = lab / "Contents/Resources/bridge-hvf"
    tpm = lab / "Contents/Frameworks/libtpms.0.dylib"
    helper.parent.mkdir(parents=True)
    tpm.parent.mkdir()
    exe.rename(helper)
    shutil.copyfile(args.tpms, tpm)
    check(digest(tpm) == args.tpms_sha256, "TPM build mismatch")
    run("codesign", "--verify", "--strict", helper)
    report = dict(bridgevm=hv["REV"], engine=digest(helper), tpm=digest(tpm),
                  firmware=digest(firmware), installer=args.sha256, frames=[],
                  installed=False, network=False, hardware_3d=False)
    control = lab / "input.ctl"
    control.touch(mode=0o600, exist_ok=False)
    marker = dict(kind="winpe-readonly-v1", supervisor_pid=os.getpid(),
                  input_ino=control.stat().st_ino)
    if tools:
        report["tools_disk"] = marker["tools_disk"] = args.tools_sha256
    with (lab / "probe.json").open("x") as output:
        json.dump(marker, output)
    with tempfile.TemporaryDirectory(dir=lab) as private:
        temp = Path(private)
        (temp / "tpm").mkdir()
        shutil.copyfile("/opt/homebrew/share/qemu/edk2-arm-vars.fd", temp / "vars.fd")
        if not tools:
            with (temp / "empty.raw").open("xb") as blank:
                blank.truncate(64 << 30)
        config = dict(AARCH64_UEFI_CODE=firmware, AARCH64_UEFI_VARS=temp / "vars.fd",
                      AARCH64_UEFI_VARS_WRITABLE=1, SMP_CPUS=4, RAM_MIB=4096,
                      NVME_DISK=media, NVME_DISK_WRITABLE=0, NVME_DISK2=tools or temp / "empty.raw",
                      NVME_DISK2_WRITABLE=0, RAMFB=1, GUEST_RESOLUTION="1280x800",
                      TPM_STATE_DIR=temp / "tpm", DISPLAY_EXPORT_FB=lab / "display.fb",
                      RAMFB_DISPLAY_EXPORT_MS=100, INPUT_CONTROL=lab / "input.ctl", EXIT_ON_RESET=1,
                      BOOT_PROBE_WATCHDOG_MS=(args.seconds+25)*1000, BOOT_PROBE_SERIAL_OUT=lab / "serial.log")
        env = {"PATH":"/usr/bin:/bin", "TMPDIR":private}
        env.update({"BRIDGEVM_"+k:str(v) for k,v in config.items()})
        check(os.path.samestat(media.stat(), stat0) and media.stat().st_ctime_ns == stat0.st_ctime_ns,
              "installer changed before boot")
        if tools:
            check(os.path.samestat(tools.stat(), tools0) and tools.stat().st_ctime_ns == tools0.st_ctime_ns,
                  "QA disk changed before boot")
        supervise(helper, lab, env, reader, args.seconds, report)
        if tools:
            report["tools_unchanged"] = (os.path.samestat(tools.stat(), tools0)
                                         and tools.stat().st_ctime_ns == tools0.st_ctime_ns
                                         and digest(tools) == args.tools_sha256)
    report["installer_unchanged"] = (media.stat().st_ctime_ns == stat0.st_ctime_ns and
                                     os.path.samestat(media.stat(), stat0))
    (lab / "receipt.json").write_text(json.dumps(report,indent=2)+"\n")
    print(lab / "receipt.json")
    check(report.get("tools_unchanged", True) and report["installer_unchanged"] and report["frames"] and report["exit"] == 0
          and report["power_off"],
          "missing scanout or clean power off; inspect receipt and engine.log")


if __name__ == "__main__":
    main()
