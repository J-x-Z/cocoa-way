#!/usr/bin/env python3
"""Build the CWNC helper, build the offline renderer or assemble its host. Never boot either."""
import argparse
import ctypes
from hashlib import sha256
import io
import json
import os
from pathlib import Path
import platform
import re
import runpy
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
RUNTIME = ROOT / "scripts/build-winarm-runtime.py"
RUNTIME_SHA = "1197412118e7b62d0dae022e888a9b903d65ed22cfefa20d9f044a58c48fb1c7"
CLOSE = ROOT / "native/hvf/cwn_close"
INPUTS = {
    "media.patch": "4edacc6eb4824d4fc9318b63d84716b77894ab22b32ceb5635a6ed5c8fd17d35",
    "endpoint.c": "3f30424a798c7280c18149580acee78b4dd9140871747f4ec2d52ffc4cba2be4",
    "gpu_lab.rs": "15047a26f5c64ada3501463104c30e72bcee1caa84865167f53a05796a72e5be",
    "gpu_port.rs": "6b1569235d362620cc782511002af7fed26bb5a025d563d14e8f0fbfa567a1bc",
    "vmm.patch": "3770a574ae537db31a8033ab75f6b6c4f0621d5b024089aa376b5f67a48b9dc4",
    "renderer.patch": "70d58ff930883fd20ad9b78ae8cfaa1fd082e93a8d0ec4bd652906c0b6af018b",
    "agent-slim.patch": "3ce6a43dd862b2f145012ff0e233ff46752a952c57453ccc0dc4d967e4dcd90a",
}
VIRGL = "libvirglrenderer.1.dylib"
VIRGL_PIN = "f97c9801da38729a5652d0bce0323f8be2fed944d79da46ecceb00e3fe46a72e"
FRAMEWORKS = "@executable_path/../Frameworks"
# Separate offline build inputs. Neither package is an approved boot image.
SOURCE_CLIENT = "f53fd1a557f8bbdccce9e270caf2757050d670edef71798d89b2ca9bcd727e41"
SIGNED_CLIENT = "d9a5a5f1d45699de37208937fe557914f973f4b39363784dfe928f2574a9c02c"
SOURCE_TPM = "7a73a74e09199ea4604de8985700e05fd3fe1c8adf2ba47895b9a492935af90d"
# git archive --format=tar --prefix=src/ e505c35acb14c782d678617199ea2156289d93dd
BRIDGE_ARCHIVE_SHA = "db839d4e7abb2ee0ae6ec1edfa1e3df86fc2a82e767ea9159e8996878ae09a36"
BRIDGE_ARCHIVE_BYTES = 29276160
BRIDGE_EPOCH = 1798286796
# Independent build identities, not a new session profile. The two Frameworks
# directories have different consumers and must never be merged.
SOURCE_VMM = {
    "Resources/bridge-hvf": "00fdab8ed9eabb0009bd8c2c20729d1af1641517d26bc0219a814e79764a4f24",
    "Frameworks/" + VIRGL: SIGNED_CLIENT,
    "Frameworks/libtpms.0.dylib": SOURCE_TPM,
}
SOURCE_HOST = {
    "MacOS/cocoa-way-neptune-server": "4456deda38c200f98ce5329080c7c8ebf48473ab5f520050a7724c915038d9ba",
    "MacOS/cocoa-way-neptune-sponsor.bundle": "c5a66497d87d015200cf9567c708d43ed0b50034689e6e845cb25a8a678d54db",
    "Frameworks/libcw12.dylib": "faaded70381f093d76a2bb96b27c8bf67030779778b3fd9e1e08c4889b9aac05",
    "Frameworks/libdxmt-native.dylib": "088e417ab59cfafe60b1a91f2d243fcc7f6886eef0eec462b9d07809f6ef6f84",
    "Frameworks/libMoltenVK.dylib": "e21bceade8d0638bb2bc041f3166fbd54da19fa0958d8bbaff584afd7958d542",
}
# Only inputs used by native/graphics. Receipts and notices are not link inputs.
VIRGL_TREE = "5ff62c39f7a6931d248d64823f600fc6e9a7780ce5f1fa9107f7173f3db17b54"
CW12_TREE = "7dcb1fe6e9a093678ff63c8e361829f898dc70d410f0c1cc5e80ebe06efd450c"
BORROW_RECEIPT = "3b88d8021449e3b4f91cfb7f9fb5f24f2688fa301a27d879eb620628e100138e"
BORROW_TREE = "bb4088041d668f1be82e64968b780eb2a323d846cefac5691c29c8fd2fd5d84b"
# A separate offline build identity, never a boot approval.
BORROW_SERVER_SHA = "b16ed4a849e5bf4f578a3b5805cc0e591228162b027cbe8bcf3e7ec3f71ce9e5"
FLOOR = 300 << 30
SCRATCH = 2 << 30


def sources():
    # Use the portable recipe's helper and pins, not its installation build or output.
    if RUNTIME.is_symlink() or sha256(RUNTIME.read_bytes()).hexdigest() != RUNTIME_SHA:
        raise ValueError("portable Windows runtime recipe changed")
    recipe = runpy.run_path(str(RUNTIME))
    paths, w, h = recipe["lab_paths"], recipe["w"], recipe["helper"]()
    w.require(paths.ROOT == ROOT == h["ROOT"] and w.TARGET == ROOT / "target", "wrong HVF source tree")
    common = (("keyboard", "KEY_PATCH_SHA"), ("nvme-setup", "NVME_PATCH"),
              ("readonly-source", "READ_PATCH"), ("input-socket", "INPUT_PATCH"),
              ("frame-notify", "FRAME_PATCH"))
    pins = {ROOT / "native/hvf/patches" / (name + ".patch"): recipe[key] for name, key in common}
    pins.update({CLOSE / name: pin for name, pin in INPUTS.items()})
    for path, pin in pins.items():
        paths.owned(path, ROOT.stat().st_dev, directory=False)
        w.require(h["digest"](path) == pin, "changed CWNC input: " + path.name)
    return paths, w, h, pins


