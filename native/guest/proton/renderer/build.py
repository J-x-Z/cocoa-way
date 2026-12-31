#!/usr/bin/env python3
"""Offline arm64 Venus renderer, not a host install or a Vulkan driver build.

Default: check the two source archives and Vulkan-Headers, or check a pinned
vee7 archive on its own. --verify compiles just libvirglrenderer.1.dylib in
disposable scratch. --keep retains the exact component, ABI headers and, with
--provider-archive, the supplied provider and notices. Outputs default to a
new directory in target/tmp. Use --keep --output "$BUILD_ROOT/renderer" for
prepare.py --build-root.
Nothing here runs a renderer, installs dependencies or signs files.
"""
import argparse
from hashlib import sha256
import io
import json
import os
from pathlib import Path
import platform
import runpy
import secrets
import shlex
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile


PROTON = Path(__file__).resolve().parents[1]
SCRATCH = PROTON.parents[2] / "target/tmp"
LIBRARY = "libvirglrenderer.1.dylib"
RENDERER = (2606808, "be1d75a8772080dcfc5b4c94b755a51653479fff56adb47d98d44d839b86acec")
WAKE_RENDERER = (2607048, "10eea79a961afc7f6659cc8385421460d991560aee45488a9a8f9f11bee1042f")
PROVIDER = (10974064, "74c8b777f935ecafb87685bf1de37a95d4cf3cd0fc33a03e8cef3dd8f3ec2447")
# ChromiumOS virglrenderer 1.3.0 (MIT), upstream venus-protocol 1.1.3 (MIT).
VIRGL = "502822354d59757c4b0e0d2c2d6b61ff1a1abd63"
PROTOCOL = "ca19b6358d7cc491bc3e4de76f04c6700876a8fa"
ARCHIVES = {
    "virglrenderer-" + VIRGL[:8] + ".tar.gz":
        (1094350, "a239e7501a48ae914d37e4628da2167b42c46c50da9510282b2bc76b0ea9fc1d"),
    "venus-protocol-" + PROTOCOL[:8] + ".tar.gz":
        (563882, "ece298cfa49a869c61ad97ff327825f8a5e95fda15068648c50a0ee3deaa77ab"),
}
HEADERS = {
    "virglrenderer.h": "0b39479c6dbad50d0b94adbd681e124d3c1a77cb0560309ed493241644730cf8",
    "venus_hw.h": "7bc1a8195294d681f4081719e7c4dfea396765e82b5583a2471fad9705aab64e",
    "virgl-version.h": "bea8c6c3b5f6509840d7365bfd0a6bb1d9671118e38da04464a419372faa97fb",
}
VK_HEADERS = "227d0423c96755dcb10da4d56e39c5277d8a38078a0be6b587f44efd628c0382"
VEE_SUMS = "42408e5ac031092b6ef9a02f289b365c58aebcb9622a48b8eed30b8180b0ae3a"
VEE_RELEASE = "qemu-11.1.4-vee7"
VEE_FILE = "qemu-system-aarch64-darwin-arm64.tar.gz"
VEE_ARCHIVE = (38053585, "316eee6b97b65fb95890b0772af814ea492c8c6305e5c1b8458cba38cba27082")
VEE_MEMBER = "lib/libMoltenVK.dylib"
PROVIDER_FILE = "provider/libvulkan.dylib"


def require(ok, why):
    if not ok:
        raise ValueError(why)


def read(path, *, limit=16 << 20):
    st = path.lstat()
    require(stat.S_ISREG(st.st_mode) and path.resolve(strict=True) == path
            and 0 < st.st_size <= limit, "unexpected input: " + path.name)
    with path.open("rb") as f:
        return f.read(limit + 1)


def pinned(path, pin):
    size, digest = pin
    data = read(path, limit=size)
    require(len(data) == size and sha256(data).hexdigest() == digest, "wrong input: " + path.name)
    return data


def check_headers(include):
    files = {}
    for folder in ("vk_video", "vulkan"):
        directory = include / folder
        require(directory.resolve(strict=True) == directory, "redirected Vulkan-Headers directory")
        for path in directory.iterdir():
            require(len(files) < 50, "unexpected Vulkan-Headers inventory")
            files[folder + "/" + path.name] = sha256(read(path)).hexdigest()
    manifest = json.dumps(files, sort_keys=True, separators=(",", ":")).encode("ascii")
    require(len(files) == 50 and sha256(manifest).hexdigest() == VK_HEADERS, "need Vulkan-Headers 1.4.363.0")


