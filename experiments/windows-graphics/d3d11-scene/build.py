"""Offline cross-build only. Does not launch the Windows binaries."""
import hashlib
import os
from pathlib import Path
import re
import resource
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "out"
sys.path.insert(0, str(ROOT.parents[2] / "tests/hvf/windows"))
import lab_paths
TARGETS = {"arm64": ("aarch64", "arm64", "ARM64"), "x86_64": ("x86_64", "i386:x86-64", "AMD64")}
LIBS = ("kernel32", "user32", "shell32", "ucrtbase", "d3d11", "d3dcompiler_47")
MIB = 1024 * 1024


def size():
    return sum(p.stat().st_blocks * 512 for p in ROOT.rglob("*") if not p.is_symlink())


def check_pe(path, machine, readobj, asm):
    image = path.read_bytes()
    if not image.startswith(b"MZ") or image.count((ROOT / "scene.hlsl").read_bytes()) != 1:
        raise SystemExit(f"{path.name}: missing PE or exact HLSL payload")
    for tag in (f"Machine: IMAGE_FILE_MACHINE_{machine} ", "Magic: 0x20B",
                "Subsystem: IMAGE_SUBSYSTEM_WINDOWS_CUI ", "D3D11CreateDeviceAndSwapChain",
                "D3DCompile", "QueryPerformanceCounter", "CreateWindowExW", "ExitProcess"):
        if tag not in readobj:
            raise SystemExit(f"{path.name}: missing {tag}")
    dlls = {s.lower() for s in re.findall(r"Name: (\S+\.dll)", readobj, re.I)}
    if dlls != {s + ".dll" for s in LIBS}:
        raise SystemExit(f"{path.name}: unexpected import set {sorted(dlls)}")
    # COM calls use vtable offsets, not named imports. See the C layout assertions.
    for name, offset in (("Draw", "68"), ("Present", "40")):
        if machine == "AMD64":
            pattern = rf"callq?\s+\*0x{offset}\(%\w+\)"
        else:
            pattern = rf"ldr\s+(x\d+), \[x\d+, #0x{offset}\](?:[^\n]*\n){{1,5}}[^\n]*\bblr\s+\1\b"
        if not re.search(pattern, asm):
            raise SystemExit(f"{path.name}: inspect {name} vtable call at +0x{offset}")
    print(f"PASS {machine} PE32+ {len(image)} bytes, {len(dlls)} DLLs, HLSL, Draw/Present slots")
    return f"{hashlib.sha256(image).hexdigest()}  {path.name}\n"