def reserve(target, extra=0):
    if shutil.disk_usage(target).free < FLOOR + extra:
        raise ValueError("CWNC requires a 300 GiB external reserve plus build space")


def environment(paths, w, work, start_gate):
    prefix = paths.brew()
    tools, sdk = paths.xcode()
    for binary in ("cargo", "rustc"):
        paths.installed(prefix, "bin/" + binary, executable=True)
    cache = paths.target_directory(paths.installation("CARGO_HOME"))
    w.require(cache.parent == w.TARGET and cache.name.startswith("cargo-"),
              "use a dedicated offline Cargo cache at target/cargo-*")
    # Import only immutable registry inputs. Cargo's locks, unpacked sources,
    # config, build-script outputs and target state never use the donor cache.
    home = work / "cargo-home"
    (home / "registry").mkdir(parents=True)
    for name in ("index", "cache"):
        (home / "registry" / name).symlink_to(paths.target_directory(cache / "registry" / name))
    if (cache / "git/db").is_dir():
        (home / "git").mkdir()
        (home / "git/db").symlink_to(paths.target_directory(cache / "git/db"))
    flags = [f"-Clinker={tools}/clang", f"--remap-path-prefix={work}=/cocoa-way/build",
             f"--remap-path-prefix={work / 'src'}=/cocoa-way/bridgevm", f"-Lnative={work}"]
    w.require("\x1f" not in str(work) and not any(c in str(work) for c in ":\r\n"), "invalid build path")
    env = dict(PATH=f"{tools}:{prefix}/bin:/usr/bin:/bin", HOME=str(work), TMPDIR=str(work),
               XDG_CACHE_HOME=str(work), DEVELOPER_DIR=str(paths.installation("DEVELOPER_DIR")),
               SDKROOT=str(sdk), XCRUN_NO_CACHE="1", CC=str(tools / "clang"), CXX=str(tools / "clang++"),
               CARGO_HOME=str(home), CARGO_NET_OFFLINE="true", CARGO_INCREMENTAL="0",
               CARGO_PROFILE_RELEASE_DEBUG="0", CARGO_PROFILE_RELEASE_STRIP="debuginfo",
               CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags), BRIDGEVM_VENUS_PREFIX=str(work),
               GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="/dev/null", GIT_OPTIONAL_LOCKS="0",
               GIT_NO_REPLACE_OBJECTS="1", GIT_NO_LAZY_FETCH="1", GIT_CEILING_DIRECTORIES=str(work))
    if start_gate:
        env["CW_NPT_START_GATE"] = "1"
    return env


def check_link(run, otool, path, *, helper):
    # No absolute donor install name, external search root or unshipped library.
    deps = [line.strip().split(" (compatibility version", 1)[0]
            for line in run(otool, "-L", path).splitlines()[1:]]
    virgl = "@rpath/" + VIRGL
    if deps.count(virgl) != 1 or any(dep != virgl and not dep.startswith(("/System/Library/", "/usr/lib/"))
                                      for dep in deps):
        raise ValueError("unexpected CWNC dynamic dependency: " + path.name)
    roots = re.findall(r"^\s*path (.+) \(offset \d+\)$", run(otool, "-l", path), re.M)
    if (helper and FRAMEWORKS not in roots) or any(root not in (FRAMEWORKS, "@loader_path") for root in roots):
        raise ValueError("unexpected CWNC runtime search path: " + path.name)


def cmake_inputs(paths, w, build, mvk, *, borrow_settings=None):
    # Read configuration as data only. Never execute cmake_install.cmake.
    cache = paths.target_directory(build) / "CMakeCache.txt"
    w.require(w.node(cache).st_size <= 1 << 20, "oversized CMake cache")
    config = {}
    for key, value in re.findall(r"^([A-Z0-9_]+):[A-Z_]+=(.*)$", cache.read_text(), re.M):
        w.require(key not in config, "duplicate CMake setting: " + key)
        config[key] = value
    expected = dict(CMAKE_PROJECT_NAME="cocoa_way_graphics", CMAKE_CACHEFILE_DIR=str(build),
                    CMAKE_HOME_DIRECTORY=str(ROOT / "native/graphics"), CW_GRAPHICS_APPLE="ON",
                    CW_NEPTUNE_HOST="ON", CW_NEPTUNE_VIRGL="ON", CW_NEPTUNE_WINDOW="ON",
                    CW_NPT_START_GATE="ON", CW_NEPTUNE_BORROW_RT="ON" if borrow_settings else "OFF",
                    CW_NEPTUNE_MVK_DIR=str(mvk.parent))
    if borrow_settings:
        expected.update({key: str(value) for key, value in borrow_settings.items()})
    else:
        w.require(not config.get("CW_NEPTUNE_BORROW_DIR"), "unexpected borrow root in stock build")
    for key, value in expected.items():
        w.require(config.get(key) == value, "wrong Neptune CMake setting: " + key)
    cw12, dxmt, virgl, src = (paths.target_directory(Path(config[k])) for k in
                             ("CW_NEPTUNE_CW12_DIR", "CW_NEPTUNE_DXMT_DIR",
                              "CW_VIRGL_BUILD_DIR", "CW_VIRGL_SOURCE_DIR"))
    static = borrow_settings["CW_NEPTUNE_BORROW_DIR"] / "lib" if borrow_settings else cw12
    w.require(virgl.name == "build" and src == virgl.parent / "virgl"
              and config["CW_VKD3D_LIBRARY_DIR"] == str(static), "mixed Neptune build roots")
    w.pinned(paths.target_directory(virgl / "src") / VIRGL, VIRGL, expected=SOURCE_CLIENT)
    return {"MacOS/cocoa-way-neptune-server": build / "cocoa-way-neptune-server",
            "MacOS/cocoa-way-neptune-sponsor.bundle": build / "cocoa-way-neptune-sponsor.bundle",
            "Frameworks/libcw12.dylib": cw12 / "libcw12.dylib",
            "Frameworks/libdxmt-native.dylib": dxmt / "libdxmt-native.dylib",
            "Frameworks/libMoltenVK.dylib": mvk}


