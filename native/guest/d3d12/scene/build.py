"""Build the paired x64 CWSCENE application and its app-local Neptune client.

Offline only. See inputs.json for upstream revisions and material identities.
No installed driver, guest, application or external build script is invoked.
"""

import argparse
import ctypes
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
TMP = HERE.parents[3] / "target/tmp"
MANIFEST = (HERE / "inputs.json").read_bytes()
PINS = json.loads(MANIFEST)
NPT = Path("src/virtio/neptune")
DLL, EXE = "CW12X.DLL", "CWSCENE.EXE"
GATE = "CWNeptuneContextReadyV1"


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def sha(data):
    return sha256(data).hexdigest()


def checked(path, pin=None):
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW), "rb") as f:
        info = os.fstat(f.fileno())
        require(stat.S_ISREG(info.st_mode) and info.st_size <= 64 << 20, "invalid input: " + path.name)
        blob = f.read(info.st_size + 1)
    require(len(blob) == info.st_size and (pin is None or sha(blob) == pin), "input drift: " + path.name)
    return blob


def put(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("xb") as out:
        out.write(data)


def stage(a, work):
    for key, items in PINS["tools"].items():
        root = getattr(a, key)
        for name, pin in items.items():
            tool = (root / name).resolve(strict=True)
            require(tool.is_relative_to(root), "external tool link: " + name)
            checked(tool, pin)
    for key in ("cmake", "ninja"):
        checked(getattr(a, key), PINS[key])
    for group in ("assets", "notices"):
        for name, pin in PINS[group].items():
            put(work / group / name, checked(getattr(a, group) / name, pin))

    # Hash the selected source tree before adding the single context barrier.
    # Never include from the user's Mesa checkout or use its build definitions.
    client = work / "client"
    files = {}
    for sub in (NPT, NPT / "neptune-protocol"):
        for p in (a.mesa / sub).iterdir():
            if p.suffix in (".c", ".h", ".build"):
                name = str(sub / p.name)
                data = checked(p)
                files[name] = sha(data)
                put(client / name, data)
    inventory = "".join(h + "  " + k + "\n" for k, h in sorted(files.items()))
    spec = PINS["mesa"]
    require(len(files) == spec["count"] and sha(inventory.encode()) == spec["sha256"], "Mesa source set")
    for root, group in ((a.mesa, "files"), (a.mesa_headers, "headers")):
        for name, pin in spec[group].items():
            put(client / name, checked(root / name, pin))
    for name, path in (("wdk.rs", a.wdk), ("windows-license", a.windows_license)):
        put(client / name, checked(path, PINS["windows"][name]))

    sys.path.insert(0, str(HERE))
    from neptune import client_abi
    client_abi.emit(client, client)
    for name in ("macros", "u_atomic", "futex", "os_misc", "os_time", "u_debug"):
        put(client / "util" / (name + ".h"), b'#include "compat.h"\n')
    for name in ("client.c", "entry.c", "compat.h"):
        put(client / name, checked(HERE / "neptune" / name))
    raw = checked(client / NPT / "npt_renderer_virtgpu_win32.c")
    anchor = b"   npt_env_init();"
    require(raw.count(anchor) == 1 and raw.index(b"virtgpu_escape(gpu, &ctx_init)") < raw.index(anchor)
            < raw.index(b"gpu->wddm2 && virtgpu_create_context_virtual(gpu)"), "context ordering")
    gate = checked(HERE / "neptune/context.inc")
    put(client / "npt_renderer_virtgpu_win32.c", raw.replace(anchor, gate + anchor))


def build_client(a, work, run):
    src = work / "client"
    cmd = [a.llvm / "bin/clang", "--no-default-config", "--target=x86_64-windows-gnu",
           "-std=gnu11", "-O1", "-funwind-tables", "-ffunction-sections", "-fdata-sections",
           "-fno-strict-aliasing", "-fno-modules", "-DNDEBUG", "-D_UCRT=1", "-D__USE_MINGW_ANSI_STDIO=0",
           "-D_WIN32_WINNT=0xa00", "-Wno-unknown-warning-option", "-Wno-ignored-attributes",
           "-nostdinc", "-isystem", a.zig / "lib/zig/libc/include/any-windows-any",
           "-isystem", a.llvm / "lib/clang/23/include", "-I.", "-I", NPT,
           "-I", NPT / "neptune-protocol", "-Isrc", "-Isrc/virtio"]
    common = (src / NPT / "meson.build").read_text().split("\n)")[0]
    units = [Path("client.c"), Path("entry.c")]
    units.extend(NPT / name for name in re.findall(r"'(npt_\w+\.c)'", common))
    generated = sorted((src / NPT / "neptune-protocol").glob("npt_protocol_client_*.c"))
    require(len(units) == 36 and len(generated) == 100, "Neptune translation units")
    for i in range(0, len(generated), 12):
        name = Path(f"group{i}.c")
        put(src / name, "".join(f'#include "{p.relative_to(src)}"\n' for p in generated[i:i+12]).encode())
        units.append(name)
    objects = []
    for unit in units:
        obj = unit.stem + ".obj"
        run(*cmd, "-c", unit, "-o", obj, cwd=src)
        objects.append(obj)
    run(a.zig / "bin/zig", "build-lib", "-target", "x86_64-windows-gnu", "-dynamic",
        "-lc", "-luser32", "-lgdi32", "-j1", "-O", "ReleaseFast", "-fstrip",
        "--name", "CWNPT12", *objects, cwd=src)
    raw = checked(src / "CWNPT12.dll")
    require([len(raw), sha(raw)] == PINS["reference"][DLL], f"client identity: {len(raw)} {sha(raw)}")
    put(work / "result" / DLL, raw)


def build_scene(a, work, run):
    tools = a.mingw / "bin"
    # The paired SDK uses CMake's empty configuration. The application supplies
    # -O2 itself; Release would also optimize the SDK and change its identity.
    run(a.cmake, "-S", HERE, "-B", "scene", "-G", "Ninja", f"-DCMAKE_MAKE_PROGRAM={a.ninja}",
        "-DCMAKE_BUILD_TYPE=", "-DCMAKE_SYSTEM_NAME=Windows", "-DCMAKE_SYSTEM_PROCESSOR=x86_64",
        f"-DCMAKE_C_COMPILER={tools}/clang-23", "-DCMAKE_C_COMPILER_TARGET=x86_64-w64-mingw32",
        f"-DCMAKE_AR={tools}/llvm-ar", f"-DCMAKE_RANLIB={tools}/llvm-ranlib",
        f"-DCMAKE_RC_COMPILER={tools}/llvm-windres", "-DCMAKE_TRY_COMPILE_TARGET_TYPE=STATIC_LIBRARY",
        "-DCW_CWN_NATIVE=OFF", "-DCW_NPT_START_GATE=ON", "-DCW_NPT_CLOSE_PORT=ON",
        f"-DCW_AETHER_ROOT={a.aether}", f"-DCW_SCENE_INPUTS={work}/assets",
        f"-DCW_NPT_GATE_DLL={work}/result/{DLL}")
    run(a.cmake, "--build", "scene", "--target", "cwscene", "--parallel", "1")
    put(work / "result" / EXE, checked(work / "scene" / EXE))


def inspect(a, work, run, name):
    path = work / "result" / name
    data = checked(path)
    expected = PINS["reference"][name]
    client = name == DLL
    info = run(a.llvm / "bin/llvm-readobj", "--file-headers", "--coff-imports", "--coff-exports",
               path, capture=True).decode("ascii")
    exports = re.findall(r"Export \{[^}]*?Name: (\S+)", info)
    imports = sorted(s.lower() for s in re.findall(r"Name: (\S+\.dll)", info, re.I))
    system = {"kernel32.dll", "user32.dll", "gdi32.dll" if client else "shell32.dll"}
    if not client:
        system.add("bcrypt.dll")
    require(system.issubset(imports) and all(n in system or re.fullmatch(r"api-ms-win-crt-[a-z0-9-]+\.dll", n)
                                            for n in imports), name + " imports")
    require("IMAGE_FILE_MACHINE_AMD64" in info and "Magic: 0x20B" in info and
            ("IMAGE_FILE_DLL " in info) == client and exports == ["CWCreateNptDevice" if client else GATE],
            name + " PE identity")
    require(all(marker in data for marker in (b"CWCreateNptDevice", GATE.encode())) and
            all(s not in data for s in (b"/Volumes/", b"/Users/", b"/private/tmp/", os.fsencode(work))),
            name + " gate or path leakage")
    embedded = {}
    if not client:
        require("IMAGE_SUBSYSTEM_WINDOWS_CUI" in info and "SizeOfStackReserve: 8388608" in info
                and PINS["reference"][DLL][1].encode() in data and DLL.encode("utf-16le") in data and
                "--neptune-window".encode("utf-16le") in data and b"D3D12CreateDevice" not in data,
                "scene startup path")
        for asset, pin in PINS["assets"].items():
            if asset.endswith(".bin"):
                raw = checked(work / "assets" / asset, pin)
                require(data.count(raw) == 1, "embedded " + asset)
                embedded[asset] = data.index(raw)
    digest = sha(data)
    require([len(data), digest] == expected, f"{name} identity: {len(data)} {digest}")
    return dict(bytes=len(data), sha256=digest, matches_reference=True,
                exports=exports, imports=imports, offsets=embedded)


def build(a, work):
    env = dict(PATH="/usr/bin:/bin", HOME=str(work), TMPDIR=str(work),
               CFFIXED_USER_HOME=str(work), XDG_CACHE_HOME=str(work / "cache"),
               CLANG_MODULE_CACHE_PATH=str(work / "modules"), XCRUN_NO_CACHE="1",
               ZIG_GLOBAL_CACHE_DIR=str(work / "zig-global"), ZIG_LOCAL_CACHE_DIR=str(work / "zig"),
               LC_ALL="C", OMP_NUM_THREADS="1")

    def run(*cmd, cwd=work, capture=False):
        return subprocess.run(cmd, check=True, cwd=cwd, env=env, timeout=300,
                              stdin=subprocess.DEVNULL, stdout=subprocess.PIPE if capture else None).stdout

    stage(a, work)
    build_client(a, work, run)
    client = inspect(a, work, run, DLL)
    build_scene(a, work, run)
    scene = inspect(a, work, run, EXE)

    result = work / "result"
    for name in PINS["notices"]:
        put(result / "notices" / name, checked(work / "notices" / name))
    for name in ("windows-license", "docs/license.rst"):
        put(result / "notices" / Path(name).name, checked(work / "client" / name))
    report = {"schema": 1, "start_gate": True, "executed_pe": False,
              "inputs_sha256": sha(MANIFEST), "builder_sha256": sha(checked(HERE / "build.py")),
              DLL: client, EXE: scene}
    put(result / "build.json", (json.dumps(report, indent=2, sort_keys=True) + "\n").encode())
    for item in result.rglob("*"):
        if item.is_file():
            item.chmod(0o400)

    # Darwin renamex_np(RENAME_EXCL) never replaces a concurrent build.
    rename = ctypes.CDLL(None, use_errno=True).renamex_np
    rename.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint]
    rename.restype = ctypes.c_int
    if rename(os.fsencode(result), os.fsencode(a.output), 4):
        code = ctypes.get_errno()
        raise OSError(code, os.strerror(code))
    print(json.dumps(report, sort_keys=True))


