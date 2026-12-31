"""Offline, uninstalled macOS arm64 Neptune libraries, one target at a time.

python3 -IBS build.py cw12 --archives DIR --wine DIR --headers DIR --out NEW
python3 -IBS build.py dxmt --archives DIR --out NEW
python3 -IBS build.py vkd3d-borrow --wine DIR --headers DIR --out NEW

sources.json names the raw archives, local first-party C/ObjC inputs and SDK
header sets. --wine holds Bison and Wine vkd3d; --archives holds the rest.
vkd3d-borrow is static only, for an isolated cooperative producer linked
with the matching CWSI owner. It is not a CW12 or server input bundle.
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
BORROW_INPUTS = {
    "vkd3d-1.18-borrow.patch": "7b785a7f60fbe91a86ef98b71782ef7e99b31d0ab26b6357768718b498175c2e",
    "vkd3d-intent.inc": "b83581a73237b88955aa9b51068e5eb21b11676f4c8a1c216fc1bbba5df926ba",
    "borrow.h": "7306000b91397e13eb726c7e551644e29cd7f631e0a008ca76b4800030362edd",
    "scanout.h": "551af4115e26ed39e2bd458c19077f6c377d93361687ce10985cbe460d33e61b",
}
BORROW_RESOURCE = "456e97f3db8c508744b96643349a6aea33adc8985988bf9b9656a3c80eb441d4"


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


def patch_borrow(root, run):
    notices = root / "result/notices"
    lib = root / "wine/libs/vkd3d"
    for name, expected in BORROW_INPUTS.items():
        source = HERE.parent / "neptune12" / name
        require(source.is_file() and not source.is_symlink(), "missing borrow input: " + name)
        data = source.read_bytes()
        require(hashlib.sha256(data).hexdigest() == expected, "changed borrow input: " + name)
        (notices / name).write_bytes(data)
        if not name.endswith(".patch"):
            with (lib / name).open("xb") as dest:
                dest.write(data)
    run("/usr/bin/patch", "-f", "-F", "0", "-p1", "-i", notices / "vkd3d-1.18-borrow.patch", cwd="wine")
    require(digest(lib / "resource.c") == BORROW_RESOURCE, "unexpected patched vkd3d resource implementation")
    shutil.copyfile(HERE.parents[2] / "LICENSE", notices / "Cocoa-Way-GPL-3.0-only")
    (notices / "CW-MODIFIED.txt").write_text(
        "Modified Wine vkd3d 1.18: Cocoa-Way Metal export intent and committed image witness.\n"
        "Static cooperative-producer variant only. No display or resource grant is included.\n")


def vkd3d(root, run, wine, *, borrow=False):
    unpack(wine / "bison-3.8.2.tar.xz", root / "bison")
    unpack(wine / "vkd3d-1.18.tar.xz", root / "wine")
    if borrow:
        patch_borrow(root, run)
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


def validate_borrow(root, run):
    result = root / "result"
    lib = result / "lib"
    archives = [lib / f"libvkd3d{s}.a" for s in ("", "-shader", "-common")]
    require(set(lib.iterdir()) == set(archives), "expected only the three static libraries")
    witness = ["_cwsi_committed_image"]
    owner = ["_cwsi_allows_export", "_cwsi_export_extent"]

    def check_pair(path, resource):
        for option, expected in (("-gU", witness), ("-gu", owner)):
            names = sorted(re.findall(r"(?m)\b_cwsi_\w+$", run("nm", option, path)))
            require(names == (expected if resource else []), "wrong CWSI pairing: " + path.name)

    for path in archives:
        require(run("lipo", "-archs", path).strip() == "arm64", "not arm64: " + path.name)
        check_pair(path, path == archives[0])
    # An unrelated object defining the witness is not sufficient: the actual
    # resource implementation must reference both owner checks itself.
    member = "libvkd3d_la-resource.o"
    require(run("ar", "-t", archives[0]).splitlines().count(member) == 1, "missing or duplicate resource object")
    run("ar", "-x", archives[0], member)
    check_pair(root / member, True)
    report = dict(variant="vkd3d-1.18-borrow", arch="arm64", static_only=True, linked=False,
                  inputs=BORROW_INPUTS, resource_sha256=BORROW_RESOURCE, resource_member=member,
                  defines=witness, requires_owner=owner, recipe=digest(HERE / "build.py"),
                  files={p.relative_to(result).as_posix(): digest(p)
                         for p in sorted(result.rglob("*")) if p.is_file()})
    receipt = result / "receipt.json"
    receipt.write_text(json.dumps(report, sort_keys=True, indent=2) + "\n")
    return digest(receipt)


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
    dx = targets.add_parser("dxmt")
    borrow = targets.add_parser("vkd3d-borrow", help="isolated arm64 static libraries, not a renderer")
    for sub in (cw, borrow):
        sub.add_argument("--wine", type=Path, required=True)
        sub.add_argument("--headers", type=Path, required=True)
    for sub in (cw, dx):
        sub.add_argument("--archives", type=Path, required=True)
    for sub in (cw, dx, borrow):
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
        if args.target == "vkd3d-borrow":
            run = runner(root, "27.0")
            sdk_headers(root, args.headers)
            vkd3d(root, run, args.wine, borrow=True)
            pin = validate_borrow(root, run)
            require(not os.path.lexists(out), "output path appeared during build")
            result.rename(out)
            print("vkd3d-1.18-borrow receipt.json", pin)
            return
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