def check_offline_links(paths, w, work, host, contents):
    tools, _ = paths.xcode()
    developer = paths.installation("DEVELOPER_DIR")
    otool = paths.installed(developer, tools.relative_to(developer) / "otool", executable=True)
    env = dict(PATH="/usr/bin:/bin", HOME=str(work), TMPDIR=str(work), LC_ALL="C", XCRUN_NO_CACHE="1")
    sandbox = paths.sandbox(work)

    def run(*cmd):
        return subprocess.check_output([*sandbox, *cmd], cwd=work, env=env, timeout=20, text=True)

    for name in SOURCE_VMM:
        run("/usr/bin/codesign", "--verify", "--strict", contents / name)
    check_link(run, otool, contents / w.HELPER, helper=True)
    check_link(run, otool, contents / "Frameworks" / VIRGL, helper=False)
    crypto = w.crypto_library()
    cellar = paths.brew() / "Cellar/openssl@4"
    resolved = crypto.resolve(strict=True)
    w.require(resolved.parent.parent.parent == cellar and resolved.parent.name == "lib"
              and resolved.name == crypto.name and resolved.parent.parent.name.startswith("4."),
              "expected Homebrew OpenSSL 4 libcrypto")
    tpm = contents / w.TPMS
    linked = run(otool, "-L", tpm).splitlines()[1:]
    w.require([s.strip().split(" (", 1)[0] for s in linked] ==
              ["@rpath/" + tpm.name, str(crypto), "/usr/lib/libSystem.B.dylib"]
              and "current version 11.3.0)" in linked[0] and "compatibility version 4.0.0," in linked[1]
              and "LC_RPATH" not in run(otool, "-l", tpm), "unexpected libtpms 0.10.3 dependencies")

    for name in SOURCE_HOST:
        path = host / name
        commands = run(otool, "-l", path)
        roots = re.findall(r"^\s*path (.+) \(offset \d+\)$", commands, re.M)
        w.require(roots == ([FRAMEWORKS] if name.endswith("-server") else []),
                  "unexpected renderer RPATH: " + name)
        # -L includes LC_ID_DYLIB for a library. MoltenVK's absolute install
        # name is an ID, not a request to load another Homebrew copy.
        deps = [s.strip().split(" (", 1)[0] for s in run(otool, "-L", path).splitlines()[1:]]
        if path.suffix == ".dylib":
            identity = ("/opt/homebrew/opt/molten-vk/lib/" if path.name == "libMoltenVK.dylib"
                        else "@rpath/") + path.name
            w.require(deps and deps.pop(0) == identity, "unexpected library ID: " + name)
        w.require(deps and all(s.startswith(("/usr/lib/", "/System/Library/")) for s in deps),
                  "unexpected dynamic renderer dependency: " + name)
    return dict(formula="openssl@4", version=resolved.parent.parent.name, library=crypto.name,
                sha256=w.digest(resolved))


def offline_environment():
    # No board, helper build or session imports on either offline path.
    sys.path.insert(0, str(ROOT / "tests/hvf/windows"))
    import lab_paths as paths
    import winarm_lab as w

    w.require(sys.flags.isolated and sys.flags.no_site and sys.dont_write_bytecode
              and not sys.flags.optimize and os.getuid() == os.geteuid() != 0
              and platform.machine() == "arm64" and not any(k.startswith("DYLD_") for k in os.environ),
              "use python3 -IBS as an unprivileged native ARM64 owner without DYLD overrides")
    w.external_volume()
    return paths, w


def moltenvk_input(paths, w, path):
    mvk = path.absolute()
    w.require(mvk.name == "libMoltenVK.dylib", "expected libMoltenVK.dylib")
    if mvk.is_relative_to(w.TARGET):
        paths.target_directory(mvk.parent)
    else:
        w.require(mvk == paths.installed(paths.brew(), "Cellar/molten-vk/1.4.2/lib/" + mvk.name),
                  "expected the local MoltenVK 1.4.2 keg or a private target copy")
    return mvk


def check_projection(paths, w, root, folders, count, pin):
    """Bind both the compiler's header search trees and the actual link objects."""
    h = sha256()
    seen = 0
    for folder in sorted(folders):
        directory = paths.target_directory(root / folder)
        for path in sorted(directory.rglob("*")):
            info = w.node(path, directory=path.is_dir())
            if stat.S_ISDIR(info.st_mode):
                continue
            seen += 1
            w.require(seen <= count and info.st_size <= 32 << 20, "unexpected renderer input")
            h.update(path.relative_to(root).as_posix().encode() + b"\0" + bytes.fromhex(w.digest(path)))
            w.require(w.stamp(info) == w.stamp(path.lstat()), "renderer input changed")
    w.require(seen == count and h.hexdigest() == pin, "unexpected renderer input set: " + root.name)