def build(tmp, *, shaders_only=False):
    prefix = lab_paths.brew()
    opt = prefix / "opt"
    LLVM = opt / "llvm/bin"
    CLANG = lab_paths.installed(prefix, "opt/llvm/bin/clang", executable=True)
    LLD = lab_paths.installed(prefix, "opt/lld/bin/lld-link", executable=True)
    GLSLC = opt / "shaderc/bin/glslc"
    LIBC = opt / "zig/lib/zig/libc"
    MINGW = LIBC / "mingw"
    for name in ("llvm-readobj", "llvm-objdump", "llvm-dlltool"):
        lab_paths.installed(prefix, "opt/llvm/bin/" + name, executable=True)
    lab_paths.installed(prefix, "opt/zig/lib/zig/libc/include/any-windows-any/windows.h")
    if GLSLC.exists():
        lab_paths.installed(prefix, GLSLC.relative_to(prefix), executable=True)
    env = dict(PATH="/usr/bin:/bin", LC_ALL="C", HOME=str(tmp), TMPDIR=str(tmp),
               TMP=str(tmp), TEMP=str(tmp), XDG_CACHE_HOME=str(tmp), CLANG_MODULE_CACHE_PATH=str(tmp))
    peak = size()

    def run(*args):
        nonlocal peak
        result = subprocess.run(args, cwd=tmp, env=env, check=True, stdout=subprocess.PIPE)
        peak = max(peak, size())
        if peak > 300 * MIB:
            raise SystemExit("300 MiB workspace limit exceeded")
        return result.stdout.decode()

    print(run(CLANG, "--version").splitlines()[0], run(LLD, "--version").strip(),
          "Zig headers", LIBC.resolve().parents[2].name)
    builtin = Path(run(CLANG, "--no-default-config", "-print-resource-dir").strip()) / "include"
    if shaders_only:
        print("Compile-only DXBC exporter for the Coast control")
    elif GLSLC.is_file():
        for stage, entry in (("vert", "vs_main"), ("frag", "ps_main")):
            run(GLSLC, "-x", "hlsl", "-fshader-stage=" + stage, "-fentry-point=" + entry,
                ROOT / "scene.hlsl", "-o", entry + ".spv")
        print("PASS HLSL front-end: vs_main + ps_main (glslc only, not D3DCompile)")
    else:
        print("SKIP optional HLSL front-end: glslc not installed")

    sums = []
    for arch, (triple, dll_machine, machine) in TARGETS.items():
        if shaders_only and machine != "AMD64":
            continue
        cc = [CLANG, "--no-default-config", "--target=" + triple + "-windows-gnu",
              "-nostdinc", "-fno-modules"]
        run(*cc, "-std=c23", "-O2", "-ffreestanding", "-funwind-tables",
            "-ffunction-sections", "-fdata-sections", "-Wall", "-Wextra", "-Wformat=2", "-Werror",
            "-D_UCRT=1", "-D__USE_MINGW_ANSI_STDIO=0", "-isystem", LIBC / "include/any-windows-any",
            "-isystem", builtin, "-c", ROOT / ("export.c" if shaders_only else "scene.c"), "-o", "scene.obj")
        for lib in LIBS:
            definition = MINGW / "lib-common" / (lib + ".def")
            if not definition.is_file():
                # MinGW .def files contain semicolon comments, not C source.
                run(*cc, "-E", "-P", "-x", "c", "-Wno-invalid-pp-token", "-Wno-extra-tokens",
                    "-I", MINGW / "def-include",
                    str(definition) + ".in", "-o", definition.name)
                definition = tmp / definition.name
            run(LLVM / "llvm-dlltool", "-m", dll_machine, "-d", definition, "-l", lib + ".lib")
        exe = tmp / f"d3d11-scene-{arch}.exe"
        run(LLD, "/machine:" + ("x64" if arch == "x86_64" else arch), "/timestamp:0",
            "/entry:mainCRTStartup", "/subsystem:console", "/nodefaultlib", "/opt:ref",
            "/threads:1", "/out:" + exe.name, "scene.obj", *(s + ".lib" for s in LIBS))
        info = run(LLVM / "llvm-readobj", "--file-headers", "--coff-imports", exe)
        if shaders_only:
            image = exe.read_bytes()
            if ("Machine: IMAGE_FILE_MACHINE_AMD64 " not in info or "D3DCompile" not in info
                    or image.count((ROOT / "scene.hlsl").read_bytes()) != 1 or "D3D11CreateDevice" in info):
                raise SystemExit("not the requested x64 compiler-only tool")
            OUT.mkdir(exist_ok=True)
            dest = OUT / "compile-coast-x86_64.exe"
            if dest.is_symlink() or (dest.exists() and dest.read_bytes() != image):
                raise SystemExit("refusing to overwrite a different exporter")
            if not dest.exists():
                with dest.open("xb") as output:
                    output.write(image)
            print(hashlib.sha256(image).hexdigest(), dest)
            return
        asm = run(LLVM / "llvm-objdump", "-d", "--no-show-raw-insn", exe)
        sums.append(check_pe(exe, machine, info, asm))

    (tmp / "SHA256SUMS").write_text("".join(sums), encoding="ascii")
    OUT.mkdir(exist_ok=True)
    for name in [f"d3d11-scene-{arch}.exe" for arch in TARGETS] + ["SHA256SUMS"]:
        (tmp / name).replace(OUT / name)
    print("".join(sums), end="")
    print(f"Workspace high water at tool boundaries: {peak / MIB:.2f} MiB")


if __name__ == "__main__":
    lab_paths.external_volume()
    if ROOT != lab_paths.ROOT / "experiments/windows-graphics/d3d11-scene":
        # capture/build.py stages the pinned builder in a private target subtree.
        if (ROOT.parent.parent != lab_paths.TARGET or not ROOT.parent.name.startswith("coast-rgba-")
                or not ROOT.name.startswith("build-")):
            raise SystemExit("unexpected scene source directory")
        lab_paths.target_directory(ROOT)
    if OUT.is_symlink() or size() > 32 * MIB:
        raise SystemExit("Expected a small external workspace and a local output directory")
    # No compiler caches or CRT builds. Bound each tool output and reuse temporary
    # object/import library names across both serial targets.
    resource.setrlimit(resource.RLIMIT_FSIZE, (8 * MIB, 8 * MIB))
    if sys.argv[1:] not in ([], ["--shader-exporter"]):
        raise SystemExit("expected no options or --shader-exporter")
    with tempfile.TemporaryDirectory(dir=ROOT, prefix=".build-") as tmp:
        build(Path(tmp), shaders_only=bool(sys.argv[1:]))
