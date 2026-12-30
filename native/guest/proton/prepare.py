#!/usr/bin/env python3
"""Build an offline app library on an external APFS volume, without booting it.

Components are owner-supplied files, named by the basenames in components.json.
No old runner or manifest is read. Pass the resulting session.pins (optionally
wow64.pins) to Cargo at build time; selecting a directory is never authorization
to run an arbitrary controller.
"""

import argparse
import ctypes
import fcntl
import hashlib
import json
import os
from pathlib import Path
import platform
import plistlib
import stat
import subprocess
import sys
import tempfile


HERE = Path(__file__).resolve().parent
GUEST = "runtime/guest-inputs/"
READY = GUEST + "Ready/"
NAMESPACE = "metal-vz-graphics-app-fte-ready-a1"
SUMS = GUEST + ".build/" + NAMESPACE + "/icd-inputs.sha256"
EXECUTABLE = {"g2-host", "cocoa-way-viewer", "libvirglrenderer.1.dylib", "libvulkan.dylib"}
PLACEHOLDER = GUEST + "Payload/files.cwa"
FLOOR = 300 << 30
LIBC = ctypes.CDLL(None, use_errno=True)


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def budget(path):
    s = os.statvfs(path)
    require(s.f_bavail * s.f_frsize > FLOOR + (120 << 20), "reserve 300 GiB plus staging space")


def private_root(path):
    require(path.is_absolute() and path == path.resolve(strict=True)
            and path.is_dir() and ":" not in str(path), "expected a canonical directory")
    st = path.stat()
    require(st.st_uid == os.geteuid() and not (st.st_mode & 0o7022), "unprotected directory")
    return st.st_dev


def external(path):
    dev = private_root(path)
    require(path.is_relative_to("/Volumes"), "use a mounted external volume")
    mount = path
    while mount.parent.stat().st_dev == dev:
        mount = mount.parent
        require(mount != mount.parent, "missing external mount")
    info = plistlib.loads(subprocess.check_output(
        ["/usr/sbin/diskutil", "info", "-plist", mount], timeout=12))
    require(info.get("Internal") is False and info.get("FilesystemType") == "apfs"
            and info.get("MountPoint") == str(mount), "external APFS required")
    budget(path)
    return dev


def snapshot(s):
    return dict(device=s.st_dev, inode=s.st_ino, size=s.st_size, mode=s.st_mode & 0o7777,
                allocated_blocks_512=s.st_blocks, mtime_ns=s.st_mtime_ns, ctime_ns=s.st_ctime_ns)


def sha(buf):
    return hashlib.sha256(buf).hexdigest()


def write(path, data, mode=0o400):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("xb") as f:
        f.write(data)
        f.flush()
        os.fchmod(f.fileno(), mode)


def entry(pin, mode=0o444):
    size, digest = pin
    return dict(bytes=size, sha256=digest, executable=mode == 0o500, mode=mode)