def check_borrow(paths, w, root):
    paths.target_directory(root)
    w.require({p.name for p in root.iterdir()} == {"include", "lib", "notices", "receipt.json"},
              "unexpected vkd3d-borrow layout")
    w.pinned(root / "receipt.json", "vkd3d-borrow receipt", 4225, expected=BORROW_RECEIPT)
    check_projection(paths, w, root, ("include", "lib", "notices"), 33, BORROW_TREE)
    # The prebuilt resource unit and the host must agree on the private interface.
    for name in ("borrow.h", "scanout.h"):
        path = ROOT / "native/graphics/neptune12" / name
        info = paths.owned(path, ROOT.stat().st_dev, directory=False)
        w.require(w.digest(path) == w.digest(root / "notices" / name) and w.stamp(info) == w.stamp(path.lstat()),
                  "vkd3d-borrow interface mismatch: " + name)


def check_borrow_server(w, path, nm, sandbox, env):
    before = w.node(path)
    w.require(0 < before.st_size <= 32 << 20 and os.access(path, os.X_OK), "invalid borrow server")
    with path.open("rb") as f:
        w.require(w.stamp(before) == w.stamp(os.fstat(f.fileno())), "borrow server replaced")
        header = f.read(16)
    w.require(header[:8] == b"\xcf\xfa\xed\xfe\x0c\x00\x00\x01" and header[12:] == b"\x02\0\0\0",
              "expected an arm64 Mach-O executable")
    names = subprocess.check_output([*sandbox, nm, "-jU", path], stdin=subprocess.DEVNULL,
                                    cwd=path.parent, env=env, text=True, timeout=30).splitlines()
    for symbol in ("_cwsi_committed_image", "_cwsi_allows_export", "_cwsi_export_extent",
                   "_cwn_link_open_gated", "_cwn_virgl_owner_route"):
        w.require(names.count(symbol) == 1, "missing or duplicate private server symbol: " + symbol)
    digest = w.digest(path)
    w.require(w.stamp(before) == w.stamp(w.node(path)), "borrow server changed during inspection")
    w.require(digest == BORROW_SERVER_SHA, "unexpected borrow server digest")
    return digest, w.stamp(before)


def borrow_paths(root):
    return dict(CW_NEPTUNE_BORROW_DIR=root, CW_VKD3D_INCLUDE=root / "include/vkd3d",
                CW_VKD3D_LIBRARY_DIR=root / "lib")


