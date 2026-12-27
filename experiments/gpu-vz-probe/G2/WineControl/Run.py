#!/usr/bin/env python3
"""Run only G2's verified binaries in a private Mac sandbox and Wine prefix."""
import fcntl
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from Build import ARCHIVES, ENV, HERE, MVK, OUT, SHADERS, WINE, require, run, sha
from Check import arm, pair
from Paths import apple_gpu, worktree_root

UID = os.getuid()
BASE = Path(f"/private/tmp/.wine-{UID}")
BIN = OUT / WINE / "bin"
PREFIX = OUT / "prefix"
OWNER = OUT / "prefix-owner.json"
VINTNER = OUT / "vintner-11.23"


def private(path):
    info = path.lstat()
    require(stat.S_ISDIR(info.st_mode) and info.st_uid == UID and info.st_mode & 0o077 == 0,
            f"not a private directory: {path}")
    return info


def inputs():
    os.umask(0o077)
    require(OUT.resolve() == OUT, "unexpected build path")
    os.chdir(OUT)
    for directory in (OUT, OUT / "home", OUT / "tmp", OUT / "cache"):
        private(directory)
    build = json.loads(Path("build.json").read_text())
    require({"control.exe", "direct", "verify.exe", "vert.spv", "frag.spv", str(MVK)}
            <= build["sha256"].keys(), "incomplete build")
    for path, expected in build["sha256"].items():
        require(Path(path).resolve().parent in (OUT, HERE, OUT / MVK.parent), "unexpected input")
        sha(path, expected)
    for stage, expected in SHADERS.items():
        sha(stage + ".spv", expected)
    url, digest, _ = ARCHIVES[1]
    archive = Path(url.rsplit("/", 1)[1])
    sha(archive, digest)
    if not (WINE / "share/wine/wine.inf").exists():
        run("tar", "-xkf", archive, "--exclude", "*/wine/mono", "--exclude", "*/wine/gecko",
            WINE / "bin", WINE / "lib", WINE / "share/wine")
    sha(BIN / "wine", "bad3b6126b6612680e26302c0e0b7e56d6c7036eac9bf6313878bdd9039b003f")
    sha(BIN / "wineserver", "6da7d389c5a35687e580c4988e03f830a73786cf13aba6761e4791ab74aeea2e")
    sha(MVK, "aef00b13bcc808adf15b85bef9ae67393d92be7ed5dfe41cad16fa809e4a4c5f")
    return build["sha256"]


def socket_path(prefix=PREFIX):
    owner = prefix.parent / "prefix-owner.json"
    private(prefix.parent)
    if os.path.lexists(BASE):
        private(BASE)
    if not os.path.lexists(owner):
        prefix.mkdir(mode=0o700)
        info = private(prefix)
        with owner.open("x") as out:
            json.dump([info.st_dev, info.st_ino], out)
    info = private(prefix)
    require(not owner.is_symlink() and [info.st_dev, info.st_ino] == json.loads(owner.read_text()),
            "unowned prefix")
    directory = BASE / f"server-{info.st_dev:x}-{info.st_ino:x}"
    if os.path.lexists(directory):
        private(directory)
    sock = directory / "socket"
    require(not os.path.lexists(sock), "socket already exists; not touching it")
    return sock