def check_provider(package):
    # vee7 ships a universal MoltenVK image, not the system Vulkan loader.
    # Validate original notices and 19 patches in place; never repackage it.
    sums = read(package / "SHA256SUMS", limit=16384)
    require(sha256(sums).hexdigest() == VEE_SUMS, "wrong vee7 manifest")
    lib = package / "lib"
    require(lib.resolve(strict=True) == lib and {p.name for p in lib.iterdir()} ==
            {"libMoltenVK.dylib", "libvulkan.dylib", "libvulkan.1.dylib"}, "unexpected vee7 library inventory")
    for line in sums.decode("ascii").splitlines():
        digest, name = line.split("  ")
        path = package / name
        if name in ("lib/libvulkan.dylib", "lib/libvulkan.1.dylib"):
            require(path.is_symlink() and os.readlink(path) == "libMoltenVK.dylib"
                    and digest == PROVIDER[1], "wrong Vulkan alias")
        elif name == "lib/libMoltenVK.dylib":
            pinned(path, PROVIDER)
        else:
            require(sha256(read(path)).hexdigest() == digest, "wrong vee7 input: " + name)


def provider_archive(path):
    """Trust only the original release bytes. Never extract a tar pathname or follow its links."""
    require(path.name == VEE_FILE, "expected " + VEE_FILE)
    package = pinned(path.absolute(), VEE_ARCHIVE)
    files = {}
    with tarfile.open(fileobj=io.BytesIO(package), mode="r|gz") as archive:
        for member in archive:
            name = member.name
            if name == VEE_MEMBER:
                target = PROVIDER_FILE
                require(member.size == PROVIDER[0], "wrong MoltenVK size")
            elif name == "share/licenses/THIRD-PARTY.md" or name.startswith("share/licenses/MoltenVK/"):
                if member.isdir():
                    continue
                relative = name.removeprefix("share/licenses/")
                require(0 < member.size <= 65536 and Path(relative).as_posix() == relative
                        and ".." not in Path(relative).parts, "invalid vee7 notice")
                target = "notices/" + relative
            else:
                continue
            require(member.isfile() and target not in files, "expected unique regular vee7 member")
            with archive.extractfile(member) as f:
                files[target] = f.read(member.size)
            require(len(files[target]) == member.size, "short vee7 member")

    require(PROVIDER_FILE in files and sha256(files[PROVIDER_FILE]).hexdigest() == PROVIDER[1],
            "wrong vee7 MoltenVK digest")
    require(len(files) == 32 and "notices/THIRD-PARTY.md" in files and "notices/MoltenVK/LICENSE" in files
            and sum(n.startswith("notices/MoltenVK/patches/") for n in files) == 19, "incomplete vee7 notices")
    source = dict(version=VEE_RELEASE, archive=VEE_FILE, bytes=VEE_ARCHIVE[0], sha256=VEE_ARCHIVE[1],
                  url=f"https://github.com/Benehiko/vee/releases/download/{VEE_RELEASE}/{VEE_FILE}",
                  provider=dict(member=VEE_MEMBER, output=PROVIDER_FILE, bytes=PROVIDER[0], sha256=PROVIDER[1]))
    files["notices/source.json"] = (json.dumps(source, indent=2, sort_keys=True) + "\n").encode("ascii")
    return files


def stage_provider(staged, files):
    for name, data in files.items():
        path = staged / name
        path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        with path.open("xb") as f:
            f.write(data)
        path.chmod(0o500 if name == PROVIDER_FILE else 0o400)
    pinned(staged / PROVIDER_FILE, PROVIDER)


def unpack(archives, work):
    # Verify compressed bytes before interpreting any names. The two upstream
    # .clang-format symlinks are not inputs to Meson or to the generators.
    src = work / "deps" / ("virglrenderer-" + VIRGL[:8])
    protocol = src / "subprojects/venus-protocol-1.1.3"
    for data, dest in zip(archives, (src, protocol.parent), strict=True):
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
            items = [item for item in archive if item.isfile() or item.isdir()]
            archive.extractall(dest, members=items, filter="data")
    # GitLab adds one revision directory; ChromiumOS has none.
    (protocol.parent / ("venus-protocol-" + PROTOCOL)).rename(protocol)
    return src


def attach_wake(src):
    # Only the pinned in-process thread renderer shares these notices with
    # the calling shim. Do not touch the public virgl or guest ABI.
    native = PROTON.parents[1] / "graphics/venus/darwin"
    for name in ("VenusWake.h", "VenusWake.inc"):
        (src / "server" / name).write_bytes(read(native / name, limit=16384))
    target = src / "server/render_state.c"
    unit = target.read_text()
    changes = (('#include "vkr_renderer.h"', '#include "VenusWake.inc"'),
               ('render_context_update_timeline(ctx, ring_idx, seqno);',
                '   cw_venus_notify(ctx_id, ring_idx);'))
    for anchor, addition in changes:
        require(unit.count(anchor) == 1, "wrong virgl timeline source")
        unit = unit.replace(anchor, anchor + "\n" + addition)
    target.write_text(unit)


