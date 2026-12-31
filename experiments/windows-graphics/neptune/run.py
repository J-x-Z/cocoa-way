"""Run with python3 -I -B -S run.py --fetch once. Omit --fetch for offline builds;
use --probe-only to reuse the existing local sources and DXMT dylib.
--check-wire also compares the exact host fixture to the portable Go encoder.
Neither the Go packet nor input from a VM is ever submitted to DXMT."""

import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tempfile
import urllib.parse
import urllib.request


HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "tests/hvf/windows"))
import lab_paths

LAB = lab_paths.TARGET / "neptune-lab"
DYLIB = "src/dxmt-native/libdxmt-native.dylib"

# utmapp/UTM@3d4b8d8cb1ce93a8b1a9610695c12487685f0c15, patches/sources.
# The wrap revisions differ: virglrenderer also declares an optional profile hook.
PINS = [
    ("virgl", "vr", "utmapp/virglrenderer", "dd0652b13e589c4c124ea79123a3adcd85173f4f",
     "9019a8461f12c0e2c6d33d83e16cc47da759ea66175bb1e01232e84044b42231"),
    ("dxmt", "dxmt", "utmapp/dxmt", "1fe2e752c98207518a99c9322482f63ebb9f0232",
     "7b33595e04c918d6a3713ffaa8eb05ddad3b56fa94332e567de721300ef33db0"),
    ("dxn", "dxn", "osy/directx-native", "942bd55dc51c06ec6b905bbf64ebab8e913aed43",
     "628bc8bf1a3d6ccf50c629788ecc9c64ff1e77271f54e285f5fd3c47f81369e4"),
    ("dxn-dxmt", "dxmt/subprojects/directx-native", "osy/directx-native",
     "7258be1c56cdbf1e55c56b1bc4a866169c8ca0da",
     "da4517d5c31465a5ec03d4c679371da178ef010cb38655dac5e1d7e71d201630"),
    ("directx", "dxmt/include/native/directx", "misyltoad/mingw-directx-headers",
     "9df86f2341616ef1888ae59919feaa6d4fad693d",
     "9c1b8bbfd2d6c758fac4d93c2808a46bc1eee429fe656b4f21b29e02615aa8aa"),
]
LLVM = {
    "cmake": "8986f29b634fdaa9862eedda78513969fe9788301c9f2d938f4c10a3e7a3e7ea",
    "llvm": "4ad8b2cc8003c86d0078d15d987d84e3a739f24aae9033865c027abae93ee7a4",
}


class ReleaseOnly(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, url):
        dest = urllib.parse.urlsplit(url)
        if dest.scheme != "https" or dest.netloc != "release-assets.githubusercontent.com":
            raise SystemExit("Unexpected source redirect")
        return urllib.request.Request(url)


def source(archive, url, digest, directory, fetch):
    path = LAB / archive
    if not path.exists():
        if not fetch:
            raise SystemExit(f"Missing {archive}; pass --fetch to acquire pinned sources")
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), ReleaseOnly)
        partial = path.with_suffix(".partial")
        with opener.open(url, timeout=45) as response, partial.open("xb") as out:
            while block := response.read(256 * 1024):
                if out.tell() + len(block) > 55 * 1024**2:
                    raise SystemExit("Source download exceeded budget")
                out.write(block)
        partial.rename(path)
    lab_paths.owned(path, LAB.stat().st_dev, directory=False)
    with path.open("rb") as f:
        if hashlib.file_digest(f, "sha256").hexdigest() != digest:
            raise SystemExit(f"SHA-256 mismatch: {archive}")

    lab_paths.target_directory(LAB / directory, create=True)
    # Strip the top-level prefix; only regular files, no links or execute bits.
    with tarfile.open(path) as tf:
        members = []
        for member in tf:
            if not member.isfile():
                continue
            parts = Path(member.name).parts[1:]
            if not parts or ".." in parts or member.name.startswith("/"):
                raise SystemExit("Invalid archive path")
            if directory == "llvm" and parts[0] not in {
                "CMakeLists.txt", "llvm.spec.in", "LICENSE.TXT", "cmake", "include", "lib",
                "projects", "runtimes", "utils"
            }:
                continue
            if directory == "vr" and parts[0] not in {"src", "COPYING"}:
                continue
            if directory == "dxmt" and parts[0] not in {
                "src", "libs", "include", "meson.build", "meson.options",
                "version.h.in", "subprojects", "LICENSE", "COPYING.LIB"
            }:
                continue
            member.name = "/".join(parts)
            member.mode = 0o644
            members.append(member)
        if sum(m.size for m in members) > 150 * 1024**2:
            raise SystemExit("Unexpected source expansion")
        tf.extractall(LAB/directory, members=members, filter="data")


