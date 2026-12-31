"""Build the optional v2.6-cwcomp1 x64 DXGI/DirectComposition pair offline.

Use the same four source archives and shader tools as ../dxvk/build.py.
The LLVM-MinGW input must be the original pinned macOS universal archive.
No Windows binary is executed or installed.
"""
import argparse
from hashlib import file_digest, sha256
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tarfile
import tempfile
from types import SimpleNamespace


HERE = Path(__file__).resolve().parent
RECIPE = HERE.parent / "dxvk/build.py"
SCRIPT_SHA = sha256(Path(__file__).read_bytes()).hexdigest()
RECIPE_SHA = sha256(RECIPE.read_bytes()).hexdigest()
dxvk = SimpleNamespace(**runpy.run_path(str(RECIPE)))
require = dxvk.require
VERSION = "v2.6-cwcomp1"
TARGET = "x86_64-w64-mingw32"
LOCAL = ("composition.h", "swapchain.h", "dcomp.cpp")
LINK = "-Wl,--no-insert-timestamp,--threads=1,--file-alignment=4096"
OPTIONS = [
    "--cross-file=src/build-win64.txt", "--cross-file=shader.ini", "--native-file=shader.ini",
    "--buildtype=release", "--wrap-mode=nodownload", "--force-fallback-for=libdisplay-info",
    "-Db_ndebug=if-release", "-Denable_dxgi=true", "-Denable_d3d8=false", "-Denable_d3d9=false",
    "-Denable_d3d10=false", "-Denable_d3d11=false", "-Dcpp_args=-include algorithm",
    "-Dcpp_link_args=" + LINK,
]
DCOMP = ["-std=c++20", "-O2", "-fno-exceptions", "-fno-rtti", "-static", "-shared",
         LINK, "dcomp.cpp", "-o", "dcomp.dll", "-luser32", "-luuid"]


def tools(args, work):
    for tool, key in ((args.glslang, "16.7.0"), (args.spirv_tools, "1.4.370.0")):
        require(tool.is_dir() and dxvk.tree_sha(tool) == dxvk.TOOLS[key], "changed tool tree: " + key)
    # The x32 recipe's tree hash is not an authority for x64. Verify the full
    # archive first and extract the host tools, generic headers and x64 sysroot.
    omit = ["--exclude=*/" + arch + "-w64-mingw32/*" for arch in ("i686", "armv7", "aarch64", "arm64ec")]
    with args.llvm_mingw.open("rb") as stream:
        before = os.fstat(stream.fileno())
        require(file_digest(stream, "sha256").hexdigest() == dxvk.MINGW_SHA, "wrong LLVM-MinGW release")
        stream.seek(0)
        subprocess.run(["/usr/bin/tar", "-xf", "-", *omit], stdin=stream, cwd=work, check=True,
                       env=dict(TMPDIR=str(work) + "/", HOME=str(work), PATH="/usr/bin:/bin"))
        after = os.fstat(stream.fileno())
        require((before.st_size, before.st_ctime_ns) == (after.st_size, after.st_ctime_ns),
                "LLVM-MinGW archive changed during extraction")
    llvm = work / dxvk.LLVM
    require((llvm / TARGET / "lib").is_dir(), "missing x64 sysroot")
    return llvm


def customize(work, local):
    src = work / "src"
    folder = src / "src/dxgi"
    for name in ("composition.h", "swapchain.h"):
        with (folder / name).open("xb") as f:
            f.write(local[name])
    for name in ("composition.h", "dcomp.cpp"):
        (work / name).write_bytes(local[name])

    factory = folder / "dxgi_factory.cpp"
    text = factory.read_text()
    anchor = '#include "dxgi_swapchain_dispatcher.h"'
    require(text.count(anchor) == 1, "unexpected factory includes")
    text = text.replace(anchor, anchor + '\n#include "swapchain.h"')
    method = "HRESULT STDMETHODCALLTYPE DxgiFactory::CreateSwapChainForComposition("
    require(text.count(method) == 1, "unexpected composition factory")
    start = text.index(" {\n", text.index(method)) + 3
    end = text.index("\n  }", start)
    require("m_options.enableDummyCompositionSwapchain" in text[start:end], "unexpected composition body")
    factory.write_text(text[:start] + "    InitReturnPtr(ppSwapChain);\n"
                       "    return CwSwapChain::Create(this, pDevice, pDesc, pRestrictToOutput, ppSwapChain);"
                       + text[end:])
    meson = src / "meson.build"
    text = meson.read_text()
    tag = "command: ['git', 'describe', '--dirty=+']"
    require(text.count(tag) == 1, "unexpected DXVK version rule")
    meson.write_text(text.replace(tag, f"command: ['echo', '{VERSION}']"))
    # Same libc++ fix as the PE32 build: use the default shader key rather
    # than instantiating the empty tuple's key-extraction overload.
    pipe = src / "src/dxvk/dxvk_pipemanager.cpp"
    text = pipe.read_text()
    empty = "std::tuple(),\n      std::tuple(m_device, this, key, layout)"
    require(text.count(empty) == 1, "unexpected null fragment key")
    pipe.write_text(text.replace(empty, empty.replace("tuple()", "tuple(key)")))
    return {str(p.relative_to(src)): dxvk.digest(p) for p in (factory, meson, pipe)}