def build(work, src, include, jobs):
    developer = Path(os.environ.get("DEVELOPER_DIR", ""))
    brew = Path(os.environ.get("HOMEBREW_PREFIX", ""))
    require(developer.is_absolute() and brew.is_absolute(), "set DEVELOPER_DIR and HOMEBREW_PREFIX")
    xcode = developer / "Toolchains/XcodeDefault.xctoolchain/usr/bin"
    sdk = developer / "Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk"
    require(xcode.is_dir() and sdk.is_dir(), "select Xcode 27")
    # vcs_tag normally inherits the enclosing project's Git ID for a comment.
    # Force its documented release fallback, without accessing a repository.
    tools = work / "tools"
    tools.mkdir()
    (tools / "git").symlink_to("/usr/bin/false")
    search = [tools, xcode, brew / "opt/python@3.14/bin", brew / "opt/meson/bin",
              brew / "opt/ninja/bin", Path("/bin")]
    require(all(p.is_dir() and os.pathsep not in str(p) for p in search), "missing or ambiguous tool path")
    flags = shlex.quote("-I" + str(include))
    env = dict(PATH=os.pathsep.join(map(str, search)), HOME=str(work), TMPDIR=str(work),
               DEVELOPER_DIR=str(developer), SDKROOT=str(sdk), MACOSX_DEPLOYMENT_TARGET="27.0",
               XDG_CACHE_HOME=str(work / "cache"), CLANG_MODULE_CACHE_PATH=str(work / "modules"),
               PYTHONDONTWRITEBYTECODE="1", PYTHONNOUSERSITE="1", XCRUN_NO_CACHE="1", LC_ALL="C",
               CFLAGS=flags, OBJCFLAGS=flags)
    profile = ('(version 1)(allow default)(deny network*)(deny file-write*)'
               '(allow file-write* (subpath (param "WORK")) (literal "/dev/null"))')

    def run(*argv):
        cmd = ["/usr/bin/sandbox-exec", "-D", f"WORK={work}", "-p", profile, *argv]
        result = subprocess.run(cmd, cwd=work, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True, timeout=180)
        if result.returncode:
            raise RuntimeError(f"{argv[0]} failed ({result.returncode}):\n" + result.stdout[-3000:])
        return result.stdout.strip()

    require(run("meson", "--version") == "1.12.1" and run("ninja", "--version") == "1.13.2",
            "need Meson 1.12.1 and Ninja 1.13.2")
    require(run("python3", "-IB", "-c", "import mako; print(mako.__version__)") == "1.4.1",
            "need Mako 1.4.1 in the Python 3.14 installation")
    require(run("clang", "--version").splitlines()[0] == "Apple clang version 21.0.0 (clang-2100.3.34.2)",
            "need Apple clang 21.0.0 (clang-2100.3.34.2)")
    out = work / "build/out-thread"
    # Meson embeds this logical install prefix in the thread's argv[0].
    # It never installs or execs a server. Keep the pinned bytes independent
    # of the build machine's Homebrew location.
    run("meson", "setup", out, src, "--prefix", "/opt/homebrew", "--wrap-mode=nodownload",
        "--force-fallback-for=venus-protocol", "--buildtype=release",
        "-Dvenus=true", "-Dvrend=false", "-Dplatforms=[]", "-Ddrm-renderers=[]",
        "-Dvideo=false", "-Dtests=false", "-Dvulkan-dload=true", "-Dunstable-apis=true",
        "-Drender-server-mode=thread", "-Drender-server-worker=thread")
    run("ninja", "-C", out, "-j", str(jobs), "src/" + LIBRARY)
    check_headers(include)
    return out / "src"