def main():
    p = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    p.add_argument("--start-gate", action="store_true", required=True,
                   help="require CWNC PROBE/READY and a fresh LISTEN/STOP/ACK on the same port")
    p.add_argument("--mesa", required=True, type=Path, help="pinned UTM Mesa source root")
    p.add_argument("--mesa-headers", type=Path, help="optional second Mesa root for the three extra headers")
    p.add_argument("--wdk", required=True, type=Path,
                   help="windows-rs crates/libs/windows/src/Windows/Wdk/Graphics/Direct3D/mod.rs")
    p.add_argument("--windows-license", required=True, type=Path, help="windows-rs license-mit")
    p.add_argument("--assets", required=True, type=Path, help="seven fixed scene inputs listed in inputs.json")
    p.add_argument("--notices", required=True, type=Path, help="LibreQuake notice directory")
    for name in PINS["tools"]:
        p.add_argument("--" + name, type=Path, required=True, help="trusted " + name + " installation root")
    for name in ("cmake", "ninja"):
        p.add_argument("--" + name, type=Path, default=shutil.which(name), help="pinned executable")
    p.add_argument("--output", type=Path, required=True, help="new direct child of this project's target/tmp")
    a = p.parse_args()
    require(sys.platform == "darwin" and sys.flags.isolated and sys.flags.no_site and sys.dont_write_bytecode,
            "use python3 -IBS on macOS")
    os.umask(0o077)
    a.output = a.output.absolute()
    require(TMP.resolve(strict=True) == TMP and a.output.parent == TMP and
            a.output.name not in ("", ".", "..") and not os.path.lexists(a.output), "unsafe or existing output")
    a.mesa_headers = a.mesa_headers or a.mesa
    for key, path in vars(a).items():
        if key not in ("output", "start_gate"):
            require(path is not None, "missing tool: " + key)
            setattr(a, key, path.resolve(strict=True))
    with tempfile.TemporaryDirectory(dir=TMP, prefix=".cwscene-") as work:
        build(a, Path(work))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        sys.exit(f"cwscene: {exc}")