class Components:
    def __init__(self, root):
        self.root = root
        self.pins = json.loads((HERE / "components.json").read_bytes())
        self.verified = {}
        self.engines = {}
        LIBC.fclonefileat.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_char_p, ctypes.c_int]

    def stage(self, path, pin, mode=0o400):
        # Borrow one immutable descriptor from validation through cloning. Reuse
        # only its validated identity within this build, never an old sidecar.
        source = self.engines.get(path.name, self.root / path.name)
        path.parent.mkdir(parents=True, exist_ok=True)
        fd = os.open(source, os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW | os.O_NONBLOCK)
        with os.fdopen(fd, "rb") as f:
            fcntl.flock(fd, fcntl.LOCK_SH | fcntl.LOCK_NB)
            src = os.fstat(fd)
            require(stat.S_ISREG(src.st_mode) and src.st_nlink == 1
                    and src.st_uid == os.geteuid() and not (src.st_mode & 0o7022)
                    and src.st_size == pin[0], "bad component: " + source.name)
            token = snapshot(src)
            if self.verified.get(source) != (token, pin):
                require(hashlib.file_digest(f, "sha256").hexdigest() == pin[1],
                        "component digest: " + source.name)
                self.verified[source] = token, pin
            # AT_FDCWD is -2 on Darwin; absolute destination, never a copy fallback.
            if LIBC.fclonefileat(fd, -2, bytes(path), 0) != 0:
                raise OSError(ctypes.get_errno(), "APFS clone failed: " + source.name)
            path.chmod(mode)
            dst = path.lstat()
            require(snapshot(os.fstat(fd)) == token == snapshot(source.lstat())
                    and dst.st_dev == src.st_dev and dst.st_ino != src.st_ino
                    and dst.st_size == src.st_size and dst.st_nlink == 1
                    and stat.S_ISREG(dst.st_mode) and stat.S_IMODE(dst.st_mode) == mode,
                    "component changed: " + source.name)

    def assets(self, root):
        boot = GUEST + "Arch/guest-run.sh"
        raw = (HERE / "guest/guest-run.sh").read_bytes()
        write(root / boot, raw, 0o444)
        entries = {boot: entry((len(raw), sha(raw)))}
        for name, pin in self.pins["assets"].items():
            target = root / name
            mode = 0o500 if target.name in EXECUTABLE else (
                0o444 if target.suffix == ".sh" else 0o400)
            self.stage(target, pin, mode)
            entries[name] = entry(pin, mode)
        return entries

    def manifest(self, generation, assets, api, wow, topology):
        import guest_sources

        ready = generation / api / "FTEReady"
        dx12 = api == "dx12"
        scripts = guest_sources.scripts(dx12)
        addons = dict(self.pins["session"])
        extra = {}
        if dx12:
            addons.update(self.pins["dx12"])
            if topology:
                old = addons["d3d12core.dll"][1]
                addons.update(self.pins["topology"])
                require(scripts["payload.py"].count(old) == 1, "DX12 pin layout changed")
                scripts["payload.py"] = scripts["payload.py"].replace(old, addons["d3d12core.dll"][1])
        if wow:
            import guest_wow64
            require(not dx12, "WoW64 is a separate DX11 generation")
            scripts = guest_wow64.scripts()
            addons.update(self.pins["wow64"])
            extra.update(catalog="heaven-4.0", catalog_digest=guest_wow64.INVENTORY, target="i386")
        for name, pin in addons.items():
            self.stage(ready / "addons" / name, pin)
        for name, text in scripts.items():
            raw = text.encode("ascii")
            require(len(raw) <= 32768, "oversized script")
            if name.endswith(".py"):
                compile(text, name, "exec")
            write(ready / "addons" / name, raw)
            addons[name] = [len(raw), sha(raw)]
        entries = assets | {READY + name: entry(pin) for name, pin in addons.items()}
        entries[PLACEHOLDER] = entry((0, "0" * 64))
        sums = "".join(f"{entries[name]['sha256']}  {name[len(GUEST):]}\n"
                       for name in sorted(entries) if name.startswith(GUEST))
        entries[SUMS] = entry((len(sums), sha(sums.encode("ascii"))))
        doc = dict(id="local-app", variant="LocalSession-v1", api=api, profile="interactive",
                   namespace=NAMESPACE, guest_uid=65534, route="umu11", local_private_only=True,
                   networks=0, memory_mib=4096, input="local focused", wine="11", sound=True,
                   arch="windows-x86" if wow else "windows-x86_64",
                   dxvk="v2.6-cwq1" if wow else "2.6.0",
                   virtual_monitor="umu11-sdr-1920x1080-74973",
                   audio=dict(playback_only=True, capture=False, wire="CWA4", format="S16_LE/48000/2"),
                   gamepad=dict(wire="CWP1", enabled_by_default=False, focus_only=True, count=1),
                   startup_seconds=140, watchdog_seconds=165, exit_seconds=20,
                   entries=entries, source_entries=assets,
                   base_snapshot=snapshot((generation / "assets/runtime/base.ext4").lstat()),
                   addons={READY + n: n for n in addons}, payload_aliases={},
                   payload_text={SUMS: sums}, **extra)
        spec = json.dumps(doc, sort_keys=True, separators=(",", ":")).encode("ascii")
        require(len(spec) <= 65536, "oversized manifest")
        kit = ready / "kit"
        write(kit / "manifest.json", spec)
        exe = build_controller(kit, spec, len(assets), sums.count("\n"), dx12, wow)
        return f"{api} {len(exe)} {sha(exe)} {len(spec)} {sha(spec)}"

    def generation(self, library, wow, topology):
        name = "LocalWow64" if wow else "LocalSession"
        root = library / name
        assets = self.assets(root / "assets")
        pins = [self.manifest(root, assets, api, wow, topology)
                for api in (("dx11",) if wow else ("dx11", "dx12"))]
        ident = name + "-" + sha("\n".join(pins).encode("ascii"))[:16]
        root.rename(library / ident)
        write(library / ("wow64.pins" if wow else "session.pins"),
              ("\n".join(["CWAPP1 " + ident, *pins]) + "\n").encode("ascii"))


