#!/usr/bin/env python3
"""Build an offline library or paired Developer Preview on an external APFS volume, without booting it.

Components are owner-supplied files, named by the basenames in components.json.
--build-root reads named build outputs from one relocatable directory. It
never runs commands from that directory or trusts a local manifest for pins.
Alternatively --guest-builds reads separate UMU, Wine/Wayland, Wayland data
and VKD3D output directories. Use --wow64-builds for PE32. This layout
requires --arch-kit and --renderer-kit and selects Aether topology unless
--topology-c explicitly requests the separately pinned LLVM-MinGW C build.
For --topology, place vkd3d/build.py's two DLLs and notices/ at that root.
No old runner or manifest is read. Pass the resulting session.pins (optionally
wow64.pins) to Cargo at build time; selecting a directory is never authorization
to run an arbitrary controller. To include interactive Linux app windows,
build scripts/build-surface-kit.py and pass --surface-kit and the approved
--surface-kit-sha256 of its kit.json together with --preview-app.
"""

import argparse
from contextlib import contextmanager
import ctypes
import fcntl
import hashlib
import json
import os
from pathlib import Path
import platform
import plistlib
import runpy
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


def publish(staged, destination, parent):
    # Pin the parent and refuse even an empty directory created during the build.
    fd = os.open(destination.parent, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW_ANY)
    try:
        require(os.path.samestat(os.fstat(fd), parent), "output parent changed")
        rename = LIBC.renameatx_np
        rename.argtypes = [ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_uint]
        if rename(-2, bytes(staged), fd, os.fsencode(destination.name), 4):  # AT_FDCWD, RENAME_EXCL
            code = ctypes.get_errno()
            raise OSError(code, os.strerror(code), destination)
    finally:
        os.close(fd)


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
    def __init__(self, root, *, shared_frames=False, topology_c=False):
        self.root = root
        self.shared_frames = shared_frames
        self.pins = json.loads((HERE / "components.json").read_bytes())
        self.composition = None
        self.topology = self.pins["topology"]
        self.c_notice = None
        if topology_c:
            from vkd3d.build import C_NOTICE, topology_c_pins

            # The COFF is a build input only. Never stage it or trust receipt.json.
            pins = topology_c_pins(self.pins)
            self.topology = {"d3d12core.dll": pins["d3d12core.dll"]}
            self.c_notice = C_NOTICE
        self.verified = {}
        self.engines = {}
        self.build_layout = False
        LIBC.fclonefileat.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_char_p, ctypes.c_int]

    def use_guest_builds(self, roots, wow):
        # Prefer fixed output names over a directory walk. The two builds of
        # winewayland.drv have the same name but incompatible machine types.
        umu, driver, data, d3d = roots
        files = {
            "cw-proton-aarch64.tar.zst": umu,
            "winewayland.so": driver,
            "wayland-umu.sha256": data,
            "wayland-umu.tar.zst": data,
            "d3d12.dll": d3d,
            "d3d12core.dll": d3d,
        }
        if wow:
            archive, wine32, dxvk = wow
            files.update({"wow64.tar.gz": archive, "winewayland.drv": wine32,
                          "d3d11.dll": dxvk / "x32", "dxgi.dll": dxvk / "x32"})
        pins = {**self.pins["session"], **self.pins["dx12"], **self.topology}
        pins.pop("cw-pad")  # Built with the host and bridge.
        archive_name = "cw-proton-aarch64.tar.zst"
        pins[archive_name] = self.pins["assets"][READY + archive_name]
        if wow:
            pins.update(self.pins["wow64"])
        require(files.keys() == pins.keys(), "build layout does not match guest component list")
        dev = private_root(self.root)
        for path in set(files.values()).union(wow or []):
            require(private_root(path) == dev, "keep guest builds on the same external volume")
        self.build_layout = True
        for name, root in files.items():
            path = root / name
            # Check before invoking compilers or staging an 8 GiB base.
            with self.checked(path, pins[name]):
                self.engines[name] = path

    def topology_notices(self, library):
        # Legacy flat DLL inputs remain valid. Never import a build receipt or
        # arbitrary siblings as guest content; only the approved notices travel.
        root = (self.engines["d3d12core.dll"].parent if self.build_layout else self.root) / "notices"
        if not self.build_layout and self.c_notice is None and not any(
                os.path.lexists(root / n) for n in ("vkd3d", "veneer")):
            return
        require(private_root(root) == self.root.stat().st_dev, "invalid VKD3D notices")
        from renderer.build import read

        names = """MODIFIED.txt dxbc/LICENSE dxil/LICENSE.MIT dxspv/LICENSE
            dxspv/LICENSES/CC-BY-4.0.txt dxspv/LICENSES/MIT.txt glslang/LICENSE.txt
            llvm-mingw/LICENSE.TXT spirv/LICENSE spirv/LICENSES/CC-BY-4.0.txt
            spirv/LICENSES/MIT.txt spirv-tools/LICENSE veneer/LICENSE vkd3d/AUTHORS
            vkd3d/COPYING vkd3d/LICENSE vulkan/LICENSE.md vulkan/LICENSES/Apache-2.0.txt
            vulkan/LICENSES/MIT.txt""".split()
        files = {name: read(root / name, limit=65536) for name in names}
        sums = "".join(f"{sha(files[n])}  {n}\n" for n in sorted(files))
        require(sha(sums.encode("ascii")) == "b148572748ca454d30b802eba683c6056a8211fe18cf606b13c6f4b3259f7cc2",
                "incomplete or changed VKD3D notices")
        if self.c_notice is not None:
            files["TOPOLOGY-C.txt"] = read(root / "TOPOLOGY-C.txt", limit=65536)
            require(files["TOPOLOGY-C.txt"] == self.c_notice, "changed C topology notice")
        for name, data in files.items():
            write(library / "notices/vkd3d-proton" / name, data)

    def dxvk_notices(self, library):
        # Read only the notices inside the recipe-pinned PE32 archive. The
        # loose x32 DLLs are authorized independently by components.json.
        from dxvk.build import ARCHIVE_SHA, VERSION
        from renderer.build import read
        import io
        import tarfile

        root = self.engines["d3d11.dll"].parent.parent
        data = read(root / f"dxvk-{VERSION}-x32.tar.gz", limit=4 << 20)
        require(sha(data) == ARCHIVE_SHA, "wrong DXVK notice package")
        names = """CW-MODIFIED.txt LICENSE licenses/libdisplay-info-LICENSE
            licenses/llvm-mingw.txt licenses/spirv-LICENSE licenses/vulkan-Apache-2.0.txt
            licenses/vulkan-LICENSE.md licenses/vulkan-MIT.txt""".split()
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
            for name in names:
                entry = archive.getmember("dxvk-2.6/" + name)
                require(entry.isfile() and 0 < entry.size <= 65536, "invalid DXVK notice")
                write(library / "notices/dxvk-x32" / name, archive.extractfile(entry).read())

    def use_composition(self, root, library):
        # The kit can contain PE32 and PE32+ DXGI at the same time. Keep the
        # latter distinct until installation in the x64 app's private directory.
        from renderer.build import read

        dev = private_root(self.root)
        require(private_root(root) == dev and private_root(root / "notices") == dev,
                "invalid DX12 composition output")
        self.composition = self.pins["composition"]
        for name, pin in self.composition.items():
            path = root / ("dxgi.dll" if name == "dxgi64.dll" else name)
            with self.checked(path, pin):
                self.engines[name] = path
        for name, digest in self.pins["composition_notices"].items():
            data = read(root / "notices" / name, limit=65536)
            require(sha(data) == digest, "changed DX12 composition notice: " + name)
            write(library / "notices/dxgi-x64" / name, data)

    def use_renderer(self, root, library):
        # A renderer/build.py --keep result binds the headers, implementation
        # and provider together. Library bytes still go through stage() pins.
        dev = self.root.stat().st_dev
        require(private_root(root) == private_root(root / "provider") == dev,
                "renderer kit must be on the component volume")
        self.engines["libvirglrenderer.1.dylib"] = root / "libvirglrenderer.1.dylib"
        self.engines["libvulkan.dylib"] = root / "provider/libvulkan.dylib"
        from renderer.build import read

        notice = read(root / "COPYING", limit=65536)
        require(sha(notice) == "3b32caf16e2402c2aff2b716858713f3e1feded85c25e71bf829816ee5009402",
                "wrong virglrenderer license")
        files = {}
        require(private_root(root / "notices") == dev, "invalid renderer notices")
        for path in (root / "notices").rglob("*"):
            if stat.S_ISDIR(path.lstat().st_mode):
                continue
            require(len(files) < 32, "unexpected provider notices")
            files[path.relative_to(root).as_posix()] = read(path, limit=65536)
        sums = "".join(f"{sha(files[n])}  {n}\n" for n in sorted(files))
        require(sha(sums.encode("ascii")) == "ce3d8046325dd199f995ec6531c90283902b2fc640f36a47bf9a218a95a41db4",
                "incomplete or changed vee7 notices")
        write(library / "notices/virglrenderer/COPYING", notice)
        for name, data in files.items():
            write(library / name, data)

    def use_arch(self, root, expected):
        # A developer opts in to their own provision.py result explicitly.
        # The manifest, controller and CLI still pin every final file.
        require(private_root(root) == self.root.stat().st_dev,
                "Arch kit must be on the component volume")
        receipt = root / "arch.json"
        with os.fdopen(os.open(receipt, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as f:
            st = os.fstat(f.fileno())
            require(stat.S_ISREG(st.st_mode) and st.st_nlink == 1 and 0 < st.st_size <= 4096
                    and st.st_uid == os.getuid() and stat.S_IMODE(st.st_mode) == 0o400,
                    "invalid local Arch receipt")
            body = f.read(4097)
        require(sha(body) == expected, "local Arch receipt digest")
        doc = json.loads(body)
        lock = sha((HERE.parent / "arch/packages.lock.json").read_bytes())
        assets = self.pins["assets"]
        files = doc["files"]
        require(doc["schema"] == 1 and doc["packages"] == lock and isinstance(files, dict)
                and set(files) == {"base.ext4", "Image", "g0-initramfs.img"}
                and files["Image"] == assets["runtime/Image"], "incorrect Arch profile")
        for name, pin in files.items():
            require(isinstance(pin, list) and len(pin) == 2 and type(pin[0]) is int
                    and isinstance(pin[1], str) and len(pin[1]) == 64
                    and all(c in "0123456789abcdef" for c in pin[1]), "invalid Arch member")
        require(files["base.ext4"][0] == 8 << 30 and 0 < files["g0-initramfs.img"][0] <= 128 << 20,
                "guest disk or initramfs out of range")
        for name, pin in files.items():
            self.engines[name] = root / name
            assets["runtime/" + name] = pin

    @contextmanager
    def checked(self, source, pin):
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
            yield fd, src
            after = os.fstat(fd)
            # A first APFS clone may trim unused preallocation on a newly
            # published archive. Rehash that case only, never a sparse disk
            # or a changed identity, mode, size or timestamp.
            if (src.st_blocks > after.st_blocks and after.st_blocks * 512 >= src.st_size
                    and snapshot(after) == dict(token, allocated_blocks_512=after.st_blocks)):
                token = snapshot(after)
                f.seek(0)
                require(hashlib.file_digest(f, "sha256").hexdigest() == pin[1],
                        "component digest after clone: " + source.name)
                after = os.fstat(fd)
            require(after.st_nlink == 1 and after.st_uid == src.st_uid
                    and snapshot(after) == token == snapshot(source.lstat()),
                    "source component changed during use: " + source.name)
            self.verified[source] = token, pin

    def stage(self, path, pin, mode=0o400):
        if self.build_layout:
            require(path.name in self.engines, "missing build output: " + path.name)
        source = self.engines.get(path.name, self.root / path.name)
        path.parent.mkdir(parents=True, exist_ok=True)
        with self.checked(source, pin) as (fd, src):
            # AT_FDCWD is -2 on Darwin; absolute destination, never a copy fallback.
            if LIBC.fclonefileat(fd, -2, bytes(path), 0) != 0:
                raise OSError(ctypes.get_errno(), "APFS clone failed: " + source.name)
            path.chmod(mode)
            dst = path.lstat()
            require(dst.st_dev == src.st_dev and dst.st_ino != src.st_ino
                    and dst.st_size == src.st_size and dst.st_nlink == 1
                    and stat.S_ISREG(dst.st_mode) and stat.S_IMODE(dst.st_mode) == mode,
                    "unexpected cloned component identity, size or mode: " + source.name)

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

    def manifest(self, generation, assets, api, wow, topology, *, standalone=False):
        import guest_sources

        ready = generation / api / "FTEReady"
        dx12 = api == "dx12"
        composition = self.composition if dx12 else None
        scripts = guest_sources.scripts(dx12, composition=composition)
        addons = dict(self.pins["session"])
        extra = {}
        if dx12:
            addons.update(self.pins["dx12"])
            if composition:
                addons.update(composition)
            if topology:
                old = addons["d3d12core.dll"][1]
                addons.update(self.topology)
                require(scripts["payload.py"].count(old) == 1, "DX12 pin layout changed")
                scripts["payload.py"] = scripts["payload.py"].replace(old, addons["d3d12core.dll"][1])
        if wow:
            import guest_wow64
            require(not dx12, "WoW64 is a separate DX11 generation")
            scripts = guest_wow64.scripts(catalog=not standalone)
            addons.update(self.pins["wow64"])
            extra.update(target="i386")
            if not standalone:
                extra.update(catalog="heaven-4.0", catalog_digest=guest_wow64.INVENTORY)
        # Only a freshly built, paired host can accept the save device.
        # Historical prebuilt engines and catalog benchmarks stay temporary.
        if "g2-host" in self.engines and (not wow or standalone):
            require("CWI1" in scripts["payload.py"] and "cw.saves=v1" in scripts["umu.sh"],
                    "local save guest protocol missing")
            extra["save_exchange"] = "CWI1/CWO1"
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
                   dxvk="v2.6-cwq1" if wow else ("v2.6-cwcomp1" if composition else "2.6.0"),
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
        exe = build_controller(kit, spec, len(assets), sums.count("\n"), dx12, wow, self.shared_frames,
                               composition=bool(composition), standalone=standalone)
        return f"{api} {len(exe)} {sha(exe)} {len(spec)} {sha(spec)}"

    def generation(self, library, wow, topology, *, standalone=False):
        # Never run a user-selected EXE on a catalog controller or vice versa.
        require(not standalone or wow, "standalone x86 needs the i386 runtime")
        name, pinfile = (("LocalX86", "x86.pins") if standalone else
                         ("LocalWow64", "wow64.pins") if wow else ("LocalSession", "session.pins"))
        root = library / name
        assets = self.assets(root / "assets")
        pins = [self.manifest(root, assets, api, wow, topology, standalone=standalone)
                for api in (("dx11",) if wow else ("dx11", "dx12"))]
        ident = name + "-" + sha("\n".join(pins).encode("ascii"))[:16]
        root.rename(library / ident)
        write(library / pinfile,
              ("\n".join(["CWAPP1 " + ident, *pins]) + "\n").encode("ascii"))


def build_controller(kit, spec, sources, count, dx12, wow, shared_frames=False, *, composition=False,
                     standalone=False):
    exe = kit / "cw-fte"
    flags = ["-target", "arm64-apple-macos14", "-O2", "-fno-modules", "-Wall", "-Wextra",
             "-Werror", "-Wno-deprecated-declarations", "-fobjc-arc", "-fblocks",
             f'-DCW_SEAL="{sha(spec)}"', f"-DCW_LENGTH={len(spec)}", f"-DCW_SOURCE_COUNT={sources}",
             f"-DCW_DX12={int(dx12)}", f"-DCW_I386={int(wow)}", f"-DREADY_COUNT={count}",
             f"-DCW_I386_GENERAL={int(standalone)}",
             f"-DCW_GAME_SLOT={int(shared_frames)}",
             f"-DCW_COMPOSITION={int(composition)}",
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


def preview(work, library, cache, wow, surface, *, tools_pin=None, offline=False):
    """Build a private, movable folder, never a public release or global installation."""
    from engine import cargo_environment

    root = HERE.parents[2]
    target = cache / "preview"
    target.mkdir(mode=0o700, exist_ok=True)
    private_root(target)
    env = dict(cargo_environment(offline), TMPDIR=str(work), CARGO_TARGET_DIR=str(target),
               CARGO_INCREMENTAL="0", CLANG_MODULE_CACHE_PATH=str(target / "clang-cache"),
               SWIFT_MODULE_CACHE_PATH=str(target / "swift-cache"),
               COCOA_WAY_SESSION_PINFILE=str(library / "session.pins"))
    env.pop("COCOA_WAY_AETHC_CORE", None)
    env.pop("COCOA_WAY_WOW64_PINFILE", None)
    env.pop("COCOA_WAY_X86_PINFILE", None)
    env.pop("COCOA_WAY_WINDOWS_TOOLS_SHA256", None)
    if tools_pin:
        env["COCOA_WAY_WINDOWS_TOOLS_SHA256"] = tools_pin
    if wow:
        env["COCOA_WAY_WOW64_PINFILE"] = str(library / "wow64.pins")
        env["COCOA_WAY_X86_PINFILE"] = str(library / "x86.pins")
    subprocess.run(["cargo", "build", "--release", "--locked", "--offline", "--bins", "-j", "3"],
                   env=env, cwd=root, check=True, timeout=1800)
    app = library.parent / "Cocoa-Way.app"
    subprocess.run([sys.executable, "-IBS", "scripts/supplychain-bundle.py", "--cargo-release",
                    target / "release", "--developer-preview", *surface, app], cwd=root, env=env, check=True, timeout=600)
    # Use a private empty home: an existing selection would hide a packaging error.
    home = work / "check"
    home.mkdir(mode=0o700)
    ctl = app / "Contents/MacOS/cocoa-wayctl"
    check_env = dict(HOME=str(home), TMPDIR=str(home), PATH="/usr/bin:/bin")
    plan = subprocess.check_output([ctl, "--json", "machine-plan", "windows-hvf"], cwd="/",
                                   timeout=30, env=check_env)
    tools = json.loads(plan)["data"]["profiles"][0]["guest_diagnostics"]["tools_iso"]
    require(tools["paired_build"] == bool(tools_pin), "wrong Windows tools binding")
    raw = subprocess.check_output([ctl, "--json", "app-preview"], cwd="/", timeout=30, env=check_env)
    state = json.loads(raw)["data"]
    require(not state["vm_started"] and not state["library"]["user_selected"]
            and state["library"]["paired_directory"] == library.name
            and state["library"]["readiness"] == "ready_for_validation"
            and all(state["session"][api]["pinned_entry"] for api in ("dx11", "dx12"))
            and state["session"]["x86_dx11"]["pinned_entry"] == wow
            and state["catalog"]["heaven-4.0"]["pinned_entry"] == wow, "unpaired app or runtime")


def select_builds(args):
    root = args.build_root
    if root is None:
        require(not args.include_composition, "--include-composition requires --build-root")
        return
    require(not any((args.arch_kit, args.renderer_kit, args.virgl_headers, args.surface_kit,
                     args.wow64_builds, args.composition_build)),
            "use --guest-builds instead of --build-root for custom component paths")
    private_root(root)
    args.guest_builds = [root / name for name in ("umu", "wayland", "wayland-data", "vkd3d")]
    args.arch_kit = root / "arch"
    args.renderer_kit = root / "renderer"
    # Do not change the paired runtime simply because optional outputs exist.
    if args.include_wow64:
        args.wow64_builds = [root / name for name in ("wow64", "wine32", "dxvk")]
    if args.include_composition:
        args.composition_build = root / "composition"
    if args.surface_kit_sha256 is not None:
        args.surface_kit = root / "surface"


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cargo = runpy.run_path(str(HERE.parents[2] / "scripts/cargo_sources.py"))
    cargo["arguments"](parser)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--components", type=Path, help="existing flat component directory")
    source.add_argument("--build-root", type=Path,
                        help="parent of arch, renderer, umu, wayland, wayland-data and vkd3d outputs; "
                             "add wow64/wine32/dxvk with --include-wow64, surface with --surface-kit-sha256")
    parser.add_argument("--include-composition", action="store_true",
                        help="use the composition output under --build-root for single-window DX12")
    source.add_argument("--guest-builds", type=Path, nargs=4, metavar=("UMU", "WAYLAND", "DATA", "VKD3D"),
                        help="use four local build outputs directly (defaults to --topology)")
    parser.add_argument("--wow64-builds", type=Path, nargs=3, metavar=("WOW64", "WINE32", "DXVK"),
                        help="add PE32 outputs to --guest-builds (includes --include-wow64)")
    parser.add_argument("--composition-build", type=Path,
                        help="optional sealed x64 DXGI and single-window DComp build for DX12")
    parser.add_argument("--destination", type=Path, required=True, help="new app library, must not exist")
    parser.add_argument("--include-wow64", action="store_true", help="bind separate PE32 DX11 and catalog sessions")
    parser.add_argument("--arch-kit", type=Path, help="local provision.py output instead of the older fixed disk")
    parser.add_argument("--arch-sha256", help="approved SHA-256 of your provision.py arch.json")
    parser.add_argument("--preview-app", action="store_true",
                        help="also build the bound Cocoa-Way.app beside Cocoa-Way Runtime")
    parser.add_argument("--installer", action="store_true",
                        help="also include a standalone, local Developer Preview setup ZIP (needs --preview-app)")
    parser.add_argument("--windows-tools", action="store_true",
                        help="also build the Windows ARM64 diagnostics CD offline (needs Go and --surface-kit)")
    parser.add_argument("--surface-kit", type=Path, help="trusted interactive ARM64 Linux app window kit")
    parser.add_argument("--surface-kit-sha256", help="approved SHA-256 of the kit.json from build-surface-kit.py")
    topology = parser.add_mutually_exclusive_group()
    topology.add_argument("--topology", action="store_true", help="require the Aether topology D3D12Core")
    topology.add_argument("--topology-c", action="store_true",
                          help="require the pinned C topology D3D12Core with --guest-builds")
    renderer = parser.add_mutually_exclusive_group()
    renderer.add_argument("--renderer-kit", type=Path,
                          help="renderer/build.py --keep directory including vee7 provider and notices")
    renderer.add_argument("--virgl-headers", type=Path,
                          help="instead use matching headers with libraries supplied in --components")
    parser.add_argument("--guest-rustc", type=Path, help="rustc with aarch64-unknown-linux-musl installed")
    parser.add_argument("--aether-sdk", type=Path,
                        help="AetherLang 0.4.1 directory for LLVM kernels (otherwise portable C)")
    parser.add_argument("--engine-cache", type=Path, help="external Cargo/Swift cache directory")
    parser.add_argument("--offline", action="store_true",
                        help="keep all Cargo steps offline (also CARGO_NET_OFFLINE=true); "
                             "requires cached or vendored locked dependencies and local Rust targets")
    parser.add_argument("--fence-wake", action="store_true",
                        help="require a matching renderer/build.py --fence-wake kit for event-driven Venus fences")
    parser.add_argument("--shared-frames", action="store_true",
                        help="build paired game endpoints with a dedicated 9 MiB Venus staging slot")
    parser.add_argument("--lease-layers", action="store_true",
                        help="reuse private, opaque guest snapshots for 1:1 compositions (needs --shared-frames)")
    parser.add_argument("--linear-frames", action="store_true",
                        help="try direct Metal sampling of immutable full snapshots (needs --shared-frames)")
    args = parser.parse_args()
    select_builds(args)
    require(not args.topology_c or args.guest_builds, "--topology-c requires --guest-builds")
    require(not args.lease_layers or args.shared_frames, "--lease-layers requires --shared-frames")
    require(not args.linear_frames or args.shared_frames, "--linear-frames requires --shared-frames")
    require(not args.wow64_builds or args.guest_builds, "--wow64-builds requires --guest-builds")
    require(not args.composition_build or args.guest_builds, "--composition-build requires --guest-builds")
    if args.guest_builds:
        require(args.renderer_kit and args.arch_kit, "--guest-builds needs --renderer-kit and --arch-kit")
        require(not args.include_wow64 or args.wow64_builds,
                "supply --wow64-builds with --guest-builds for PE32")
        args.topology = True
        args.include_wow64 = bool(args.wow64_builds)
        args.components = args.guest_builds[0]
    require((args.arch_kit is None) == (args.arch_sha256 is None), "supply both Arch kit and receipt digest")
    require(not args.fence_wake or args.renderer_kit, "--fence-wake needs a matching --renderer-kit")
    headers = args.renderer_kit or args.virgl_headers
    require(not args.preview_app or headers, "paired preview requires renderer inputs")
    require(headers or not args.cargo_sources, "--cargo-sources requires an engine build")
    require(headers or not (args.shared_frames or args.aether_sdk or args.engine_cache or args.guest_rustc),
            "engine options require --renderer-kit or --virgl-headers")
    require(platform.system() == "Darwin" and platform.machine() == "arm64" and os.getuid()
            and os.getuid() == os.geteuid(), "use an unprivileged Apple Silicon Mac")
    os.umask(0o077)
    sys.path.insert(0, str(HERE))
    components = Components(args.components, shared_frames=args.shared_frames, topology_c=args.topology_c)
    dst = args.destination
    require(dst.name not in ("", ".", "..") and not os.path.lexists(dst), "choose a new destination")
    require(external(dst.parent) == private_root(args.components), "use the same external APFS volume")
    parent = dst.parent.stat()
    require((args.surface_kit is None) == (args.surface_kit_sha256 is None),
            "supply both the surface kit and its receipt digest")
    require(not args.installer or args.preview_app, "--installer requires --preview-app")
    require(not args.windows_tools or args.surface_kit, "--windows-tools requires a paired --surface-kit")
    surface = []
    if args.surface_kit is not None:
        require(args.preview_app, "a surface kit requires --preview-app")
        require(private_root(args.surface_kit) == dst.parent.stat().st_dev,
                "keep the surface kit on the same external volume")
        # Fail before staging a VM disk. The bundle verifier checks again on
        # the copied files and probes the signed helper before publication.
        bundle = runpy.run_path(str(HERE.parents[2] / "scripts/supplychain-bundle.py"))
        bundle["load_surface_kit"](args.surface_kit, args.surface_kit_sha256)
        surface = ["--surface-kit", args.surface_kit, "--surface-kit-sha256", args.surface_kit_sha256]
    if args.guest_builds:
        components.use_guest_builds(args.guest_builds, args.wow64_builds)
    if args.arch_kit:
        components.use_arch(args.arch_kit, args.arch_sha256)
    with cargo["selected"](args), tempfile.TemporaryDirectory(dir=dst.parent, prefix=".cw-prepare-") as work:
        product = Path(work) / "product"
        library = product / "Cocoa-Way Runtime" if args.preview_app else product
        tools_pin = None
        if args.windows_tools:
            disc = product / "Cocoa-Way Windows ARM64 Tools.iso"
            product.mkdir(mode=0o700, exist_ok=True)
            subprocess.run([sys.executable, "-IBS", HERE.parents[2] / "scripts/build-windows-tools.py",
                            "--output", disc], check=True, timeout=240, stdout=subprocess.DEVNULL)
            tools_pin = sha(disc.read_bytes())
        if args.topology:
            components.topology_notices(library)
        if args.wow64_builds:
            components.dxvk_notices(library)
        if args.composition_build:
            components.use_composition(args.composition_build, library)
        if args.renderer_kit:
            components.use_renderer(args.renderer_kit, library)
        if headers:
            import engine

            cache = args.engine_cache or dst.parent / ".cw-game-engine-cache"
            cache.mkdir(mode=0o700, exist_ok=True)
            require(private_root(cache) == dst.parent.stat().st_dev and not cache.is_relative_to(dst),
                    "engine cache must be on the destination volume, outside the library")
            tools = args.aether_sdk.resolve(strict=True) if args.aether_sdk else None
            pins = engine.build(Path(work), cache, headers, tools, components, args.guest_rustc,
                                shared_frames=args.shared_frames, offline=args.offline,
                                linear_frames=args.linear_frames, lease_layers=args.lease_layers,
                                preview=args.preview_app, fence_wake=args.fence_wake)
            for name, pin in pins.items():
                components.engines[name] = Path(work) / name
                group = components.pins["session" if name == "cw-pad" else "assets"]
                targets = [p for p in group if Path(p).name == name]
                require(len(targets) == 1, "missing or ambiguous engine target: " + name)
                group[targets[0]] = pin
        components.generation(library, False, args.topology)
        if args.include_wow64:
            components.generation(library, True, False)
            components.generation(library, True, False, standalone=True)
        if args.preview_app:
            preview(Path(work), library, cache, args.include_wow64, surface,
                    tools_pin=tools_pin, offline=args.offline)
            if args.installer:
                from preview_setup import package
                package(product, Path(work), components.pins["assets"]["runtime/base.ext4"])
        budget(product)
        publish(product, dst, parent)
    runtime = dst / "Cocoa-Way Runtime" if args.preview_app else dst
    print(json.dumps({"library": str(runtime), "boot": False, "session": "session.pins",
                      "fence_wake": args.fence_wake, "shared_frames": args.shared_frames,
                      "topology": ("c" if args.topology_c else "aether") if args.topology else None,
                      "composition": bool(args.composition_build),
                      "linear_frames": args.linear_frames, "lease_layers": args.lease_layers,
                      "wow64": "wow64.pins" if args.include_wow64 else None,
                      "x86": "x86.pins" if args.include_wow64 else None,
                      "windows_tools_sha256": tools_pin, "surface_kit_sha256": args.surface_kit_sha256}))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as exc:
        sys.exit(f"prepare failed: {exc}")