def build_host(args):
    paths, w = offline_environment()
    out = args.build_host.absolute()
    tmp = paths.target_directory(w.TARGET / "tmp")
    w.require(out.parent == tmp and out.name not in ("", ".", "..") and not os.path.lexists(out),
              "expected a new CMake build directory directly under target/tmp")
    reserve(w.TARGET, SCRATCH)
    virgl, cw12, dxmt = (paths.target_directory(p.absolute()) for p in (args.virgl, args.cw12, args.dxmt))
    borrow = getattr(args, "borrow_vkd3d", None)
    if borrow:
        borrow = paths.target_directory(borrow.absolute())
        w.require(args.start_gate and tmp in borrow.parents and borrow not in (cw12, dxmt, virgl),
                  "expected a separate gated vkd3d-borrow build under target/tmp")
    mvk = moltenvk_input(paths, w, args.moltenvk)
    aether = args.aether_sdk.absolute()
    w.require(aether.resolve(strict=True) == aether and aether.is_dir()
              and aether.stat().st_uid in (0, os.geteuid()) and not aether.stat().st_mode & 0o022,
              "expected a trusted, canonical Aether 0.4.1 SDK directory")
    # CMake pins the manifest, compiler, opt and clang before using any of them.
    for name in ("manifest.json", "aethc-core", "llvm/bin/opt", "llvm/bin/clang"):
        paths.installed(aether, name, executable=name != "manifest.json")
    prefix = paths.brew()
    cmake = paths.installed(prefix, "bin/cmake", executable=True)
    ninja = paths.installed(prefix, "bin/ninja", executable=True)
    developer = paths.installation("DEVELOPER_DIR")
    tools, sdk = paths.xcode()
    # Avoid the /usr/bin xcrun shims. Their lookup cache is outside the
    # write-isolated build directory even when TMPDIR is explicitly set.
    ar, ranlib = (paths.installed(developer, (tools / name).relative_to(developer), executable=True)
                  for name in ("ar", "ranlib"))
    for path in (out, virgl, cw12, dxmt, mvk, aether, prefix, developer, borrow):
        w.require(path is None or not any(c in str(path) for c in ":;$\\\r\n"), "invalid CMake path")

    def check_inputs():
        check_projection(paths, w, virgl, ("virgl", "build", "include"), 664, VIRGL_TREE)
        check_projection(paths, w, cw12, ("include", "lib"), 109, CW12_TREE)
        if borrow:
            check_borrow(paths, w, borrow)
        lib = paths.target_directory(dxmt / "lib") / "libdxmt-native.dylib"
        w.pinned(lib, lib.name, expected=SOURCE_HOST["Frameworks/" + lib.name])
        info = mvk.lstat()
        w.require(mvk.resolve(strict=True) == mvk and stat.S_ISREG(info.st_mode) and info.st_nlink == 1
                  and info.st_uid in (0, os.geteuid()) and not info.st_mode & 0o7022
                  and 0 < info.st_size <= 32 << 20 and w.digest(mvk) == SOURCE_HOST["Frameworks/" + mvk.name]
                  and w.stamp(mvk.lstat()) == w.stamp(info), "unexpected MoltenVK library")

    check_inputs()
    settings = dict(CMAKE_MAKE_PROGRAM=ninja, CMAKE_C_COMPILER=tools / "clang",
                    CMAKE_OBJC_COMPILER=tools / "clang", CMAKE_OSX_SYSROOT=sdk,
                    CMAKE_AR=ar, CMAKE_RANLIB=ranlib,
                    CMAKE_OSX_ARCHITECTURES="arm64", CMAKE_OSX_DEPLOYMENT_TARGET="14.0",
                    CW_GRAPHICS_APPLE="ON", CW_NEPTUNE_HOST="ON", CW_NEPTUNE_VIRGL="ON",
                    CW_NEPTUNE_WINDOW="ON", CW_NPT_START_GATE="ON", CW_NEPTUNE_BORROW_RT="OFF",
                    CW_AETHER_ROOT=aether, CW_VIRGL_SOURCE_DIR=virgl / "virgl", CW_VIRGL_BUILD_DIR=virgl / "build",
                    CW_VULKAN_INCLUDE=virgl / "include", CW_VKD3D_INCLUDE=cw12 / "include/vkd3d",
                    CW_DXN_INCLUDE=cw12 / "include", CW_DXMT_NATIVE_INCLUDE=cw12 / "include/native",
                    CW_VKD3D_LIBRARY_DIR=cw12 / "lib", CW_NEPTUNE_CW12_DIR=cw12 / "lib",
                    CW_NEPTUNE_DXMT_DIR=dxmt / "lib", CW_NEPTUNE_MVK_DIR=mvk.parent)
    if borrow:
        settings.update(CW_NEPTUNE_BORROW_RT="ON", **borrow_paths(borrow))
        nm = paths.installed(developer, (tools / "nm").relative_to(developer), executable=True)
    borrow_settings = {k: v for k, v in settings.items() if k.startswith("CW_")} if borrow else None
    # Configure at the final path: relocating a CMake cache invalidates its identity.
    out.mkdir(mode=0o700)
    created = out.lstat()
    try:
        sandbox = paths.sandbox(out)
        with tempfile.TemporaryDirectory(dir=out, prefix=".scratch-") as scratch:
            env = dict(PATH=f"{tools}:/usr/bin:/bin:/usr/sbin:/sbin",
                       DEVELOPER_DIR=str(developer), SDKROOT=str(sdk),
                       LC_ALL="C", HOME=scratch, CFFIXED_USER_HOME=scratch, TMPDIR=scratch,
                       XDG_CACHE_HOME=scratch, CLANG_MODULE_CACHE_PATH=scratch + "/modules",
                       XCRUN_NO_CACHE="1", ZERO_AR_DATE="1")

            def run(*argv):
                subprocess.run([*sandbox, cmake, *argv], cwd=out, env=env,
                               stdin=subprocess.DEVNULL, check=True, timeout=600)

            run("-S", ROOT / "native/graphics", "-B", out, "-G", "Ninja",
                *(f"-D{k}={v}" for k, v in settings.items()))
            outputs = cmake_inputs(paths, w, out, mvk, borrow_settings=borrow_settings)
            run("--build", out, "--parallel", "2", "--target",
                "cocoa_way_neptune_server", "cocoa_way_neptune_sponsor")
            # Report the locally built candidate before strict verification and
            # cleanup. Neither the caller nor a receipt can override its pin.
            candidate = outputs["MacOS/cocoa-way-neptune-server"]
            print("offline server candidate SHA256:", w.digest(candidate), flush=True)
            if borrow:
                server_sha, server_stamp = check_borrow_server(
                    w, outputs["MacOS/cocoa-way-neptune-server"], nm, sandbox, env)
        check_inputs()
        w.require(cmake_inputs(paths, w, out, mvk, borrow_settings=borrow_settings) == outputs,
                  "changed renderer configuration")
        for name, file in outputs.items():
            if name.startswith("MacOS/"):
                if borrow and name == "MacOS/cocoa-way-neptune-server":
                    w.require(w.stamp(w.node(file)) == server_stamp, "borrow candidate changed after inspection")
                else:
                    w.pinned(file, name, expected=SOURCE_HOST[name])
                w.require(os.access(file, os.X_OK), "non-executable renderer output")
        reserve(w.TARGET)
    except BaseException:
        if os.path.samestat(created, out.lstat()):
            shutil.rmtree(out)
        raise
    if borrow:
        print("offline CMake build for --assemble-host --borrow-vkd3d (not boot-authorized):",
              out, "server SHA256", server_sha)
    else:
        print("offline CMake build for --assemble-host (not boot-authorized):", out)