def build_controller(kit, spec, sources, count, dx12, wow):
    exe = kit / "cw-fte"
    flags = ["-target", "arm64-apple-macos14", "-O2", "-fno-modules", "-Wall", "-Wextra",
             "-Werror", "-Wno-deprecated-declarations", "-fobjc-arc", "-fblocks",
             f'-DCW_SEAL="{sha(spec)}"', f"-DCW_LENGTH={len(spec)}", f"-DCW_SOURCE_COUNT={sources}",
             f"-DCW_DX12={int(dx12)}", f"-DCW_I386={int(wow)}", f"-DREADY_COUNT={count}",
             '-DREADY_ROUTE="umu11"', '-DREADY_PROFILE="interactive"', "-DREADY_QA=0", "-DREADY_UMU=1"]
    subprocess.run(["/usr/bin/xcrun", "clang", *flags, "main.m", "receipt.m", "files.m", "supervise.m",
                    "-framework", "Foundation", "-lz", "-o", exe], cwd=HERE / "darwin",
                   env=dict(os.environ, TMPDIR=str(kit)), check=True)
    exe.chmod(0o500)
    subprocess.run(["/usr/bin/codesign", "--verify", "--strict", exe], check=True)
    probe = json.loads(subprocess.check_output([exe, "--check"], cwd="/", timeout=60))
    require(probe["ok"] and probe["kit_sha256"] == sha(spec) and not probe["guest_started"]
            and not probe["provider_started"] and probe["base_verification"] == "sealed-identity",
            "preflight failed")
    return exe.read_bytes()


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--components", type=Path, required=True)
    parser.add_argument("--destination", type=Path, required=True, help="new app library, must not exist")
    parser.add_argument("--include-wow64", action="store_true", help="also bind the PE32 catalog session")
    parser.add_argument("--topology", action="store_true", help="require the Aether topology D3D12Core")
    parser.add_argument("--virgl-headers", type=Path,
                        help="build VZ host, viewer and Linux bridge with matching renderer headers")
    parser.add_argument("--guest-rustc", type=Path, help="rustc with aarch64-unknown-linux-musl installed")
    parser.add_argument("--aether-sdk", type=Path,
                        help="AetherLang 0.4.1 directory for LLVM kernels (otherwise portable C)")
    parser.add_argument("--engine-cache", type=Path, help="external Cargo/Swift cache directory")
    args = parser.parse_args()
    require(args.virgl_headers or not (args.aether_sdk or args.engine_cache or args.guest_rustc),
            "engine options require --virgl-headers")
    require(platform.system() == "Darwin" and platform.machine() == "arm64" and os.getuid()
            and os.getuid() == os.geteuid(), "use an unprivileged Apple Silicon Mac")
    os.umask(0o077)
    sys.path.insert(0, str(HERE))
    dst = args.destination
    require(dst.name not in ("", ".", "..") and not os.path.lexists(dst), "choose a new destination")
    require(external(dst.parent) == private_root(args.components), "use the same external APFS volume")
    components = Components(args.components)
    with tempfile.TemporaryDirectory(dir=dst.parent, prefix=".cw-prepare-") as work:
        if args.virgl_headers:
            import engine

            cache = args.engine_cache or dst.parent / ".cw-game-engine-cache"
            cache.mkdir(mode=0o700, exist_ok=True)
            require(private_root(cache) == dst.parent.stat().st_dev and not cache.is_relative_to(dst),
                    "engine cache must be on the destination volume, outside the library")
            tools = args.aether_sdk.resolve(strict=True) if args.aether_sdk else None
            pins = engine.build(Path(work), cache, args.virgl_headers, tools, components, args.guest_rustc)
            for name, pin in pins.items():
                components.engines[name] = Path(work) / name
                group = components.pins["session" if name == "cw-pad" else "assets"]
                targets = [p for p in group if Path(p).name == name]
                require(len(targets) == 1, "missing or ambiguous engine target: " + name)
                group[targets[0]] = pin
        library = Path(work) / "library"
        components.generation(library, False, args.topology)
        if args.include_wow64:
            components.generation(library, True, False)
        budget(library)
        rename = LIBC.renamex_np
        rename.argtypes = (ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint)
        if rename(bytes(library), bytes(dst), 4):  # RENAME_EXCL
            raise OSError(ctypes.get_errno(), "exclusive library publication failed")
    print(json.dumps({"library": str(dst), "boot": False, "session": "session.pins",
                      "wow64": "wow64.pins" if args.include_wow64 else None}))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as exc:
        sys.exit(f"prepare failed: {exc}")
