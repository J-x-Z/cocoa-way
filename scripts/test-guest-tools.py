#!/usr/bin/env python3
"""Build offline. Optionally boot the same diskless ARM fixture in both protocol modes."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
OUT = Path(os.environ.get("CW_GUEST_TEST_OUT", ROOT / "target/guest-tools")).resolve()
KERNEL = "2b069424bf66ffd5fe9e4f134ecb61c0381cd4356db3110940f0500e0ae2f45b"


def archive(init, agent, *, waypipe=None, fixture=()):
    data = bytearray()

    def add(path, mode, blob=b"", major=0, minor=0):
        ino = len(data) // 4 + 1
        name = path.encode() + b"\x00"
        fields = (ino, mode, 0, 0, 1, 0, len(blob), 0, 0, major, minor, len(name), 0)
        data.extend(("070701" + "".join(f"{x:08x}" for x in fields)).encode() + name)
        data.extend(bytes(-len(data) % 4))
        data.extend(blob)
        data.extend(bytes(-len(data) % 4))

    for d in ["dev", "sys", "proc", "usr", "usr/share", "usr/share/applications"]:
        add(d, stat.S_IFDIR | 0o755)
    add("dev/console", stat.S_IFCHR | 0o600, major=5, minor=1)
    add("init", stat.S_IFREG | 0o755, init.read_bytes())
    add("agent", stat.S_IFREG | 0o755, agent.read_bytes())
    if waypipe is not None:
        add("tmp", stat.S_IFDIR | 0o1777)
        add("waypipe", stat.S_IFREG | 0o755, waypipe.read_bytes())
    for path, mode, payload in fixture:
        add(path, mode, payload)
    for name in ["Browser", "Terminal", "Hidden"]:
        content = f"[Desktop Entry]\nType=Application\nName={name}\nExec=/not-a-command\n"
        if name == "Hidden":
            content += "NoDisplay=true\n"
        add(f"usr/share/applications/{name}.desktop", stat.S_IFREG | 0o644, content.encode())
    add("TRAILER!!!", 0)
    return gzip.compress(data, compresslevel=2, mtime=0)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    mode = p.add_mutually_exclusive_group()
    mode.add_argument("--windows-replay", type=Path, metavar="DIR",
                      help="validate a lab03 --guest-status results directory using the Swift host")
    mode.add_argument("--boot-arch", type=Path, help="untouched 7.1.6-1-aarch64-ARCH Image")
    mode.add_argument("--graphics-fd", type=int,
                      help="query one fresh v1 agent over an inherited connected local stream FD (>=3), no VM")
    mode.add_argument("--windows-graphics-fd", type=int,
                      help="wait for --virtio-serial on an inherited local socketpair FD (>=3), then query graphics")
    args = p.parse_args()
    port_fd = args.windows_graphics_fd if args.windows_graphics_fd is not None else args.graphics_fd
    if port_fd is not None:
        if port_fd < 3:
            p.error("expected an inherited local agent FD >=3")
        try:
            os.fstat(port_fd)
        except OSError:
            p.error("agent FD is not open")
    for d in ("tmp", "cache", "home"):
        (OUT / d).mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, GOENV="off", GOWORK="off", GOFLAGS="", CGO_ENABLED="0",
               GOTOOLCHAIN="local", GOPROXY="off", GOSUMDB="off", HOME=str(OUT / "home"),
               GOTMPDIR=str(OUT / "tmp"), TMPDIR=str(OUT / "tmp"), GOCACHE=str(OUT / "cache"))
    env.pop("GOOS", None)
    env.pop("GOARCH", None)
    common = ["-trimpath", "-buildvcs=false", "-p", "2"]
    src = ROOT / "guest-tools"
    swift = ["xcrun", "swiftc", "-module-cache-path", OUT / "modules", "-swift-version", "5",
             "-parse-as-library", "-warnings-as-errors", "-O", "native/guest/GuestCatalog.swift",
             "native/guest/GuestChannel.swift", "native/guest/GuestPort.swift",
             "native/guest/GuestGraphics.swift", "native/guest/GuestDiagnostics.swift",
             "native/machines/QEMUGuestPort.swift", "native/machines/WindowsPortProbe.swift"]
    if port_fd is None and args.windows_replay is None:
        subprocess.run(["go", "test", *common, "."], cwd=src, env=env, check=True)
        subprocess.run(["go", "test", *common, "-c", "-o", OUT / "guest-fixture.test", "."],
                       cwd=src, env=env, check=True)
    subprocess.run([*swift, "tests/guest/GuestCatalogTests.swift", "tests/guest/WindowsPortTests.swift",
                    "-o", OUT / "host-tests"],
                   cwd=ROOT, env=env, check=True)
    if args.windows_replay is not None:
        sys.path.insert(0, str(ROOT / "tests/hvf/windows"))
        from toolmedia import guest_status
        print(json.dumps(guest_status.verify(OUT / "host-tests", args.windows_replay), sort_keys=True))
        return
    if port_fd is not None:
        # dup2 the requested full-duplex stream onto stdin. stdout only carries
        # a validated report; no guest-controlled command, path or agent launch.
        flag = "--windows-graphics-stdin" if args.windows_graphics_fd is not None else "--graphics-stdin"
        result = subprocess.run([OUT / "host-tests", flag], stdin=port_fd, env=env, timeout=36)
        if result.returncode:
            raise SystemExit(result.returncode)
        return
    subprocess.run([OUT / "host-tests"], env=env, check=True)
    if not args.boot_arch:
        return
    kernel = args.boot_arch.resolve(strict=True)
    if kernel.stat().st_size > 128 << 20 or hashlib.sha256(kernel.read_bytes()).hexdigest() != KERNEL:
        p.error("unexpected Linux kernel (see --help)")
    with tempfile.TemporaryDirectory(dir=OUT) as scratch:
        run = Path(scratch)
        host = run / "host"
        subprocess.run([*swift, "tests/guest/Probe.swift", "-o", host], cwd=ROOT, env=env, check=True)
        subprocess.run(["codesign", "--force", "--sign", "-", "--timestamp=none",
                        "--entitlements", ROOT / "native/machines/entitlements.plist", host], check=True)
        for dest, source in [("init", ROOT / "tests/guest/init_linux_arm64.go"), ("agent", ".")]:
            subprocess.run(["go", "build", *common, "-o", run / dest, source],
                           cwd=src, env=env | {"GOOS": "linux", "GOARCH": "arm64"}, check=True)
        initrd = run / "guest.cpio.gz"
        initrd.write_bytes(archive(run / "init", run / "agent"))
        test = subprocess.run([host, kernel, initrd], check=True, timeout=40, stdout=subprocess.PIPE)
        result = json.loads(test.stdout)
        publication = subprocess.run([host, kernel, initrd, "--publication"], check=True,
                                     timeout=40, stdout=subprocess.PIPE)
        result["publication"] = json.loads(publication.stdout)
        result.update(kernel_sha256=KERNEL, initrd_sha256=hashlib.sha256(initrd.read_bytes()).hexdigest(),
                      agent_sha256=hashlib.sha256((run / "agent").read_bytes()).hexdigest())
        print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
