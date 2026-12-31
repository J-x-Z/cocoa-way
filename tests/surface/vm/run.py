#!/usr/bin/env python3
"""Diskless Surface VM. Only the invocation with all three paths and no mode boots."""
import argparse
import hashlib
from itertools import chain
import os
from pathlib import Path
import runpy
import signal
import stat
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
TERMINAL = runpy.run_path(str(HERE / "terminal_pairs.py"))
PAIRS = TERMINAL["PAIRS"]
OUT = ROOT / "target/surface-vm-qa"
sys.dont_write_bytecode = True
TOOLS = runpy.run_path(str(ROOT / "scripts/test-guest-tools.py"))


def environment():
    if OUT.resolve() != OUT:
        raise ValueError("refusing redirected output directory")
    for name in ("tmp", "home", "cache", "modules"):
        (OUT / name).mkdir(parents=True, exist_ok=True)
    return dict(os.environ, HOME=str(OUT / "home"), CFFIXED_USER_HOME=str(OUT / "home"),
                TMPDIR=str(OUT / "tmp"), GOTMPDIR=str(OUT / "tmp"), GOCACHE=str(OUT / "cache"),
                XDG_CACHE_HOME=str(OUT / "cache"), CLANG_MODULE_CACHE_PATH=str(OUT / "modules"),
                GOENV="off", GOWORK="off", GOFLAGS="", GOTOOLCHAIN="local", GOPROXY="off",
                GOSUMDB="off", GOOS="linux", GOARCH="arm64", CGO_ENABLED="0")


def build(run, env, smoke):
    def invoke(*args):
        subprocess.run(args, check=True, cwd=run, env=env, stdin=subprocess.DEVNULL)

    invoke("go", "build", "-p", "2", "-trimpath", "-buildvcs=false", "-o", run / "init",
           HERE / "init_linux_arm64.go")
    swift = ["xcrun", "--no-cache", "swiftc", "-target", "arm64-apple-macos13.0",
             "-module-cache-path", OUT / "modules", "-swift-version", "5",
             "-parse-as-library", "-warnings-as-errors", "-O", "-D", "SURFACE_KIT", "-D", "SURFACE_FIXTURE",
             ROOT / "native/guest/GuestChannel.swift", ROOT / "native/guest/SurfacePorts.swift",
             ROOT / "native/guest/GuestCatalog.swift", ROOT / "native/guest/GuestPort.swift",
             ROOT / "native/guest/SurfaceHost.swift", ROOT / "native/guest/SurfaceOffer.swift",
             HERE / "Channels.swift"]
    probe = run / "surface-vm"
    machines = ROOT / "native/machines"
    invoke(*swift, HERE / "Probe.swift", machines / "BundleFiles.swift",
           machines / "LinuxTranslation.swift", "-o", probe)
    invoke("codesign", "--force", "--sign", "-", "--timestamp=none",
           "--entitlements", ROOT / "native/machines/entitlements.plist", probe)
    invoke("codesign", "--verify", "--strict", probe)
    if smoke:
        unit = run / "smoke"
        invoke(*swift, HERE / "Smoke.swift", "-o", unit)
        supervise([unit, "--test"], run, env, timeout=10)


