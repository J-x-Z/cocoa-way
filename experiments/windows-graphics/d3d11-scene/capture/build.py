"""Offline, Mac-hosted Coast capture build. No in-place patching, Wine or VM."""
from hashlib import sha256
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
SOURCE = HERE.parent
sys.path.insert(0, str(HERE.parents[3] / "tests/hvf/windows"))
import lab_paths
from lab_paths import TARGET
PINS = {
    "scene.c": "04cc32d24240ddc10a5ba3d5d8ef106696d20b96be13a0374d2f53af96556f60",
    "scene.hlsl": "ebd2a4d3e51d6d09a03e212f9ae0e77bb7544b71b72ba9b3326f8e96ba15a3b7",
    "build.py": "e4d5667020e824c7e735ce52c3cb766e4a18a8090a3cc5eabcda3c01239743e4",
}
BASE = {
    "arm64": "359d2a85ed5c565fe05a7670d6d96fd0a373978ea3f08d1d8b0bfa29c8fbb19e",
    "x86_64": "e2e8099d66b07087dda30c9ac6c5652b296eea202b643576c7ee6982ea8ceb2b",
}
EXES = {"arm64": "CAPARM64.EXE", "x86_64": "CAPX64.EXE"}


def digest(data):
    return sha256(data).hexdigest()


def build(work, dest):
    env = dict(PATH="/usr/bin:/bin", LC_ALL="C", HOME=str(work), TMPDIR=str(work),
               HOMEBREW_PREFIX=str(lab_paths.brew()),
               XDG_CACHE_HOME=str(work), CLANG_MODULE_CACHE_PATH=str(work / "modules"))

    def run(*args, data=None):
        subprocess.run(args, input=data, cwd=work, env=env, check=True)

    for name, expected in PINS.items():
        data = (SOURCE / name).read_bytes()
        if digest(data) != expected:
            raise SystemExit(f"baseline changed: {name}")
        (work / name).write_bytes(data)

    # Run the exact pinned builder twice, including its PE/import/HLSL/Draw/Present checks.
    # Both invocations see only private copies, never the original out/ directory.
    command = (sys.executable, "-I", "-B", "-S", "build.py")
    run(*command)
    binaries = {arch: work / "out" / f"d3d11-scene-{arch}.exe" for arch in EXES}
    if {arch: digest(path.read_bytes()) for arch, path in binaries.items()} != BASE:
        raise SystemExit("pristine PE rebuild differs from the reference hashes")

    changes = {name: (HERE / name).read_bytes() for name in ("scene.patch", "capture.h", "test.c")}
    run("/usr/bin/patch", "-s", "-f", "-F", "0", "scene.c", data=changes["scene.patch"])
    (work / "capture.h").write_bytes(changes["capture.h"])
    patched = (work / "scene.c").read_bytes()

    # Extract the production options and sampling functions for a Mac-only API double.
    def section(start, end):
        offset = patched.index(start)
        return patched[offset:patched.index(end, offset)]

    (work / "options.inc").write_bytes(section(b"static unsigned frames", b"static const char *requests")
                                       + section(b"static int number(", b"static LRESULT CALLBACK"))
    (work / "sample.inc").write_bytes(section(b"typedef struct {", b"static LONGLONG now("))
    (work / "test.c").write_bytes(changes["test.c"])
    run("/usr/bin/clang", "-std=c2x", "-O2", "-fno-modules", "-Wall", "-Wextra", "-Werror",
        "test.c", "-o", "test")
    run(work / "test")
    run(*command)
    outputs = {}
    for arch, path in binaries.items():
        pe = path.read_bytes()
        if digest(pe) == BASE[arch] or any(s not in pe for s in
                (b"CreateFileW\0", b"WriteFile\0", b"FlushFileBuffers\0", b"SetFileInformationByHandle\0",
                 b"CloseHandle\0", *(s.encode("utf-16le") for s in ("--capture", "0.rgba", "60.rgba", "120.rgba")))):
            raise SystemExit(f"missing capture in {arch}")
        outputs[EXES[arch]] = digest(pe)
    for arch, name in EXES.items():
        binaries[arch].rename(dest / name)
    receipt = dict(source=PINS, baseline=BASE, patched_scene=digest(patched),
                   capture={name: digest(data) for name, data in changes.items()},
                   executables=outputs, verification="native mock + PE inspection; no PE execution")
    (dest / "build.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="ascii")
    sums = "".join(f"{value}  {name}\n" for name, value in outputs.items())
    (dest / "SHA256SUMS").write_text(sums, encoding="ascii")
    print(sums, end="")


if __name__ == "__main__":
    lab_paths.external_volume()
    if len(sys.argv) != 1 or SOURCE != lab_paths.ROOT / "experiments/windows-graphics/d3d11-scene":
        raise SystemExit("run without arguments in the external workspace")
    os.umask(0o077)
    resource.setrlimit(resource.RLIMIT_FSIZE, (8 << 20, 8 << 20))
    dest = Path(tempfile.mkdtemp(prefix="coast-rgba-", dir=TARGET))
    try:
        with tempfile.TemporaryDirectory(prefix="build-", dir=dest) as tmp:
            build(Path(tmp), dest)
    finally:
        if not any(dest.iterdir()):
            dest.rmdir()
    print(dest)