def prepare(fetch, probe_only):
    lab_paths.external_volume()
    if (os.uname().machine != "arm64" or HERE != lab_paths.ROOT / "experiments/windows-graphics/neptune"
            or LAB != lab_paths.TARGET / "neptune-lab"):
        raise SystemExit("Requires the external lab on arm64 macOS")
    lab_paths.xcode()
    prefix = lab_paths.brew()
    for name in (("cmake", "ninja") if probe_only else ("cmake", "ninja", "meson")):
        lab_paths.installed(prefix, "bin/" + name, executable=True)
    if probe_only:
        lab_paths.owned(LAB / "dxmt-build" / DYLIB, lab_paths.TARGET.stat().st_dev, directory=False)
    for d in ("home", "tmp", "cache", "modules"):
        lab_paths.target_directory(LAB / d, create=True)
    os.environ.update(HOME=str(LAB/"home"), TMPDIR=str(LAB/"tmp"),
                      CLANG_MODULE_CACHE_PATH=str(LAB/"modules"))
    budget()
    if probe_only:
        return
    for name, directory, repo, commit, digest in PINS:
        url = f"https://codeload.github.com/{repo}/tar.gz/{commit}"
        source(name+".tar.gz", url, digest, directory, fetch)
    for name, digest in LLVM.items():
        archive = f"{name}-15.0.7.src.tar.xz"
        url = f"https://github.com/llvm/llvm-project/releases/download/llvmorg-15.0.7/{archive}"
        source(archive, url, digest, name, fetch)
    budget()


def run(*args, expected=0, stdout=None, **extra):
    BIN, SDK = lab_paths.xcode()
    env = dict(PATH=f"{BIN}:/usr/bin:/bin:/usr/sbin:/sbin:{lab_paths.brew()}/bin",
               HOME=LAB/"home", CFFIXED_USER_HOME=LAB/"home", TMPDIR=f"{LAB}/tmp/",
               CLANG_MODULE_CACHE_PATH=LAB/"modules", XDG_CACHE_HOME=LAB/"cache",
               PYTHONDONTWRITEBYTECODE="1", XCRUN_NO_CACHE="1",
               CC=BIN/"clang", CXX=BIN/"clang++", SDKROOT=SDK,
               MACOSX_DEPLOYMENT_TARGET="13.0", CMAKE_BUILD_PARALLEL_LEVEL="1",
               MAKEFLAGS="-j1", CCACHE_DISABLE="1", SCCACHE_DISABLE="1",
               GIT_CEILING_DIRECTORIES=LAB, GIT_CONFIG_NOSYSTEM="1",
               GIT_OPTIONAL_LOCKS="0", **extra)
    with subprocess.Popen([*lab_paths.sandbox(LAB), *args],
                          cwd=LAB, env=env, stdout=stdout) as proc:
        while True:
            try:
                rc = proc.wait(timeout=30 if args[0] == "host/probe" else 10)
                break
            except subprocess.TimeoutExpired:
                if args[0] == "host/probe":
                    proc.kill()
                    raise SystemExit("Host probe exceeded 30 seconds")
                budget(proc)
    if rc != expected:
        raise SystemExit(f"{args[0]}: expected {expected}, got {rc}")


def budget(proc=None):
    # Keep headroom for one archive/link step and any transient compiler output.
    kib = int(subprocess.check_output(["/usr/bin/du", "-sk", LAB]).split()[0])
    if kib >= 1200 * 1024:
        if proc:
            proc.terminate()
        raise SystemExit("Stopped before the 1.5 GiB lab limit")