def assemble(args):
    paths, w = offline_environment()
    reserve(w.TARGET, 64 << 20)
    out = args.output.absolute()
    w.require(out.parent == w.TARGET and re.fullmatch(r"neptune-offline-[A-Za-z0-9_-]{1,48}", out.name)
              and not os.path.lexists(out), "expected a fresh target/neptune-offline-NAME")
    contents = paths.target_directory(args.contents.absolute())
    w.require(contents.name == "Contents" and contents.parent.parent == w.TARGET
              and contents.parent.name.startswith("winarm-cwnc-"), "expected source-built VMM Contents")
    for folder, names in (("", {"Resources", "Frameworks"}), ("Resources", {"bridge-hvf"}),
                          ("Frameworks", {VIRGL, Path(w.TPMS).name})):
        root = paths.target_directory(contents / folder)
        w.require({p.name for p in root.iterdir()} == names, "unexpected VMM layout")
    vmm = {n: w.pinned(contents / n, n, expected=h) for n, h in SOURCE_VMM.items()}
    w.require(os.access(contents / w.HELPER, os.X_OK), "non-executable VMM")
    mvk = moltenvk_input(paths, w, args.moltenvk)
    tmp = paths.target_directory(w.TARGET / "tmp")
    borrow = args.borrow_vkd3d
    pins = SOURCE_HOST.copy()
    if borrow:
        borrow = paths.target_directory(borrow.absolute())
        w.require(tmp in borrow.parents, "expected a vkd3d-borrow build under target/tmp")
        check_borrow(paths, w, borrow)
        pins["MacOS/cocoa-way-neptune-server"] = BORROW_SERVER_SHA
    files = cmake_inputs(paths, w, args.assemble_host.absolute(), mvk,
                         borrow_settings=borrow_paths(borrow) if borrow else None)
    with tempfile.TemporaryDirectory(dir=tmp, prefix=".neptune-host-") as scratch:
        work = Path(scratch)
        result = work / "result"
        # Deliberately not target/NAME/MacOS (the old controller's input).
        host = result / "host"
        for name, pin in pins.items():
            src, dst = files[name], host / name
            info = src.lstat()
            w.require(src.resolve(strict=True) == src and stat.S_ISREG(info.st_mode)
                      and info.st_nlink == 1 and info.st_uid in (0, os.geteuid())
                      and not info.st_mode & 0o7022 and 0 < info.st_size <= 32 << 20, "unsafe " + name)
            dst.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
            w.copy_new(src, dst, 0o500)
            w.pinned(dst, name, expected=pin)
        crypto = check_offline_links(paths, w, work, host, contents)
        for name, pin in SOURCE_VMM.items():
            w.require(w.pinned(contents / name, name, expected=pin) == vmm[name], "VMM changed")
        receipt = dict(schema="cw.neptune.offline-host.v1", profile="source-built offline host",
                       boot_authorized=False, executed=False, host=pins, vmm=SOURCE_VMM,
                       moltenvk="1.4.2", openssl=crypto, extra_virgl=False)
        if borrow:
            check_borrow(paths, w, borrow)
            receipt.update(profile="source-built offline CWSCENE pair", borrow_receipt=BORROW_RECEIPT)
        with (result / "receipt.json").open("x") as f:
            json.dump(receipt, f, indent=2, sort_keys=True)
            f.write("\n")
            os.fchmod(f.fileno(), 0o400)
        reserve(w.TARGET)
        rename = ctypes.CDLL(None, use_errno=True).renamex_np
        rename.argtypes = (ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint)
        if rename(bytes(result), bytes(out), 4):  # RENAME_EXCL
            raise OSError(ctypes.get_errno(), "exclusive host publication failed")
    print("source-built offline host (not boot-authorized):", out / "host")


def read_bridge_archive(paths, w, path):
    # Accept an explicit, owner-supplied file on the project volume. Never
    # search for an archive, infer trust from its name or reopen it for tar.
    w.require(path.is_absolute() and ".." not in path.parts, "expected an absolute BridgeVM tar path")
    device = ROOT.stat().st_dev
    paths.owned(path.parent, device)
    before = paths.owned(path, device, directory=False)
    w.require(before.st_size == BRIDGE_ARCHIVE_BYTES, "wrong BridgeVM archive size")
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NONBLOCK | w.NOFOLLOW), "rb") as source:
        opened = os.fstat(source.fileno())
        w.require(os.path.samestat(before, opened) and stat.S_ISREG(opened.st_mode), "replaced BridgeVM archive")
        data = source.read(BRIDGE_ARCHIVE_BYTES + 1)
        w.require(w.stamp(before) == w.stamp(os.fstat(source.fileno()))
                  == w.stamp(paths.owned(path, device, directory=False)), "BridgeVM archive changed")
    w.require(len(data) == BRIDGE_ARCHIVE_BYTES and sha256(data).hexdigest() == BRIDGE_ARCHIVE_SHA,
              "unexpected BridgeVM source archive")
    return data


def bridge_members(w, archive):
    entries = archive.getmembers()
    w.require(len(entries) == 2833 and archive.pax_headers == {"comment": w.REV}
              and entries[0].name == "src" and entries[0].isdir(), "unexpected BridgeVM archive revision or root")
    directories, seen = {""}, set()
    for entry in entries:
        name = entry.name
        parts = name.split("/")
        w.require(parts[0] == "src" and all(p.casefold() not in ("", ".", "..", ".git") for p in parts)
                  and not any(c in name for c in "\\:\r\n\0") and name.casefold() not in seen
                  and name.rpartition("/")[0] in directories, "invalid BridgeVM archive path")
        seen.add(name.casefold())
        w.require(entry.mtime == BRIDGE_EPOCH and not entry.linkname and not entry.issparse()
                  and entry.pax_headers == archive.pax_headers, "invalid BridgeVM member metadata")
        if entry.type == tarfile.DIRTYPE:
            w.require(entry.size == 0 and entry.mode == 0o775, "invalid BridgeVM directory")
            directories.add(name)
        else:
            w.require(entry.type == tarfile.REGTYPE and entry.mode in (0o664, 0o775)
                      and 0 <= entry.size <= BRIDGE_ARCHIVE_BYTES, "invalid BridgeVM file")
    return entries


