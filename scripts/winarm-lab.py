#!/usr/bin/env python3
"""Offline Windows ARM64 lab. Guest input requires an explicit local console."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests/hvf/windows"))
import winarm_lab as lab


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    commands = parser.add_subparsers(dest="action", required=True)
    for action, help_text in (
        ("check", "read-only preflight of the pinned runtime, firmware and installer"),
        ("init", "create a NEW private 64 GiB sparse lab; never start the helper"),
        ("deploy", "apply the offline ARM64 image on a NEW optimized board only; no OOBE or input"),
        ("status", "compare offline storage with the last receipt; no helper"),
        ("results", "extract the fixed set of logs from a stopped, recorded Coast run"),
        ("preview", "verify the last saved frame in an offscreen AppKit view; no VM or input"),
        ("installer", "read-only installer and writable system disk; retry before partitioning"),
        ("system", "boot the same system disk, optionally with pinned Coast test media"),
    ):
        cmd = commands.add_parser(action, help=help_text, allow_abbrev=False)
        if action != "check":
            cmd.add_argument("--lab", type=Path, required=True, help="absolute target/winarm-NAME")
        if action == "results":
            cmd.add_argument("--run", type=int, required=True)
        if action in ("check", "init"):
            cmd.add_argument("--bundle", type=Path, required=True, help="absolute prebuilt Contents directory")
        if action in ("check", "installer"):
            cmd.add_argument("--installer", type=Path, required=True, help="absolute pinned target/ms-win11-setup.raw")
        if action == "system":
            cmd.add_argument("--coast", action="store_true",
                             help="also attach tested ARM64 and x64 workloads as NSID 2 without writeback")
            cmd.add_argument("--qa", action="store_true",
                             help="fixed local test fixtures only; requires --console on a fresh offline deployment")
            cmd.add_argument("--record", action="store_true",
                             help="new disposable Coast results disk; requires --qa instead of --coast")
            cmd.add_argument("--input-bundle", type=Path,
                             help="QA only: pinned experimental Contents runtime, leaving board pins intact")
            cmd.add_argument("--fd-input", action="store_true",
                             help="QA only: anonymous HID socket instead of file; requires --input-bundle")
            cmd.add_argument("--metal", type=int, choices=(1, 2), help="QA only: Metal presentation queue depth")
            cmd.add_argument("--notify", action="store_true", help="wake the viewer after a RAMFB publish")
            cmd.add_argument("--performance", action="store_true", help="also run two 1800-frame WARP trials on --record")
            cmd.add_argument("--drivercheck", action="store_true",
                             help="include offline driver catalog checks on --record; manual DRVCHK.CMD, no install")
        if action in ("installer", "system"):
            mode = cmd.add_mutually_exclusive_group()
            mode.add_argument("--seconds", type=int, help="headless, 30..600 (default 90); not guest shutdown")
            mode.add_argument("--console", action="store_true",
                              help="local keyboard and mouse; no timeout. Shut down inside Windows.")
    args = parser.parse_args(argv)
    if getattr(args, "qa", False) and (not args.console or not sys.stdin.isatty()):
        parser.error("--qa requires a local terminal and --console")
    os.umask(0o077)
    try:
        if args.action == "check":
            volume = lab.external_volume()
            result = dict(lab.preflight(args.bundle), volume=volume)
            result["installer"] = lab.installer_identity(args.installer)
        elif args.action == "init":
            result = lab.create(args.lab, args.bundle)
        elif args.action == "deploy":
            result = lab.boot(args.lab, "installer", None, 2700, deploy=True)
        elif args.action == "status":
            result = lab.status(args.lab)
        elif args.action == "results":
            from toolmedia.record import results
            result = results(args.lab, args.run)
        elif args.action == "preview":
            result = lab.preview(args.lab)
        elif args.console:
            with lab.console_tool() as tool:
                result = lab.boot(args.lab, args.action, getattr(args, "installer", None), None,
                                  console=tool, coast=getattr(args, "coast", False), qa=getattr(args, "qa", False),
                                  record=getattr(args, "record", False), input_bundle=getattr(args, "input_bundle", None),
                                  fd_input=getattr(args, "fd_input", False), metal=getattr(args, "metal", None) or 0,
                                  notify=getattr(args, "notify", False),
                                  performance=getattr(args, "performance", False),
                                  check_drivers=getattr(args, "drivercheck", False))
        elif any(getattr(args, name, None) for name in
                 ("qa", "input_bundle", "fd_input", "notify", "metal", "drivercheck", "performance")):
            parser.error("interactive experiments require --qa --console")
        elif getattr(args, "record", False):
            parser.error("--record requires --qa --console")
        else:
            result = lab.boot(args.lab, args.action, getattr(args, "installer", None),
                              90 if args.seconds is None else args.seconds, coast=getattr(args, "coast", False))
        print(json.dumps(result, indent=2))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