def compile_pair(run, work, args):
    shader = ["/usr/bin/env", f"DYLD_LIBRARY_PATH={args.glslang}/lib:{args.spirv_tools}/lib",
              str(args.glslang / "bin/glslang")]
    (work / "shader.ini").write_text(f"[binaries]\nglslang = {shader!r}\n")
    run("meson", "setup", "obj", "src", *OPTIONS)
    run("ninja", "-C", "obj", "-j3", "src/dxgi/dxgi.dll")
    run(TARGET + "-g++", *DCOMP)


def inspect_pe(report, expected):
    require(all(k in report for k in ("COFF-x86-64", "IMAGE_FILE_MACHINE_AMD64", "IMAGE_FILE_DLL",
                                      "Magic: 0x20B", "FileAlignment: 4096"))
            and re.search(r"TimeDateStamp: .* \(0x0\)", report)
            and re.search(r"AddressOfEntryPoint: 0x[1-9A-Fa-f]", report), "wrong x64 PE type or timestamp")
    exports = {}
    for block in re.findall(r"(?m)^Export \{([^}]*)\}", report):
        item = re.fullmatch(r"\s*Ordinal: (\d+)\s+Name:[ \t]*(\w*)\s+RVA: (0x[\da-fA-F]+)\s*", block)
        require(item, "unrecognized export")
        ordinal, name, rva = item.groups()
        if not name and not int(rva, 16):  # Unused ordinal gaps in dxgi.def.
            continue
        require(name and name not in exports and int(rva, 16), "invalid or duplicate export")
        exports[name] = ordinal
    require(exports and exports == expected, "unexpected PE exports")
    imports = sorted(re.findall(r"(?m)^import \{\s+name: (\S+)", report.lower()))
    system = {"kernel32.dll", "user32.dll", "advapi32.dll", "gdi32.dll", "setupapi.dll"}
    require("kernel32.dll" in imports and "DelayImport {" not in report and len(imports) == report.count("Import {")
            and all(s in system or re.fullmatch(r"api-ms-win-crt-[a-z0-9-]+\.dll", s) for s in imports),
            "unexpected PE dependency")
    return dict(exports=exports, imports=imports)


def binary(run, work, dist, name, src, expected):
    out = dist / name
    run(TARGET + "-strip", "--strip-all", "-o", out, src)
    pe = out.read_bytes()
    require(os.fsencode(work) not in pe and (name != "dxgi.dll" or VERSION.encode() in pe),
            "unexpected build path or version: " + name)
    report = run("llvm-readobj", "--file-headers", "--coff-exports", "--coff-imports", out,
                 stdout=subprocess.PIPE, text=True).stdout
    info = inspect_pe(report, expected)
    out.chmod(0o400)
    return dict(size=len(pe), sha256=sha256(pe).hexdigest(), **info)