def command(sock, *args, windowed=False, renderer=None, wine_bin=BIN, prefix=PREFIX):
    # Allow only this prefix's Wine IPC. Never modify the shared socket directory.
    ipc = ""
    if sock is not None:
        ipc = f'(subpath "{sock.parent}")'
        if not BASE.exists():
            ipc += f' (literal "{BASE}")'
    writable = f'(subpath "{OUT}")'
    if ipc:
        writable = f'(require-any {writable} {ipc})'
    policy = f'''(version 1)(allow default)
        (deny file-read-data (subpath "/Users"))
        (deny file-write* (require-not {writable}))
        (deny network-outbound (remote ip "*:*"))
        (deny network-inbound (local ip "*:*"))'''
    if sock is None:
        return ["/usr/bin/sandbox-exec", "-p", policy, *args]
    options = {
        "WINEPREFIX": str(prefix), "WINESERVER": str(wine_bin / "wineserver"),
        "WINELOADER": str(wine_bin / "wine"), "WINEDEBUG": "-all,err+all",
        "WINEDLLOVERRIDES": ("" if windowed else "winemac.drv,") +
                            "winex11.drv,winewayland.drv,winemenubuilder.exe,"
                            "mscoree,mshtml,winedbg.exe,winebus.sys,wineusb.sys,winebth.sys=",
        "DYLD_LIBRARY_PATH": str(OUT / MVK.parent),
        "XDG_CONFIG_HOME": str(OUT / "home/.config"), "XDG_DATA_HOME": str(OUT / "home/.local/share")
    }
    if renderer in ("dxmt", "vintner"):
        require(windowed and Path.cwd().parent == OUT, "expected a private staging directory")
        if renderer == "vintner":
            options["DYLD_LIBRARY_PATH"] = str(VINTNER / "wine/lib")
        options["WINEDLLOVERRIDES"] = "dxgi,d3d11,winemetal=b;" + options["WINEDLLOVERRIDES"]
        options["WINEDEBUG"] += ",trace+loaddll"
    elif renderer is not None:
        require(windowed and renderer in ("gl", "vulkan"), "unexpected QA renderer")
        options["WINE_D3D_CONFIG"] = "renderer=" + renderer
        options["WINEDEBUG"] += ",warn+d3d,warn+d3d11,warn+dxgi,warn+wgl,warn+vulkan"
    return ["/usr/bin/sandbox-exec", "-p", policy, "/usr/bin/env",
            *(f"{key}={value}" for key, value in options.items()), *args]


def stop(child):
    if child is not None and child.poll() is None:
        child.terminate()
        try:
            child.wait(timeout=4)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait(timeout=4)


def wine(exe, flag, name, *, shaders=("vert.spv", "frag.spv"), windowed=False, renderer=None):
    wine_bin = Path.cwd() / "dxmt-runtime/bin" if renderer == "dxmt" else BIN
    prefix = PREFIX
    if renderer == "vintner":
        prefix = VINTNER / "prefix"
        wine_bin = VINTNER / "wine/bin"
    sock = socket_path(prefix)
    out = OUT / (name + ".log")
    client = None
    with out.open("xb") as stdout, (OUT / (name + ".stderr")).open("xb") as errors:
        def launch(*args):
            return subprocess.Popen(command(sock, *args, windowed=windowed, renderer=renderer,
                                            wine_bin=wine_bin, prefix=prefix),
                                    env=ENV, start_new_session=True,
                                    stdin=subprocess.DEVNULL, stdout=stdout, stderr=errors)

        server = launch(wine_bin / "wineserver", "-f")
        try:
            deadline = time.monotonic() + 15
            while not os.path.lexists(sock):
                require(server.poll() is None and time.monotonic() < deadline,
                        f"server not ready (exit {server.returncode}); see {name}.stderr")
                time.sleep(0.05)
            private(BASE)
            private(sock.parent)
            info = sock.lstat()
            require(stat.S_ISSOCK(info.st_mode) and info.st_uid == UID and info.st_mode & 0o077 == 0,
                    "unexpected Wine socket")
            print(f"server {server.pid} socket={sock} mode={stat.S_IMODE(info.st_mode):o}", flush=True)
            client = launch(wine_bin / "wine", exe, *shaders, flag)
            code = client.wait(timeout=75)
            server_code = server.wait(timeout=20)
            require(code == server_code == 0, f"Wine exit {code}, server {server_code}; see {name}.stderr")
        finally:
            stop(client)
            stop(server)
            print(f"server exit={server.returncode} socket_removed={not os.path.lexists(sock)}", flush=True)
    require(not os.path.lexists(sock), "socket retained by Wine")
    return out.read_text()