def verify(args, archives, include, provider=None):
    require(sys.platform == "darwin" and platform.machine() == "arm64" and os.getuid() == os.geteuid() != 0,
            "native arm64 Mac owner required")
    require(SCRATCH.resolve() == SCRATCH and PROTON.stat().st_dev != Path("/").stat().st_dev
            and shutil.disk_usage(PROTON).free >= 301 << 30, "need external target/tmp with 301 GiB free")
    SCRATCH.mkdir(mode=0o700, parents=True, exist_ok=True)
    require(SCRATCH.resolve(strict=True) == SCRATCH and SCRATCH.stat().st_dev == PROTON.stat().st_dev,
            "expected target/tmp on the checkout volume")
    if args.keep:
        assembler = runpy.run_path(str(PROTON / "prepare.py"))
        if args.output is None:
            destination = SCRATCH / ("venus-component-" + secrets.token_hex(4))
        else:
            destination = args.output.absolute()
            require(destination.name not in ("", ".", "..") and ":" not in destination.name
                    and not os.path.lexists(destination), "choose a new renderer output directory")
            # Match the assembler's ownership, canonical path and external APFS checks.
            require(assembler["external"](destination.parent) == PROTON.stat().st_dev,
                    "keep renderer output on the checkout volume")
        parent = destination.parent.stat()
    with tempfile.TemporaryDirectory(prefix="venus-build-", dir=SCRATCH) as tmp:
        work = Path(tmp)
        src = unpack(archives, work)
        if args.fence_wake:
            attach_wake(src)
        out = build(work, src, include, args.jobs)
        headers = {n: (out if n == "virgl-version.h" else src / "src") / n for n in HEADERS}
        for name, path in headers.items():
            require(sha256(read(path)).hexdigest() == HEADERS[name], "header mismatch: " + name)
        library = out / LIBRARY
        data = read(library)
        actual = len(data), sha256(data).hexdigest()
        expected = WAKE_RENDERER if args.fence_wake else RENDERER
        print(f"{LIBRARY} bytes={actual[0]} sha256={actual[1]} exact={actual == expected}")
        require(actual == expected, "not the approved renderer; no output retained")
        if args.keep:
            # Move only new build outputs and their corresponding public inputs.
            # No write to an existing component directory, caller or pin file.
            staged = work / "verified"
            staged.mkdir()
            for path in (src / "COPYING", *headers.values(), library):
                info = path.lstat()
                require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1, "linked output: " + path.name)
                path.rename(staged / path.name)
            if provider is not None:
                stage_provider(staged, provider)
            assembler["publish"](staged, destination, parent)
            print(destination)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--archives", type=Path, help="directory containing the two pinned .tar.gz files")
    parser.add_argument("--vulkan-headers", type=Path, help="Vulkan-Headers 1.4.363.0 include directory")
    provider_input = parser.add_mutually_exclusive_group()
    provider_input.add_argument("--provider", type=Path, help="verify the legacy vee7 package in place")
    provider_input.add_argument("--provider-archive", type=Path, help="verify the original " + VEE_FILE)
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--verify", action="store_true", help="build, compare to the production pin and discard")
    action.add_argument("--keep", action="store_true", help="as --verify, but retain exact results")
    parser.add_argument("--output", type=Path, help="with --keep: new directory on the same external APFS "
                        "volume, under an existing private parent (default: target/tmp/venus-component-*)")
    parser.add_argument("--fence-wake", action="store_true",
                        help="build the separately pinned thread renderer with timeline wake hints")
    parser.add_argument("--jobs", type=int, choices=(1, 2), default=1)
    args = parser.parse_args()
    if args.output is not None and not args.keep:
        parser.error("--output requires --keep")
    if args.fence_wake and not (args.keep or args.verify):
        parser.error("--fence-wake requires --keep or --verify")
    archive_only = args.provider_archive and not (args.archives or args.vulkan_headers or args.keep or args.verify)
    if not archive_only and not (args.archives and args.vulkan_headers):
        parser.error("renderer checks and builds require both --archives and --vulkan-headers")
    os.umask(0o077)
    pins = json.loads((PROTON / "components.json").read_bytes())["assets"]
    require(tuple(pins["runtime/" + LIBRARY]) == RENDERER
            and tuple(pins["runtime/provider/libvulkan.dylib"]) == PROVIDER, "production pins changed")
    provider = None
    if args.provider_archive:
        provider = provider_archive(args.provider_archive)
        print(f"verified {VEE_RELEASE} archive, notices and MoltenVK sha256={PROVIDER[1]} (not rebuilt)")
        if archive_only:
            return
    root = args.archives.resolve(strict=True)
    archives = [pinned(root / name, pin) for name, pin in ARCHIVES.items()]
    include = args.vulkan_headers.resolve(strict=True)
    check_headers(include)
    print("verified virglrenderer 1.3.0, venus-protocol 1.1.3 and Vulkan-Headers 1.4.363.0")
    if args.provider:
        check_provider(args.provider.resolve(strict=True))
        print("verified supplied vee7 MoltenVK and notices (not rebuilt)")
    if args.verify or args.keep:
        verify(args, archives, include, provider)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError) as error:
        sys.exit(f"renderer: {error}")
