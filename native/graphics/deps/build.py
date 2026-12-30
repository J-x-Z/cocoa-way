"""Offline, uninstalled macOS arm64 Neptune libraries, one target at a time.

python3 -IBS build.py cw12 --archives DIR --wine DIR --headers DIR --out NEW
python3 -IBS build.py dxmt --archives DIR --out NEW

sources.json names the raw archives, local first-party C/ObjC inputs and SDK
header sets. --wine holds Bison and Wine vkd3d; --archives holds the rest.
No guest, renderer, signing tool, package manager or graphics device is used.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile


HERE = Path(__file__).resolve().parent
PINS = json.loads((HERE / "sources.json").read_bytes())
DEV = Path(os.environ.get("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer"))
BIN = DEV / "Toolchains/XcodeDefault.xctoolchain/usr/bin"
SDK = DEV / "Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk"
DXN = Path("dxmt/subprojects/directx-native")
NATIVE = Path("dxmt/include/native")
MVK = "@loader_path/libMoltenVK.dylib"
EXPORTS = {"_D3D12CreateDevice", "_D3D12SerializeRootSignature",
           "_D3D12SerializeVersionedRootSignature"}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def unpack(path, dest, subset=None):
    expected = PINS["archives"][path.name][0]
    require(path.is_file() and not path.is_symlink(), f"missing archive: {path.name}")
    with path.open("rb") as f:
        require(hashlib.file_digest(f, "sha256").hexdigest() == expected, f"changed: {path.name}")
        f.seek(0)
        with tarfile.open(fileobj=f, mode="r|*", bufsize=256 << 10) as tar:
            total = 0
            for entry in tar:
                if not entry.isfile():
                    continue
                parts = Path(entry.name).parts
                require(len(parts) > 1 and ".." not in parts and not entry.name.startswith("/"),
                        "invalid archive path")
                if subset and parts[1] not in subset:
                    continue
                total += entry.size
                require(total < 160 << 20, "source archive too large")
                target = dest.joinpath(*parts[1:])
                target.parent.mkdir(exist_ok=True, parents=True)
                with target.open("xb") as out:
                    shutil.copyfileobj(tar.extractfile(entry), out)
                target.chmod(0o700 if entry.mode & 0o111 else 0o600)
                os.utime(target, (entry.mtime, entry.mtime))


def runner(root, deployment):
    for name in ("home", "tmp", "cache", "modules"):
        (root / name).mkdir()
    env = dict(PATH=f"{BIN}:/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin",
               CC=BIN / "clang", CXX=BIN / "clang++", SDKROOT=SDK, DEVELOPER_DIR=DEV,
               MACOSX_DEPLOYMENT_TARGET=deployment, LC_ALL="C", HOME=root / "home",
               TMPDIR=root / "tmp", TMP=root / "tmp", TEMP=root / "tmp",
               CLANG_MODULE_CACHE_PATH=root / "modules", XDG_CACHE_HOME=root / "cache",
               CFFIXED_USER_HOME=root / "home", PYTHONDONTWRITEBYTECODE="1", XCRUN_NO_CACHE="1",
               ZERO_AR_DATE="1", CCACHE_DISABLE="1", SCCACHE_DISABLE="1", OMP_NUM_THREADS="2",
               CMAKE_BUILD_PARALLEL_LEVEL="2", MAKEFLAGS="-j2")
    profile = ('(version 1)(allow default)(deny network*)(deny file-write*)'
               '(allow file-write* (subpath (param "WORK")) (literal "/dev/null"))'
               '(deny process-exec (regex #"/(git|codesign)$"))')

    def run(*cmd, cwd=".", **extra):
        r = subprocess.run(["/usr/bin/sandbox-exec", "-D", f"WORK={root}", "-p", profile,
                            *map(str, cmd)], env=env | extra, cwd=root / cwd, stdin=subprocess.DEVNULL,
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
        if r.returncode:
            raise ValueError(f"{cmd[0]} exited {r.returncode}:\n{r.stdout[-3000:]}")
        return r.stdout
    return run


def sdk_headers(root, include):
    # Snapshot only the C headers actually exposed to configure and the compiler.
    for folder, pin in PINS["headers_1.4.363.0"].items():
        dst = root / "sdk" / folder
        dst.mkdir(parents=True)
        sha = hashlib.sha256()
        for header in sorted((include / folder).glob("*.h")):
            data = header.read_bytes()
            sha.update(header.name.encode() + b"\0" + hashlib.sha256(data).digest())
            (dst / header.name).write_bytes(data)
        require(sha.hexdigest() == pin, f"expected 1.4.363.0 headers: {folder}")


def vkd3d(root, run, wine):
    unpack(wine / "bison-3.8.2.tar.xz", root / "bison")
    unpack(wine / "vkd3d-1.18.tar.xz", root / "wine")
    flags = dict(CFLAGS="-O1", M4="/usr/bin/m4")
    run("./configure", "--quiet", "--disable-nls", "--disable-dependency-tracking",
        cwd="bison", **flags)
    run("make", "-s", "-j2", cwd="bison", **flags)
    build = root / "vk"
    build.mkdir()
    run("../wine/configure", "--quiet", "--disable-demos", "--disable-tests",
        "--disable-doxygen-doc", "--without-xcb", "--without-spirv-tools",
        "--without-ncurses", "--without-opengl", "--disable-shared", "--enable-static",
        "--disable-dependency-tracking", cwd="vk", **flags, CPPFLAGS="-I../sdk", PERL="/usr/bin/perl",
        SONAME_LIBVULKAN=MVK, BISON="../bison/src/bison", BISON_PKGDATADIR=root / "bison/data")
    # This is a release tarball. Don't ask git for a build-tree revision.
    version = "include/private/vkd3d_version.h"
    (build / version).parent.mkdir(parents=True, exist_ok=True)
    (build / version).write_text('#define VKD3D_VCS_ID ""\n')
    env = dict(cwd="vk", BISON_PKGDATADIR=root / "bison/data", **flags)
    run("make", "-s", "-j1", "-o", version, "include/private/spirv_grammar.h",
        "libs/vkd3d-shader/hlsl.tab.h", "libs/vkd3d-shader/preproc.tab.h", **env)
    run("make", "-s", "-j2", "-o", version,
        "CFLAGS=-O1 -fPIC -Wno-ignored-attributes -Wno-unknown-attributes",
        "libvkd3d.la", **env)
    for suffix in ("", "-shader", "-common"):
        shutil.copyfile(build / f".libs/libvkd3d{suffix}.a", root / f"result/lib/libvkd3d{suffix}.a")
    headers = root / "result/include/vkd3d"
    headers.mkdir(parents=True)
    for h in (root / "wine/include").glob("vkd3d*.h"):
        shutil.copyfile(h, headers / h.name)
    for notice in ("COPYING", "LICENSE", "AUTHORS"):
        shutil.copyfile(root / "wine" / notice, root / "result/notices" / ("vkd3d-" + notice))


def cw12(root, run, args):
    for name, pin in PINS["adapter"].items():
        source = HERE / "adapter" / name
        require(source.is_file() and not source.is_symlink(), f"missing adapter: {name}")
        data = source.read_bytes()
        require(hashlib.sha256(data).hexdigest() == pin, f"changed adapter: {name}")
        dst = root / "adapter" / name
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_bytes(data)
    shutil.copyfile(HERE.parents[2] / "LICENSE", root / "result/notices/Cocoa-Way-GPL-3.0-only")
    sdk_headers(root, args.headers)
    vkd3d(root, run, args.wine)
    flags = ["-std=gnu11", "-O1", "-fvisibility=hidden", "-fno-strict-aliasing", "-fPIC",
             "-fstack-protector-strong", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function",
             "-Wno-unused-parameter", "-Wno-ignored-attributes", "-Wno-unknown-attributes"]
    # Keep DXMT's 4-byte WCHAR declarations isolated from Wine's 2-byte ABI.
    dxn = ["-isystem", DXN / "include"]
    sources = {
        "adapter/device.c": ["-isystem", "wine/include", "-isystem", "sdk", f'-DMVK_PATH="{MVK}"'],
        "adapter/registry.m": [],
        "adapter/native.c": ["-isystem", NATIVE / "windows", "-isystem", NATIVE / "directx",
                             "-DDXMT_NATIVE=1", "-D_WIN32_WINNT=0xa00", "-DNOMINMAX",
                             "-fblocks", '-DDXMT_PATH="@loader_path/libdxmt-native.dylib"'],
        DXN / "src/dxn_event_kqueue.c": dxn,
        DXN / "src/dxn_log.c": dxn,
        "adapter/event.c": dxn,
    }
    objects = []
    for src, options in sources.items():
        obj = Path(src).stem + ".o"
        run("clang", *flags, *options, "-c", src, "-o", obj)
        objects.append(obj)
    run("clang", "-dynamiclib", "-Wl,-dead_strip,-install_name,@rpath/libcw12.dylib",
        *["-Wl,-exported_symbol," + s for s in sorted(EXPORTS)], *objects,
        "result/lib/libvkd3d.a", "result/lib/libvkd3d-shader.a", "-lobjc",
        "-o", "result/lib/libcw12.dylib")
    return "libcw12.dylib", EXPORTS


def metal_rules(rules):
    # The three AirConv inputs use only <metal_stdlib>. A file operand embeds
    # its absolute filename in AIR even in release builds. Feed the same bytes
    # on stdin; keep the source as a Ninja dependency and preserve the target.
    rules = rules.replace(" -sdk macosx metal -o ",
                          " -sdk macosx metal -fmodules-cache-path=../modules -o ")
    rules, n = re.subn(r" -c (\.\./dxmt/src/airconv/shaders/air_(?:msad|samplepos|tessellation)\.metal) ",
                       r" -c -x metal - < \1 ", rules)
    require(n >= 3 and " -sdk macosx metal -fmodules-cache-path=" in rules,
            "unrecognized Metal generator")
    return rules


def dxmt(root, run, args):
    # Native DXGI/D3D11 only. No Windows SDK build, DXMT D3D12 or tool install.
    unpack(args.archives / "cmake-15.0.7.src.tar.xz", root / "cmake")
    unpack(args.archives / "llvm-15.0.7.src.tar.xz", root / "llvm", {
        "CMakeLists.txt", "llvm.spec.in", "LICENSE.TXT", "cmake", "include", "lib",
        "projects", "runtimes", "utils"})
    shutil.copyfile(root / "llvm/LICENSE.TXT", root / "result/notices/LLVM")
    disabled = ("INCLUDE_TOOLS INCLUDE_UTILS INCLUDE_RUNTIMES INCLUDE_EXAMPLES INCLUDE_TESTS "
                "INCLUDE_BENCHMARKS INCLUDE_DOCS BUILD_TOOLS ENABLE_BINDINGS ENABLE_ZSTD "
                "ENABLE_TERMINFO ENABLE_LIBXML2 ENABLE_ZLIB APPEND_VC_REV USE_INTEL_JITEVENTS "
                "VERSION_PRINTER_SHOW_HOST_TARGET_INFO").split()
    run("cmake", "-S", "llvm", "-B", "llvm-build", "-G", "Ninja",
        "-DCMAKE_BUILD_TYPE=Release", "-DCMAKE_CXX_FLAGS_RELEASE=-O1 -DNDEBUG",
        "-DCMAKE_DISABLE_FIND_PACKAGE_Git=TRUE", f"-DCMAKE_INSTALL_PREFIX={root}/prefix",
        f"-DCMAKE_LIBTOOL={BIN}/libtool", f"-DPython3_EXECUTABLE={sys.executable}",
        "-DLLVM_TARGETS_TO_BUILD=", *(f"-DLLVM_{key}=OFF" for key in disabled))
    air = (root / "dxmt/src/airconv/meson.build").read_text()
    libs = sorted(set(re.findall(r"-l(LLVM[A-Za-z0-9]+)", air)))
    require(len(libs) == 34, "unexpected LLVM dependency list")
    run("ninja", "-j2", "-C", "llvm-build", *libs)
    project = root / "dxmt/meson.build"
    text = project.read_text()
    tag = "command: ['git', 'describe', '--always']"
    require(text.count(tag) == 1, "unrecognized DXMT version rule")
    project.write_text(text.replace(tag, "command: ['/bin/echo', '1fe2e752']"))
    run("meson", "setup", "dxmt-build", "dxmt", f"--prefix={root}/prefix",
        "--wrap-mode=nodownload", "--force-fallback-for=directx-native",
        "-Dbuildtype=release", "-Doptimization=1", "-Ddebug=false", "-Db_ndebug=true",
        "-Denable_tests=false", "-Denable_d3d12=false",
        f"-Dnative_llvm_path={root}/llvm-build", f"-Dcpp_args=-I{root}/llvm/include")
    build = root / "dxmt-build"
    (build / "offline.ninja").write_text(metal_rules((build / "build.ninja").read_text()))
    target = "src/dxmt-native/libdxmt-native.dylib"
    run("ninja", "-j2", "-C", build, "-f", "offline.ninja", target)
    shutil.copyfile(build / target, root / "result/lib/libdxmt-native.dylib")
    names = (root / "dxmt/src/dxmt-native/dxmt_native.exports").read_text().splitlines()
    return "libdxmt-native.dylib", {n.strip() for n in names if n.startswith("_")}


def validate(root, run, name, symbols):
    lib = root / "result/lib" / name
    require(run("lipo", "-archs", lib).strip() == "arm64", "not arm64")
    exports = {s.split()[-1] for s in run("nm", "-gU", lib).splitlines() if s.strip()}
    require(exports == symbols, f"export delta: {sorted(exports ^ symbols)}")
    links = [s.strip().split(" (")[0] for s in run("otool", "-L", lib).splitlines()[1:]]
    require(links[0] == "@rpath/" + name and all(s.startswith(("/usr/lib/", "/System/Library/"))
            for s in links[1:]), "unexpected dynamic dependency")
    data = lib.read_bytes()
    if name == "libcw12.dylib":
        require(set(links[1:]) == {"/usr/lib/libSystem.B.dylib", "/usr/lib/libobjc.A.dylib"}
                and MVK.encode() in data and b"@loader_path/libdxmt-native.dylib" in data,
                "CW12 loader mismatch")
    for path in (root, "/Volumes/", "/Users/", "/opt/homebrew/", "/private/tmp/"):
        require(os.fsencode(path) not in data, "non-portable library path")
    print(name, len(data), hashlib.sha256(data).hexdigest(), "exports", len(exports))


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    targets = parser.add_subparsers(dest="target", required=True)
    cw = targets.add_parser("cw12")
    cw.add_argument("--wine", type=Path, required=True)
    cw.add_argument("--headers", type=Path, required=True)
    for sub in (cw, targets.add_parser("dxmt")):
        sub.add_argument("--archives", type=Path, required=True)
        sub.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    require(sys.platform == "darwin" and platform.machine() == "arm64" and SDK.is_dir(),
            "requires an arm64 Mac with Xcode")
    os.umask(0o077)
    out = args.out.absolute()
    require(not os.path.lexists(out) and out.parent.resolve(strict=True) == out.parent,
            "use a new output inside a canonical directory")
    with tempfile.TemporaryDirectory(prefix=".neptune-", dir=out.parent) as tmp:
        root = Path(tmp)
        result = root / "result"
        (result / "lib").mkdir(parents=True)
        notices = result / "notices"
        notices.mkdir()
        shutil.copyfile(HERE / "sources.json", notices / "sources.json")
        unpack(args.archives / "dxmt.tar.gz", root / "dxmt")
        unpack(args.archives / "directx.tar.gz", root / NATIVE / "directx")
        unpack(args.archives / "dxn-dxmt.tar.gz", root / DXN)
        for src, dst in (("dxmt/LICENSE", "DXMT"), ("dxmt/COPYING.LIB", "DXMT-COPYING.LIB"),
                         (DXN / "LICENSE", "directx-native"),
                         (NATIVE / "directx/COPYING.MinGW-w64.txt", "MinGW-w64")):
            shutil.copyfile(root / src, notices / dst)
        shutil.copytree(root / NATIVE, result / "include/native")
        shutil.copytree(root / DXN / "include/directx-native", result / "include/directx-native")
        if args.target == "cw12":
            run = runner(root, "27.0")
            built = cw12(root, run, args)
        else:
            run = runner(root, "13.0")
            built = dxmt(root, run, args)
        validate(root, run, *built)
        out.mkdir()
        for item in result.iterdir():
            item.rename(out / item.name)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, tarfile.TarError) as exc:
        sys.exit(f"dependency build: {exc}")