def llvm():
    BIN, _ = lab_paths.xcode()
    disabled = ("INCLUDE_TOOLS INCLUDE_UTILS INCLUDE_RUNTIMES INCLUDE_EXAMPLES INCLUDE_TESTS INCLUDE_BENCHMARKS "
                "INCLUDE_DOCS BUILD_TOOLS ENABLE_BINDINGS ENABLE_ZSTD ENABLE_TERMINFO "
                "ENABLE_LIBXML2 ENABLE_ZLIB APPEND_VC_REV USE_INTEL_JITEVENTS VERSION_PRINTER_SHOW_HOST_TARGET_INFO").split()
    run("cmake", "-S", "llvm", "-B", "llvm-build", "-G", "Ninja",
        "-DCMAKE_BUILD_TYPE=Release", "-DCMAKE_CXX_FLAGS_RELEASE=-O1 -DNDEBUG",
        f"-DCMAKE_INSTALL_PREFIX={LAB}/prefix", "-DCMAKE_DISABLE_FIND_PACKAGE_Git=TRUE",
        f"-DCMAKE_LIBTOOL={BIN}/libtool", f"-DPython3_EXECUTABLE={sys.executable}",
        "-DLLVM_TARGETS_TO_BUILD=", *(f"-DLLVM_{x}=OFF" for x in disabled))
    airconv = (LAB/"dxmt/src/airconv/meson.build").read_text()
    libs = sorted(set(re.findall("-l(LLVM[A-Za-z0-9]+)", airconv)))
    if len(libs) != 34:
        raise SystemExit("Unexpected AirConv library list")
    run("ninja", "-j1", "-C", "llvm-build", *libs)


def dxmt():
    build = LAB / "dxmt-build"
    if not (build / "build.ninja").exists():
        run("meson", "setup", "dxmt-build", "dxmt", f"--prefix={LAB}/prefix",
            "--wrap-mode=nodownload", "--force-fallback-for=directx-native",
            "-Dbuildtype=release", "-Doptimization=1", "-Ddebug=false",
            "-Db_ndebug=true", "-Denable_tests=false", "-Denable_d3d12=false",
            f"-Dnative_llvm_path={LAB}/llvm-build", f"-Dcpp_args=-I{LAB}/llvm/include")
    # Build only the dylib. Metal ignores CLANG_MODULE_CACHE_PATH on this SDK.
    rules = (build / "build.ninja").read_text()
    rules = rules.replace(" -sdk macosx metal -o ",
                          f" -sdk macosx metal -fmodules-cache-path={LAB}/modules -o ")
    rules = rules.replace("/usr/bin/git describe --always", "/bin/echo 1fe2e752")
    (build / "lab.ninja").write_text(rules)
    run("ninja", "-j1", "-C", build, "-f", "lab.ninja", DYLIB)


def compare_wire():
    def capture(*args, **env):
        with tempfile.TemporaryFile(dir=LAB / "tmp") as stream:
            run(*args, stdout=stream, **env)
            stream.seek(0)
            data = stream.read(677)
            if len(data) != 676:
                raise SystemExit("unexpected Neptune v2 packet length")
            return data

    emitted = capture("host/probe", "--emit", DXMT_LOG_PATH="none", DXMT_SHADER_CACHE="0")
    guest = capture("go", "-C", HERE / "packet", "run", "-buildvcs=false", "-trimpath",
                    "-mod=readonly", ".", "--emit", GOTOOLCHAIN="local", GOENV="off", GOWORK="off",
                    GOMAXPROCS="2", GOPROXY="off", CGO_ENABLED="0", GOCACHE=LAB / "cache/go")
    if guest != emitted:
        offset = next(i for i, pair in enumerate(zip(guest, emitted, strict=True)) if pair[0] != pair[1])
        raise SystemExit(f"Neptune v2 command mismatch at byte {offset}")
    print("CW_NPT2", len(emitted), hashlib.sha256(emitted).hexdigest())


def probe(compare):
    BIN, _ = lab_paths.xcode()
    run("cmake", "-S", HERE, "-B", "host", "-G", "Ninja",
        "-DCMAKE_BUILD_TYPE=MinSizeRel", f"-DCMAKE_OBJC_COMPILER={BIN}/clang")
    run("ninja", "-C", "host", "-j1", "probe")
    run("host/probe", "--control", expected=3, DXMT_LOG_PATH="none", DXMT_SHADER_CACHE="0")
    if compare:
        compare_wire()
    else:
        run("host/probe", "--dxmt", DXMT_LOG_PATH="none", DXMT_SHADER_CACHE="0")
    print("PASS: missing backend rejected; DXMT RGBA8 direct and Neptune wire clears read back; "
          "wire CopySubresourceRegion matched with border and padding preserved; "
          "wire UpdateSubresource matched with padded upload and intact surroundings")


if __name__ == "__main__":
    if sys.argv[1:] not in ([], ["--fetch"], ["--probe-only"], ["--check-wire"]):
        raise SystemExit(__doc__)
    probe_only = "--probe-only" in sys.argv or "--check-wire" in sys.argv
    prepare("--fetch" in sys.argv, probe_only)
    if not probe_only:
        llvm()
        dxmt()
    probe("--check-wire" in sys.argv)