def notices(work, llvm, dist):
    folder = dist / "notices"
    folder.mkdir(mode=0o700)
    files = {"llvm-mingw.txt": (llvm / "LICENSE.TXT").read_bytes(),
             "CW-MODIFIED.txt": (
                 f"Modified DXVK {VERSION} for Windows x64; not an upstream binary.\n"
                 "DXGI: Cocoa-Way composition swap chain, local version and LLVM build compatibility.\n"
                 "dcomp.dll is a separate Cocoa-Way implementation.\n").encode()}
    for name, (dest, *_) in dxvk.SOURCES.items():
        for path in sorted((work / "src" / dest).glob("LICENSE*")):
            for entry in ([path] if path.is_file() else sorted(path.glob("*.txt"))):
                files[name + "-" + entry.name] = entry.read_bytes()
        require(any(k.startswith(name + "-") for k in files), "missing license: " + name)
    for name, data in files.items():
        (folder / name).write_bytes(data)
        (folder / name).chmod(0o400)
    return {"notices/" + k: sha256(v).hexdigest() for k, v in files.items()}


def build(args, work):
    local = {name: (HERE / name).read_bytes() for name in LOCAL}
    dxvk.prepare(args.sources, work)
    modified = customize(work, local)
    llvm = tools(args, work)
    run = dxvk.runner(args, work, llvm)
    clang = run(TARGET + "-g++", "-dumpversion", stdout=subprocess.PIPE, text=True).stdout.strip()
    require(re.fullmatch(r"\d+(?:\.\d+)*", clang), "unexpected compiler version")
    compile_pair(run, work, args)
    dist = work / "dist"
    dist.mkdir(mode=0o700)
    spec = (work / "src/src/dxgi/dxgi.def").read_text()
    dxgi = dict(re.findall(r"(\w+)\s+@(\d+)", spec))
    dlls = {"dxgi.dll": binary(run, work, dist, "dxgi.dll", work / "obj/src/dxgi/dxgi.dll", dxgi),
            "dcomp.dll": binary(run, work, dist, "dcomp.dll", work / "dcomp.dll", {"DCompositionCreateDevice": "1"})}
    require(dxvk.digest(Path(__file__)) == SCRIPT_SHA and dxvk.digest(RECIPE) == RECIPE_SHA,
            "build recipe changed during compilation")
    record = dict(version=VERSION, upstream="v2.6", target=TARGET, executed_pe=False,
                  script=SCRIPT_SHA, dxvk_script=RECIPE_SHA,
                  sources=dxvk.SOURCES, local={k: sha256(v).hexdigest() for k, v in local.items()},
                  modified=modified, options=OPTIONS, dcomp_flags=DCOMP, llvm_archive=dxvk.MINGW_SHA,
                  llvm=dxvk.LLVM, clang=clang, tools={k: v for k, v in dxvk.TOOLS.items() if k != dxvk.LLVM},
                  dlls=dlls, notices=notices(work, llvm, dist), **dxvk.VERSIONS)
    receipt = dist / "receipt.json"
    receipt.write_text(json.dumps(record, sort_keys=True, indent=2) + "\n")
    receipt.chmod(0o400)
    return dist, dict(version=VERSION, receipt=dxvk.digest(receipt), dlls=dlls)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--sources", required=True, type=Path, help="offline DXVK v2.6 source archive directory")
    parser.add_argument("--llvm-mingw", required=True, type=Path, help=dxvk.LLVM + ".tar.xz (archive only)")
    parser.add_argument("--glslang", required=True, type=Path, help="glslang 16.7.0 prefix")
    parser.add_argument("--spirv-tools", required=True, type=Path, help="SPIRV-Tools 1.4.370.0 prefix")
    parser.add_argument("--meson", type=dxvk.executable, default="meson", help="Meson 1.12.1 executable")
    parser.add_argument("--ninja", type=dxvk.executable, default="ninja", help="Ninja 1.13.2 executable")
    parser.add_argument("--output", required=True, type=Path, help="new private directory; parent must exist")
    args = parser.parse_args()
    for key in ("sources", "llvm_mingw", "glslang", "spirv_tools"):
        setattr(args, key, getattr(args, key).resolve(strict=True))
    out = args.output.absolute()
    require(args.sources.is_dir() and args.llvm_mingw.is_file(), "expected source directory and LLVM archive")
    require(out.parent.is_dir() and not os.path.lexists(out), "expected a fresh output path")
    with tempfile.TemporaryDirectory(prefix=".cwcomp-", dir=out.parent) as tmp:
        dist, report = build(args, Path(tmp))
        require(not os.path.lexists(out), "output path appeared during build")
        dist.rename(out)
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, tarfile.TarError, subprocess.CalledProcessError) as exc:
        sys.exit(f"Composition build failed: {exc}")