def smoke(hashes):
    print("verified verify.exe", hashes["verify.exe"], flush=True)
    name = f"smoke-{time.time_ns()}"
    print("output", OUT / name, flush=True)
    raw = wine("verify.exe", "--verify", name)
    print(raw)
    require(re.fullmatch(
        r"CONTROL untimed wine-x64 version=\S+\n"
        rf"G2_GRAPHICS_DEVICE vendor=4203 type=1 driver_id=14 name={re.escape(apple_gpu())}\n"
        r"CONTROL driver=10402 device=\d+ subset=[01]\n"
        r"G2_GRAPHICS_RESOURCES image_and_readback_buffer=true\n"
        r"G2_GRAPHICS_PIPELINE stages=vertex,fragment\n"
        r"CONTROL verified frames=2 corners=8\nCONTROL complete\n", raw), "invalid smoke output")
    (OUT / (name + ".json")).write_text(json.dumps({
        "untimed": True, "exe_sha256": hashes["verify.exe"], "log_sha256": sha(name + ".log"),
        "shaders": SHADERS, "provider": hashes[str(MVK)], "prefix": str(PREFIX),
        "returncode": 0, "server_exit": 0, "socket_removed": True,
    }, indent=2) + "\n")


def ready(hashes):
    require(OWNER.is_file() and (PREFIX / "system.reg").is_file(), "need --smoke first")
    socket_path()
    for receipt in sorted(OUT.glob("smoke-*.json"), reverse=True):
        data = json.loads(receipt.read_text())
        log = receipt.with_suffix(".log")
        if (data["exe_sha256"] == hashes["verify.exe"] and data["provider"] == hashes[str(MVK)]
                and data["shaders"] == SHADERS and data["prefix"] == str(PREFIX)
                and data["returncode"] == data["server_exit"] == 0 and data["socket_removed"]
                and data["log_sha256"] == sha(log) and data["untimed"]
                and log.read_text().startswith("CONTROL untimed wine-x64 version=11.0\n")):
            print("verified prior smoke:", receipt.name, flush=True)
            return receipt
    raise SystemExit("no matching successful Wine smoke; use --smoke")


def timed(order, receipt, hashes):
    directory = OUT / f"pair-{time.time_ns()}"
    directory.mkdir(mode=0o700)
    print("output", directory, flush=True)
    arms = ["direct", "wine"] if order == "native-first" else ["wine", "direct"]
    raw = {}
    for label in arms:
        print("starting", label, flush=True)
        log = directory / (label + ".log")
        if label == "wine":
            wine("control.exe", "--offscreen", str(directory / label))
        else:
            with log.open("xb") as stdout, log.with_suffix(".stderr").open("xb") as errors:
                subprocess.run(command(None, OUT / "direct", "vert.spv", "frag.spv", "--offscreen"),
                               env=ENV, stdin=subprocess.DEVNULL, stdout=stdout, stderr=errors,
                               timeout=30, check=True, start_new_session=True)
        raw[label] = log.read_bytes().decode()
        arm(raw[label], label == "wine")
        diagnostics = log.with_suffix(".stderr").read_text(errors="replace")
        require("MoltenVK version 1.4.2," in diagnostics and "[mvk-error]" not in diagnostics,
                f"check {label} provider diagnostics")
    result = pair(raw["direct"], raw["wine"])
    result.update(order=arms, smoke=receipt.name, inputs=hashes, exit_codes={"direct": 0, "wine": 0, "server": 0})
    (directory / "result.json").write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({label: result[label]["submit_to_fence_ms"] for label in ("native", "wine")}))


if __name__ == "__main__":
    worktree_root(HERE.parent)
    args = sys.argv[1:]
    require(args in (["--smoke"], ["--ready"], ["--timed", "native-first"], ["--timed", "wine-first"]),
            "usage: Run.py --smoke | --ready | --timed {native-first,wine-first}")
    with (OUT / "build.json").open("rb") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        hashes = inputs()
        if args == ["--smoke"]:
            smoke(hashes)
        else:
            receipt = ready(hashes)
            if args[0] == "--timed":
                timed(args[1], receipt, hashes)
            else:
                print("Ready. No workload launched.")