def supervise(command, run, env, timeout=120, *, stdin=subprocess.DEVNULL):
    # The probe and its host share a private group. Always reap it,
    # including when VZ crashes first or a host is blocked forever on a stream.
    waiting = False
    interrupted = None

    def stop(signum, frame):
        nonlocal interrupted
        interrupted = signum
        if waiting:
            if signum == signal.SIGALRM:
                raise TimeoutError(f"watchdog expired after {timeout}s")
            raise InterruptedError(f"received signal {signum}")

    signals = (signal.SIGINT, signal.SIGTERM, signal.SIGHUP, signal.SIGALRM)
    previous = {sig: signal.signal(sig, stop) for sig in signals}
    try:
        with (run / "console.log").open("ab") as log:
            child = subprocess.Popen(command, cwd=run, env=env, start_new_session=True,
                                     stdin=stdin, stderr=log)
            try:
                waiting = True
                if interrupted is not None:
                    raise InterruptedError(f"received signal {interrupted}")
                signal.setitimer(signal.ITIMER_REAL, timeout)
                if child.wait():
                    raise subprocess.CalledProcessError(child.returncode, command)
            finally:
                waiting = False
                signal.setitimer(signal.ITIMER_REAL, 0)
                try:
                    os.killpg(child.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                except PermissionError as error:
                    # Don't mask the VM exit code or watchdog error during reap.
                    if child.poll() in (None, 0):
                        raise
                    print(f"surface VM: group cleanup failed: {error}", file=sys.stderr)
                child.wait()
    finally:
        for sig, handler in previous.items():
            signal.signal(sig, handler)


def guest_console(run, comparison=None):
    with (run / "console.log").open(errors="replace") as log:
        rows = [line.rstrip("\n") for line in log if line.startswith(("CW_PTY_", "CW_SHM_STAGE"))]
    TERMINAL["guest_stages"](rows, comparison)
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--build-only", action="store_true", help="compile and sign; never boot")
    modes.add_argument("--smoke", action="store_true", help="build and test local FDs and results; never boot")
    parser.add_argument("--kernel", type=Path, help="pinned Arch Image, or pinned Debian Image for --viewer-audio")
    parser.add_argument("--host", type=Path, help="trusted executable Darwin arm64 host")
    parser.add_argument("--guest", type=Path, help="static Linux aarch64 guest")
    parser.add_argument("--waypipe-host", type=Path, help="trusted macOS reference client")
    parser.add_argument("--waypipe-guest", type=Path, help="matching static Linux reference server")
    parser.add_argument("--reference-first", action="store_true")
    parser.add_argument("--abba", action="store_true", help="reuse the same kernel, probe and initrd for four ordered boots")
    parser.add_argument("--pointer-client", type=Path, help="four-port cursor feedback test client")
    parser.add_argument("--terminal-pair", choices=PAIRS,
                        help="terminal ABBA pair; only fused-profile collects guest SHM stage timings")
    parser.add_argument("--terminal-relay", type=Path, help="guest terminal Waypipe relay test binary")
    parser.add_argument("--vsock-modules", type=Path, help="directory of pinned Arch vmw_vsock modules")
    parser.add_argument("--gtk", action="store_true", help="include the pinned Debian GTK3 widget factory")
    parser.add_argument("--qt", choices=("1", "1.5", "2"), help="Qt Quick fixture at the specified output scale")
    parser.add_argument("--firefox", action="store_true", help="offline Firefox ESR fixture with an ephemeral guest profile")
    parser.add_argument("--viewer-resources", action="store_true", help="sample Firefox key and quiet intervals")
    parser.add_argument("--viewer", action="store_true", help="use guest VirtIO discovery for GTK, Qt or Firefox")
    parser.add_argument("--viewer-on-demand", action="store_true", help="use the drawable worker or compare it with --firefox --abba")
    parser.add_argument("--viewer-catalog", type=Path, help="run the Linux arm64 read-only Guest Tools agent alongside GTK")
    parser.add_argument("--viewer-pointer", action="store_true", help="have the GUI guest request cursor feedback")
    parser.add_argument("--viewer-text", action="store_true", help="exchange only private test strings with two GTK windows")
    parser.add_argument("--viewer-png", action="store_true", help="exchange two synthetic private PNGs between GTK and AppKit")
    parser.add_argument("--viewer-audio", action="store_true", help="play silent ALSA samples on a playback-only VirtIO device")
    parser.add_argument("--viewer-recover", action="store_true", help="interrupt GTK, rearm once and repeat in the same VM")
    parser.add_argument("--viewer-manual", action="store_true", help="decline one Linux app, rearm, then grant the next offer")
    parser.add_argument("--viewer-menu", action="store_true", help="exercise a real GTK3 context menu and repaint")
    parser.add_argument("--viewer-tree", action="store_true", help="exercise a GTK3 root and synchronized SHM child")
    parser.add_argument("--terminal", action="store_true", help="Debian terminal and a fixed PTY test")
    parser.add_argument("--diff-replay", action="store_true", help="private PTY replay via test-wayland-bridge.py")
    parser.add_argument("--preview", action="store_true", help="opt in to a passive AppKit display")
    parser.add_argument("--paced", action="store_true", help="match PTY preview key intervals without AppKit")
    parser.add_argument("--preview-drawables", type=int, choices=(2, 3))
    parser.add_argument("--weston", action="store_true", help="include the pinned Debian SHM client")
    parser.add_argument("--rosetta-modules", type=Path, help="ARM64 kernel modules for the translated amd64 client")
    parser.add_argument("--two-windows", action="store_true", help="use the two-window GTK3 keyboard and close fixture")
    parser.add_argument("--firefox-regions", action="store_true", help="compare --rect-diff and --regions on the worker")
    args = parser.parse_args()
    if args.firefox_regions:
        if args.preview_drawables == 3:
            parser.error("--firefox-regions fixes the drawable limit at two")
        args.viewer_resources = args.viewer_on_demand = True
        args.preview_drawables = 2
    if args.viewer_resources and not (args.firefox and args.abba and args.viewer):
        parser.error("--viewer-resources requires --firefox --abba --viewer")
    if args.two_windows and not args.viewer:
        parser.error("--two-windows requires --gtk --viewer")
    if (args.viewer_pointer or args.viewer_on_demand) and not args.viewer:
        parser.error("--viewer-pointer and --viewer-on-demand require --viewer")
    if args.viewer_text and args.viewer_png:
        parser.error("choose only one clipboard fixture")
    if args.viewer_audio and not (args.viewer_pointer and args.two_windows and args.gtk):
        parser.error("--viewer-audio requires --gtk --two-windows --viewer-pointer")
    if args.viewer_recover and not (args.viewer_pointer and args.two_windows and args.gtk):
        parser.error("--viewer-recover requires --gtk --two-windows --viewer-pointer")
    if args.viewer_manual and (args.viewer_recover or args.abba or not args.viewer_pointer
                               or not (args.firefox or (args.gtk and args.two_windows))):
        parser.error("--viewer-manual requires --viewer-pointer with --firefox or --gtk --two-windows; no --viewer-recover/--abba")
    if (args.viewer_text or args.viewer_png) and not (args.viewer_pointer and args.two_windows):
        parser.error("--viewer-text or --viewer-png requires --two-windows --viewer-pointer")
    if args.viewer_menu and (not args.viewer_pointer or args.two_windows):
        parser.error("--viewer-menu requires --viewer-pointer without --two-windows")
    if args.viewer_tree and (not args.viewer_pointer or args.two_windows or args.viewer_menu):
        parser.error("--viewer-tree requires --viewer-pointer without --viewer-menu or --two-windows")
    boot = not (args.build_only or args.smoke)
    if args.viewer_catalog:
        if not (boot and args.gtk and args.viewer and args.viewer_pointer):
            parser.error("--viewer-catalog requires a GTK boot with --viewer --viewer-pointer")
        if not args.viewer_catalog.is_file() or not 0 < args.viewer_catalog.stat().st_size <= 32 << 20:
            parser.error("--viewer-catalog expects the Linux agent (up to 32 MiB)")
    compare = args.waypipe_host or args.waypipe_guest
    if args.diff_replay:
        probe = ROOT / "target/lite-provider-next"
        if (not args.terminal or not boot or args.abba or compare or args.reference_first
                or args.host != probe / "release/examples/terminal"
                or args.guest != probe / "aarch64-unknown-linux-musl/release/cocoa-way-bridge"
                or any(p.resolve() != p for p in (args.host, args.guest))):
            parser.error("--diff-replay requires the single native terminal test fixture")
        # Only the outer test script supplies an empty, already unlinked file.
        fd = os.fstat(0)
        if (not stat.S_ISREG(fd.st_mode) or fd.st_nlink or fd.st_size or fd.st_mode & 0o077
                or os.lseek(0, 0, os.SEEK_CUR) != 0
                or fd.st_uid != os.geteuid() or fd.st_dev != (ROOT / "target").stat().st_dev):
            parser.error("missing private replay descriptor")
    if args.qt and (not args.viewer_pointer or args.gtk or args.two_windows or args.viewer_menu or args.viewer_tree):
        parser.error("--qt requires --viewer --viewer-pointer without GTK fixtures")
    if args.firefox and (not args.viewer_pointer or args.gtk or args.qt or args.two_windows or args.viewer_menu or args.viewer_tree):
        parser.error("--firefox requires --viewer --viewer-pointer without GTK or Qt fixtures")
    if args.viewer and not ((args.gtk or args.qt or args.firefox) and args.kernel and args.kernel.is_file() and sys.platform == "darwin"):
        parser.error("--viewer requires --gtk, --qt SCALE or --firefox and --kernel FILE on macOS")
    if args.rosetta_modules and not args.weston:
        parser.error("Linux translation requires the Weston fixture")
    if args.abba and (not (compare or args.terminal or args.firefox) or args.reference_first):
        parser.error("ABBA requires Firefox, the terminal or both reference binaries; it controls their order")
    if args.preview and not (args.weston or (args.terminal and args.abba
                                             and not TERMINAL["repaint"](args.terminal_pair))):
        parser.error("preview requires Weston or terminal ABBA without repaint")
    if args.preview_drawables and not (args.preview or (args.firefox and args.abba and args.viewer_on_demand)):
        parser.error("--preview-drawables requires --preview or --firefox --abba --viewer-on-demand")
    if args.paced and (args.preview or not (args.terminal and args.abba)):
        parser.error("--paced is a raster-only --terminal --abba control")
    if args.terminal_pair and not (args.terminal and args.abba):
        parser.error("--terminal-pair requires --terminal --abba")
    pair = PAIRS[args.terminal_pair or "rows"]
    if ("vsock-fused" in pair) != bool(args.vsock_modules):
        parser.error("use --vsock-modules DIR with vsock or vsock-repaint only")
    tty_reference = pair[0] == "waypipe"
    if tty_reference != bool(args.terminal_relay) or (args.terminal and bool(compare) != tty_reference):
        parser.error("only the terminal waypipe pair requires a relay and both Waypipe binaries")
    if (args.gtk or args.qt or args.firefox) and (not boot or args.terminal or args.weston or args.pointer_client or compare):
        parser.error("The GUI fixture requires a dedicated native boot")
    if args.terminal and (not boot or args.weston or args.pointer_client):
        parser.error("the terminal requires a dedicated native boot")
    if args.pointer_client and (not boot or args.weston or compare):
        parser.error("the pointer client needs a dedicated four-port boot")
    if args.pointer_client and (not args.pointer_client.is_file() or not 0 < args.pointer_client.stat().st_size <= 16 << 20):
        parser.error("pointer client must be a regular file up to 16 MiB")
    if args.weston and (not boot or compare):
        parser.error("the real client fixture requires a dedicated native boot")
    if compare and not (boot and args.waypipe_host and args.waypipe_guest):
        parser.error("Waypipe comparison requires a boot and both reference executables")
    if boot and not (args.kernel and args.host and args.guest):
        parser.error("use --build-only, --smoke, or provide --kernel, --host and --guest")
    sound = runpy.run_path(str(HERE / "sound.py")) if args.viewer_audio else None
    if args.kernel:
        kernel = args.kernel.resolve(strict=True)
        if (not kernel.is_file() or kernel.stat().st_size > 128 << 20 or
                hashlib.sha256(kernel.read_bytes()).hexdigest() != (sound or TOOLS)["KERNEL"]):
            parser.error("not the pinned Debian audio kernel" if sound else "not the pinned Arch kernel")
    if args.host:
        host = args.host.resolve(strict=True)
        if not host.is_file() or not os.access(host, os.X_OK):
            parser.error("host must be an executable file")
    if args.guest:
        guest = args.guest.resolve(strict=True)
        if not guest.is_file() or not 0 < guest.stat().st_size <= 128 << 20:
            parser.error("guest must be a regular file up to 128 MiB")
    env = environment()
    env.pop("CW_VIEWER_GTK", None)
    env.pop("CW_VIEWER_PAIR", None)
    env.pop("CW_VIEWER_MENU", None)
    env.pop("CW_VIEWER_TREE", None)
    env.pop("CW_VIEWER_QT", None)
    env.pop("CW_VIEWER_FIREFOX", None)
    env.pop("CW_FIREFOX_SLOTS", None)
    env.pop("CW_FIREFOX_COST", None)
    env.pop("CW_FF_REGIONS", None)
    if args.viewer_resources:
        env["CW_FIREFOX_COST"] = "1"
    env.pop("CW_VIEWER_DEMAND", None)
    if args.viewer_on_demand:
        env["CW_VIEWER_DEMAND"] = "1"
    env.pop("CW_VIEWER_PNG", None)
    env.pop("CW_VIEWER_AUDIO", None)
    env.pop("CW_VIEWER_RECOVER", None)
    env.pop("CW_VIEWER_MANUAL", None)
    env.pop("CW_VIEWER_CATALOG", None)
    if args.viewer_manual:
        env["CW_VIEWER_MANUAL"] = "1"
    if args.viewer_recover or args.viewer_manual:
        env["CW_VIEWER_RECOVER"] = "1"
    env.pop("CW_TERMINAL_MODE", None)
    env.pop("CW_TERMINAL_TYPING", None)
    env.pop("CW_TERMINAL_PACED", None)
    if args.paced:
        env["CW_TERMINAL_PACED"] = "1"
    env.pop("CW_TERMINAL_DIFF_REPLAY", None)
    env.pop("CW_SURFACE_PREVIEW", None)
    env.pop("CW_SURFACE_PREVIEW_SLOTS", None)
    if args.preview:
        env["CW_SURFACE_PREVIEW"] = "1"
        env["CW_SURFACE_PREVIEW_SLOTS"] = str(args.preview_drawables or 3)
    env.pop("CW_WAYPIPE_REFERENCE", None)
    env.pop("CW_WAYPIPE_REFERENCE_FIRST", None)
    if args.reference_first:
        if not compare:
            parser.error("reference-first requires both Waypipe binaries")
        env["CW_WAYPIPE_REFERENCE_FIRST"] = "1"
    if compare:
        for path in (args.waypipe_host, args.waypipe_guest, *([args.terminal_relay] if tty_reference else [])):
            if not path.is_file() or not 0 < path.stat().st_size <= 128 << 20:
                parser.error("expected regular Waypipe reference binaries")
        if not tty_reference:
            env["CW_WAYPIPE_REFERENCE"] = str(args.waypipe_host.resolve(strict=True))
    run = Path(tempfile.mkdtemp(dir=OUT, prefix="run-"))
    print(f"Surface VM artifacts: {run}", file=sys.stderr, flush=True)
    build(run, env, args.smoke)
    if args.guest:
        initrd = run / "guest.cpio.gz"
        files = ()
        if args.gtk or args.qt or args.firefox:
            fixture = "firefox.py" if args.firefox else "qt.py" if args.qt else "gtk.py"
            gui = runpy.run_path(str(HERE / fixture))
            files = list(gui["files"]())
            if args.viewer_catalog:
                env["CW_VIEWER_CATALOG"] = "1"
                files.append(("guest-tools", stat.S_IFREG | 0o755, args.viewer_catalog.read_bytes()))
            if args.firefox:
                env["CW_VIEWER_FIREFOX"] = "1"
                gui["ENV"].update(HOME="/tmp/home", XDG_RUNTIME_DIR="/tmp/runtime")
                files.append(("viewer-firefox", stat.S_IFREG | 0o444, (HERE / "firefox-user.js").read_bytes()))
                files.append(("firefox.html", stat.S_IFREG | 0o444, (HERE / "firefox.html").read_bytes()))
            if sound:
                env["CW_VIEWER_AUDIO"] = "1"
                files.extend(sound["fixture"](gui["TERMINAL"]))
            if args.qt:
                env["CW_VIEWER_QT"] = args.qt
                files.append(("viewer-qt", stat.S_IFREG | 0o444, args.qt.encode("ascii")))
            if args.two_windows or args.viewer_menu or args.viewer_tree:
                build_app = runpy.run_path(str(HERE / "gtk_windows.py"))["build"]
                app = build_app(run, {name: data for name, _, data in files if name.startswith("lib/")},
                                menu=args.viewer_menu, tree=args.viewer_tree, audio=bool(sound))
                files = [item for item in files if item[0] != "gtk-app"]
                files.append(("gtk-app", stat.S_IFREG | 0o755, app))
                if args.viewer_tree:
                    env["CW_VIEWER_TREE"] = "1"
                    files.append(("viewer-tree", stat.S_IFREG | 0o444, b"1"))
                elif args.viewer_menu:
                    env["CW_VIEWER_MENU"] = "1"
                    files.append(("viewer-menu", stat.S_IFREG | 0o444, b"1"))
                else:
                    env["CW_VIEWER_PAIR"] = "1"
            env_block = "\n".join(f"{k}={v}" for k, v in sorted(gui["ENV"].items()))
            if sound:
                env_block += "\nALSA_CONFIG_PATH=/alsa.conf"
            if args.viewer_text or args.viewer_png:
                files.append(("viewer-text", stat.S_IFREG | 0o444, b"1"))
                if args.viewer_png:
                    env["CW_VIEWER_PNG"] = "1"
                    files.append(("viewer-png", stat.S_IFREG | 0o444, b"1"))
                    env_block += "\nCW_GTK_PNG=1"
                else:
                    env_block += "\nCW_GTK_TEXT=1"
            files.append(("gui.env", stat.S_IFREG | 0o444, env_block.encode("ascii")))
            if args.viewer:
                # The archive already installs this binary as /agent. Only
                # this fixture marks it for PID 1's named-port launch.
                files.append(("bridge", stat.S_IFLNK | 0o777, b"/agent"))
                if args.viewer_pointer:
                    files.append(("viewer-pointer", stat.S_IFREG | 0o444, b"1"))
                env["CW_VIEWER_GTK"] = "1"
        if args.terminal:
            files = runpy.run_path(str(HERE / "terminal.py"))["files"](ROOT / "target/terminal-debs")
            if args.vsock_modules:
                files = chain(files, TERMINAL["socket_files"](args.vsock_modules))
            if TERMINAL["repaint"](args.terminal_pair):
                files = chain(files, [("repaint", stat.S_IFREG | 0o444, b"1")])
            if tty_reference:
                # archive() already supplies /tmp for Waypipe boots. Both
                # backends share the same bytes, including the compiled keymap.
                files = [entry for entry in files if entry[0] != "tmp"]
                [keymap] = [data for path, _, data in files if path == "example.xkb"]
                files.append(("terminal-relay", stat.S_IFREG | 0o755, args.terminal_relay.read_bytes()))
        if args.pointer_client:
            files = [("pointer-client", stat.S_IFREG | 0o755, args.pointer_client.read_bytes())]
        if args.weston:
            modules = args.rosetta_modules.absolute() if args.rosetta_modules else None
            files = runpy.run_path(str(HERE / "weston.py"))["files"](ROOT / "target/debian-wayland", modules)
        initrd.write_bytes(TOOLS["archive"](run / "init", guest, waypipe=args.waypipe_guest, fixture=files))
    if args.diff_replay:
        env.update(CW_TERMINAL_TYPING="1", CW_TERMINAL_MODE="rect", CW_TERMINAL_DIFF_REPLAY="1")
        supervise([run / "surface-vm", kernel, initrd, host], run, env, stdin=0)
        console = guest_console(run)
        if [s for s in console if s.startswith("CW_PTY_MODE ")] != ["CW_PTY_MODE rect"]:
            raise ValueError("guest did not confirm terminal rect mode")
        print("CW_PTY_MODE rect")
    elif args.abba:
        for index, first in enumerate((False, True, True, False), 1):
            trial = run / f"boot-{index}"
            trial.mkdir(mode=0o700)
            print(f"CW_TRIAL {index}", flush=True)
            if args.firefox:
                slots = str(args.preview_drawables or 3) if args.viewer_on_demand else ("2" if first else "3")
                trial_env = dict(env, CW_FIREFOX_SLOTS=slots,
                                 CW_FF_REGIONS=str(int(first and args.firefox_regions)),
                                 CW_VIEWER_DEMAND=str(int(args.firefox_regions or (first and args.viewer_on_demand))))
                supervise([run / "surface-vm", kernel, initrd, host, "--pointer"], trial, trial_env)
                guest_console(trial)
                if args.viewer_resources:
                    with (trial / "console.log").open(errors="replace") as console:
                        markers = [line.strip() for line in console if line.startswith(("CW_FF_GUEST_USAGE ", "CW_FF_DAMAGE "))]
                    for marker in markers:
                        print(marker)
                continue
            if args.terminal:
                mode = pair[int(first)]
                trial_env = dict(env, CW_TERMINAL_TYPING="1", CW_TERMINAL_MODE=mode)
                if mode == "waypipe":
                    (trial / "example.xkb").write_bytes(keymap)
                    trial_env["CW_WAYPIPE_REFERENCE"] = str(args.waypipe_host.resolve(strict=True))
            else:
                trial_env = dict(env, CW_WAYPIPE_REFERENCE_FIRST=str(int(first)))
            supervise([run / "surface-vm", kernel, initrd, host], trial, trial_env)
            console = guest_console(trial, args.terminal_pair)
            if args.terminal:
                if [s for s in console if s.startswith("CW_PTY_MODE ")] != ["CW_PTY_MODE " + mode]:
                    raise ValueError("guest did not confirm the expected terminal mode")
                TERMINAL["socket_receipts"](console, mode)
                [usage] = [s for s in console if s.startswith("CW_PTY_USAGE ")]
                print(usage)
                for line in console:
                    if line.startswith(("CW_SHM_STAGE ", "CW_PTY_ACCEPTED ", "CW_PTY_CONNECTED ")):
                        print(line)
                print("CW_PTY_MODE", mode, flush=True)
    elif boot:
        options = ["--rosetta"] if args.rosetta_modules else ["--pointer"] if args.pointer_client or args.viewer else []
        if args.viewer_text or args.viewer_png:
            options = ["--clipboard-text"]
        supervise([run / "surface-vm", kernel, initrd, host, *options], run, env)
        guest_console(run)
        if args.viewer_catalog:
            with (run / "console.log").open(errors="replace") as log:
                grants = [line.strip() for line in log if line.startswith("CW_CATALOG_ACK")]
            if grants != ["CW_CATALOG_ACK 1"]:
                raise ValueError("missing or repeated catalog acknowledgement")
        if args.viewer_manual:
            if args.firefox:
                with (run / "console.log").open(errors="replace") as log:
                    preflight = 0
                    for line in log:
                        if "GDK_IS_MONITOR" in line:
                            raise ValueError("Firefox started without a usable Wayland monitor")
                        if line.strip() == "CW_PANEL_PREFLIGHT 1":
                            preflight += 1
                    if preflight != 1:
                        raise ValueError("missing panel preflight or repeated launch")
            with (run / "console.log").open(errors="replace") as log:
                steps = [line.strip() for line in log if line.startswith(("CW_GUEST_DECLINED", "CW_GUEST_REARM"))]
            if steps != ["CW_GUEST_DECLINED 2", "CW_GUEST_REARM 1"]:
                raise ValueError("missing guest skip or restart confirmation")
            print("CW_GUEST_MANUAL 1 1")
        if args.viewer_recover:
            with (run / "console.log").open(errors="replace") as log:
                steps = [line.strip() for line in log if line.startswith(("CW_GTK_INTERRUPTED", "CW_GUEST_REARM"))]
            if steps != ["CW_GUEST_REARM 1", "CW_GTK_INTERRUPTED a", "CW_GUEST_REARM 2"]:
                raise ValueError("missing guest interruption or restart confirmation")
            print("CW_GUEST_RECOVER 2 2")
        if sound:
            with (run / "console.log").open(errors="replace") as log:
                for line in log:
                    if line.startswith("CW_AUDIO_"):
                        print(line.strip())
    else:
        print("Signed harness and PID 1 built" + ("; local smoke passed" if args.smoke else ""),
              file=sys.stderr)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"surface VM: {error}")