def unpack_bridge(w, data, work):
    # Validate the whole tree before creating src/. Do not restore archive
    # ownership, group write bits or links, or pass it to a second tar parser.
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:") as archive:
        entries = bridge_members(w, archive)
        for entry in entries:
            dest = work / entry.name
            if entry.isdir():
                dest.mkdir(mode=0o700)
            else:
                with archive.extractfile(entry) as source, dest.open("xb") as out:
                    shutil.copyfileobj(source, out)
                    w.require(out.tell() == entry.size, "short BridgeVM archive member")
                    os.fchmod(out.fileno(), 0o700 if entry.mode & 0o100 else 0o600)
        for entry in reversed(entries):
            os.utime(work / entry.name, (BRIDGE_EPOCH, BRIDGE_EPOCH), follow_symlinks=False)


def build(inputs, bundle, renderer, start_gate, rebuilt_tpm=None, bridge_archive=None):
    paths, w, h, pins = inputs
    w.external_volume()
    reserve(w.TARGET, SCRATCH)
    if bridge_archive is None:
        paths.reference(w.BRIDGE, w.REV)
    else:
        w.require(start_gate and rebuilt_tpm is not None and bundle is None,
                  "BridgeVM source archives require the start-gated source build")
    paths.target_directory(renderer.parent)
    if rebuilt_tpm is None:
        paths.target_directory(bundle)
        w.preflight(bundle)
        tpm, tpm_pin = bundle / w.TPMS, w.PINS[w.TPMS]
        raw_pin = client_pin = VIRGL_PIN
    else:
        w.require(start_gate and bundle is None, "source build requires a gate and no donor")
        paths.target_directory(rebuilt_tpm.parent)
        tpm, tpm_pin = rebuilt_tpm, SOURCE_TPM
        raw_pin, client_pin = SOURCE_CLIENT, SIGNED_CLIENT
    w.pinned(tpm, w.TPMS, expected=tpm_pin)
    w.pinned(renderer, VIRGL, expected=raw_pin)
    scratch = paths.target_directory(w.TARGET / "tmp", create=True)
    with tempfile.TemporaryDirectory(dir=scratch, prefix="winarm-cwnc-") as name:
        work = Path(name)
        if bridge_archive is not None:
            unpack_bridge(w, read_bridge_archive(paths, w, bridge_archive), work)
        env = environment(paths, w, work, start_gate)
        sandbox = paths.sandbox(work)
        # Bypass xcrun shims: their cache is outside the sealed build directory.
        developer = Path(env["DEVELOPER_DIR"])
        git = paths.installed(developer, "usr/bin/git", executable=True)
        tools = Path(env["CC"]).parent.relative_to(developer)
        otool, libtool = (
            paths.installed(developer, tools / name, executable=True)
            for name in ("otool", "libtool")
        )

        def run(*args, cwd=work, seconds=30):
            return h["run"](*sandbox, *args, cwd=cwd, env=env, seconds=seconds)

        lib = work / "lib"
        lib.mkdir()
        w.copy_new(renderer, lib / VIRGL, 0o700)
        w.pinned(lib / VIRGL, VIRGL, expected=raw_pin)
        if rebuilt_tpm is not None:
            # Only sign the private copy. The renderer recipe pins its raw linker output.
            run("/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none",
                "--identifier", "org.cocoaway.preview.virgl", lib / VIRGL)
            w.pinned(lib / VIRGL, VIRGL, expected=client_pin)
        run("/usr/bin/codesign", "--verify", "--strict", lib / VIRGL)
        check_link(run, otool, lib / VIRGL, helper=False)
        (lib / "libvirglrenderer.dylib").symlink_to(VIRGL)

        src = work / "src"
        if bridge_archive is None:
            archive = work / "src.tar"
            env["SOURCE_DATE_EPOCH"] = run(git, "log", "-1", "--format=%ct", w.REV, cwd=w.BRIDGE)
            run(git, "archive", "--prefix=src/", "-o", archive, w.REV, cwd=w.BRIDGE)
            run("/usr/bin/tar", "-xf", archive)
        else:
            env["SOURCE_DATE_EPOCH"] = str(BRIDGE_EPOCH)
        crate = src / "crates/bridgevm-hvf"
        for path, pin in pins.items():
            local = work / path.name
            w.copy_new(path, local)
            w.require(h["digest"](local) == pin, "input changed during staging: " + path.name)
            if path.suffix == ".patch":
                run(git, "apply", "--whitespace=error", local, cwd=src)
        w.copy_new(work / "gpu_lab.rs", crate / "examples/hvf_gic_boot_probe/agent_console/gpu_lab.rs")
        w.copy_new(work / "gpu_port.rs", crate / "src/virtio_console/gpu_port.rs")
        obj = work / "endpoint.o"
        run(env["CC"], "-arch", "arm64", "-Os", "-std=gnu11", "-fno-modules", "-Wall", "-Wextra",
            "-Werror", "-isysroot", env["SDKROOT"], "-c", work / "endpoint.c", "-o", obj)
        run(libtool, "-static", "-o", work / "libcw_cwn_close.a", obj)
        reserve(w.TARGET, SCRATCH)
        out = work / "rust"
        run("cargo", "build", "--locked", "--offline", "--release", "-j2", "-p", "bridgevm-hvf",
            "--example", "hvf_gic_boot_probe", "--features", "venus", "--target-dir", out,
            cwd=src, seconds=900)

        stage = work / "Contents"
        exe = stage / w.HELPER
        exe.parent.mkdir(parents=True)
        (stage / w.TPMS).parent.mkdir()
        w.copy_new(out / "release/examples/hvf_gic_boot_probe", exe, 0o700)
        check_link(run, otool, exe, helper=True)
        w.require(os.fsencode(work) not in exe.read_bytes(), "CWNC helper contains a temporary path")
        shipped = stage / "Frameworks" / VIRGL
        w.copy_new(lib / VIRGL, shipped, 0o700)
        w.pinned(shipped, VIRGL, expected=client_pin)
        staged_tpm = stage / w.TPMS
        w.copy_new(tpm, staged_tpm)
        w.pinned(staged_tpm, w.TPMS, expected=tpm_pin)
        for binary in (shipped, staged_tpm):
            run("/usr/bin/codesign", "--verify", "--strict", binary)
        if rebuilt_tpm is not None:
            deps = [row.strip().split(" (compatibility version", 1)[0]
                    for row in run(otool, "-L", staged_tpm).splitlines()[1:]]
            w.require(deps == ["@rpath/" + staged_tpm.name, str(w.crypto_library()), "/usr/lib/libSystem.B.dylib"]
                      and "LC_RPATH" not in run(otool, "-l", staged_tpm), "unexpected TPM dependencies")
        h["sign"](exe)
        digest = h["digest"](exe)
        if bridge_archive is not None:
            w.require(digest == SOURCE_VMM[w.HELPER], "unexpected source-built CWNC helper")
        reserve(w.TARGET)
        destination = Path(tempfile.mkdtemp(dir=w.TARGET, prefix="winarm-cwnc-")) / "Contents"
        stage.rename(destination)
        print(destination, digest)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("bundle", type=Path, nargs="?", help="local pinned Contents under target/")
    parser.add_argument("--neptune-close", type=Path, metavar="LIBVIRGL", help="pinned arm64 renderer under target/")
    parser.add_argument("--rebuilt-tpm", type=Path, metavar="LIBTPMS",
                        help="offline build with source-built TPM and raw virgl client instead of a donor")
    parser.add_argument("--bridge-archive", type=Path, metavar="SOURCE_TAR",
                        help="pinned BridgeVM git archive instead of a checkout; only with --rebuilt-tpm")
    parser.add_argument("--start-gate", action="store_true", help="require PROBE/READY before allocation")
    parser.add_argument("--check-sources", action="store_true", help="check repository sources only; no build")
    parser.add_argument("--build-host", type=Path, metavar="NEW_CMAKE_BUILD",
                        help="build only the pinned server and sponsor in a new target/tmp child")
    parser.add_argument("--virgl", type=Path, help="output root from native/graphics/deps/virgl/build.py")
    parser.add_argument("--cw12", type=Path, help="output root from native/graphics/deps/build.py cw12")
    parser.add_argument("--borrow-vkd3d", type=Path, metavar="PATH",
                        help="pinned vkd3d-borrow root under target/tmp; specify on both host steps")
    parser.add_argument("--dxmt", type=Path, help="output root from native/graphics/deps/build.py dxmt")
    parser.add_argument("--aether-sdk", type=Path, help="canonical Aether 0.4.1 SDK directory")
    parser.add_argument("--assemble-host", type=Path, metavar="CMAKE_BUILD",
                        help="assemble only the offline renderer from this tree's start-gated CMake build")
    parser.add_argument("--contents", type=Path, help="matching --rebuilt-tpm VMM Contents (verified in place)")
    parser.add_argument("--moltenvk", type=Path, help="pinned 1.4.2 libMoltenVK.dylib used by CMake")
    parser.add_argument("--output", type=Path, help="fresh target/neptune-offline-NAME for assembly only")
    args = parser.parse_args()
    if args.borrow_vkd3d is not None and not (args.build_host or args.assemble_host):
        parser.error("--borrow-vkd3d requires --build-host or --assemble-host")
    renderer = (args.build_host, args.virgl, args.cw12, args.dxmt, args.aether_sdk)
    assembly = (args.assemble_host, args.contents, args.moltenvk, args.output)
    if args.bridge_archive is not None and (any(renderer) or any(assembly) or args.check_sources
            or args.bundle or not args.start_gate or not args.rebuilt_tpm or not args.neptune_close):
        parser.error("--bridge-archive requires --start-gate --rebuilt-tpm --neptune-close only")
    if any(renderer):
        if (not all(renderer) or not args.moltenvk or not args.start_gate or args.bundle or args.neptune_close
                or args.rebuilt_tpm or args.check_sources or args.assemble_host or args.contents or args.output):
            parser.error("renderer build takes only --build-host --virgl --cw12 --dxmt --aether-sdk --moltenvk --start-gate")
    elif any(assembly):
        if (not all(assembly) or not args.start_gate or args.bundle or args.neptune_close
                or args.rebuilt_tpm or args.check_sources):
            parser.error("assembly takes only --assemble-host --contents --moltenvk --output --start-gate")
    elif args.check_sources:
        if args.bundle or args.neptune_close or args.start_gate or args.rebuilt_tpm:
            parser.error("--check-sources takes no build options")
    elif args.rebuilt_tpm is not None:
        if args.bundle or not args.neptune_close or not args.start_gate:
            parser.error("--rebuilt-tpm requires --neptune-close and --start-gate, without a bundle")
    elif not args.bundle or not args.neptune_close:
        parser.error("bundle and --neptune-close are required for a build")
    try:
        if args.build_host:
            os.umask(0o077)
            build_host(args)
            return
        if args.assemble_host:
            os.umask(0o077)
            assemble(args)
            return
        inputs = sources()
        if args.check_sources:
            print(f"portable CWNC sources OK: {len(inputs[3])} pinned inputs")
        else:
            os.umask(0o077)
            build(inputs, args.bundle, args.neptune_close, args.start_gate, args.rebuilt_tpm,
                  bridge_archive=args.bridge_archive)
    except (OSError, ValueError, KeyError, ImportError, tarfile.TarError, subprocess.SubprocessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
