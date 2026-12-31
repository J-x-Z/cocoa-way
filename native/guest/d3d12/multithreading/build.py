"""Offline MinGW builds of Microsoft's multithreading scene for DX12 or DX11.

python3 -IBS build.py --source FLAT_PORT --out NEW --prepare-only
python3 -IBS build.py --source FLAT_PORT --out NEW --tools LLVM_MINGW_BIN --dx11 x86
python3 -IBS build.py --source FLAT_PORT --out NEW --tools LLVM_MINGW_BIN --neptune
python3 -IBS build.py --source FLAT_PORT --out NEW --tools LLVM_MINGW_BIN \
    --vulkan-include INCLUDE [--aether-root SDK]
python3 -IBS build.py --source MIRROR --from-upstream --out NEW --prepare-only
python3 -IBS build.py --source MIRROR --from-upstream --out NEW --tools LLVM_MINGW_BIN \
    --vulkan-include INCLUDE --vkd3d-prefix HOST_PREFIX [--aether-root SDK]

The default input is the pinned MinGW port including its two compiled shaders.
Alternatively, stage the repositories in sources.json at MIRROR/<repository>/
with their original relative paths and root LICENSEs, without converting line
endings. This script never fetches them. --prepare-only retains src/ and does
not run a compiler; upstream preparation stops at verified HLSL. A full upstream
build uses the native/graphics/deps cw12 prefix to compile and check both CSOs.
For DX11, --dx11 x86 or --dx11 x64 builds a standalone City11.exe using the
same pinned data and shaders. It renders 480 frames at 1280x720 without the
Cocoa-Way DX12 proxy. This is a separate workload, not a DX12 timing baseline.
--neptune builds a separate cooperative x64 application, not a new permit.
It needs the reviewed client DLL, owner-approved renderer and 960x540 grant;
this builder neither assembles an authorized pair nor copies a DLL.
For the normal DX12 path, run multithread.exe with --cw-direct, --cw-batch or --cw-pair on a compatible
Wine/vkd3d-proton provider. Add --cw-borderless to request an exact 1920x1080
client on a 1080p monitor and fail if Windows reports a different client size.
This does not change the guest mode or imply physical scanout at 1:1.
The Windows application is never run by this build.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile


HERE = Path(__file__).resolve().parent
PINS = json.loads((HERE / "sources.json").read_bytes())
UNITS = ("Main1080.cpp", "Batch1080.cpp", "Camera.cpp", "DXSample.cpp",
         "FrameResource.cpp", "Win32Application.cpp")


def verify(path, expected):
    with path.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
            raise ValueError(f"SHA256 mismatch: {path.name}")


def patch(src, filename):
    subprocess.run(["patch", "-s", "-f", "-F", "0", "-p0", "-i", HERE / filename],
                   cwd=src, check=True)


def mingw_headers(src):
    # Recover MinGW's __uuidof declarations from the same MIDL interfaces
    # used for the COM calls, retaining the header's original GUID spelling.
    text = (src / "d3d12.h").read_text(encoding="ascii")
    lines = ["#pragma once"]
    for guid, name in re.findall(r'MIDL_INTERFACE\("([0-9a-fA-F-]+)"\)\s+(\w+)\s*:', text):
        a, b, c, d, e = guid.split("-")
        args = ",0x".join([a, b, c] + re.findall("..", d + e))
        lines.append(f"__CRT_UUID_DECL({name},0x{args})")
    for kind in ("CPU", "GPU"):
        handle = f"D3D12_{kind}_DESCRIPTOR_HANDLE"
        lines.extend([f"template<class Heap> inline {handle} {kind.lower()}Start(const Heap &heap){{",
                      f"    {handle} ret={{}};",
                      f"    heap->Get{kind}DescriptorHandleForHeapStart(&ret);",
                      "    return ret;", "}"])
    (src / "MS_abi.h").write_bytes(("\n".join(lines) + "\n").encode("ascii"))
    (src / "pix3.h").write_bytes(
        b"// PIX instrumentation is not linked in this local MinGW build.\n#pragma once\n"
        b"#define PIXBeginEvent(...) ((void)0)\n#define PIXEndEvent(...) ((void)0)\n"
        b"#define PIXSetMarker(...) ((void)0)\n")


def prepare(base, src, app, upstream, *, dx11=False, neptune=False):
    paths = {}
    generated = ("MS_abi.h", "pix3.h")
    if upstream:
        for repo, spec in PINS["upstream"].items():
            paths[spec["license"]] = base / repo / "LICENSE"
            for name in spec["files"]:
                paths[name] = base / repo / spec["directory"] / name
    for group, dest in (("source", src), ("runtime", app), ("licenses", app / "licenses")):
        dest.mkdir()
        for name, expected in PINS[group].items():
            if upstream and (name in generated or name.endswith(".cso")):
                continue
            source = paths[name] if upstream else base / name
            if source.is_symlink() or not source.is_file():
                raise ValueError(f"expected regular input: {name}")
            shutil.copyfile(source, dest / name)
            if upstream:
                expected = PINS["before_port"].get(name, expected)
            verify(dest / name, expected)

    if upstream:
        patch(src, "mingw.patch")
        mingw_headers(src)
        for name in (*PINS["before_port"], *generated):
            verify(src / name, PINS["source"][name])

    if neptune:
        patch(src, "neptune.patch")
    if dx11 or neptune:
        return

    # Apply only to the private snapshot and check all three postimages.
    patch(src, "indexed-1080.patch")
    verify(src / "Win32Application.cpp", PINS["patched"]["Win32Application.cpp"])
    for original, name in (("Main.cpp", "Main1080.cpp"),
                           ("D3D12Multithreading.cpp", "Batch1080.cpp")):
        (src / original).rename(src / name)
        verify(src / name, PINS["patched"][name])


def shaders(prefix, src, app):
    prefix = prefix.resolve(strict=True)
    compiler = src.parent / "compile-shaders"
    subprocess.run(["cc", "-std=c11", "-O2", "-I", prefix / "include/vkd3d",
                    HERE / "compile.c", prefix / "lib/libvkd3d-shader.a",
                    prefix / "lib/libvkd3d-common.a", "-lm", "-o", compiler],
                   cwd=src.parent, check=True)
    with (src / "shaders.hlsl").open("rb") as stream:
        subprocess.run([compiler], cwd=app, stdin=stream, check=True)
    for name, pin in PINS["runtime"].items():
        if name.endswith(".cso"):
            verify(app / name, pin)


def check_neptune(tools, exe):
    # The system root signature serializers are fine; a second device is not.
    info = subprocess.check_output([tools / "llvm-readobj", "--file-headers", "--coff-imports",
                                    "--coff-exports", exe], text=True)
    exports = re.findall(r"Export \{[^}]*?Name: (\S+)", info)
    imports = set(re.findall(r"Symbol: ((?:D3D12|CreateDXGI)\w+)", info))
    allowed = {"D3D12SerializeRootSignature", "D3D12SerializeVersionedRootSignature"}
    reference = json.loads((HERE.parent / "scene/inputs.json").read_bytes())["reference"]
    image = exe.read_bytes()
    if ("IMAGE_FILE_MACHINE_AMD64" not in info or "IMAGE_SUBSYSTEM_WINDOWS_GUI" not in info
            or exports != ["CWNeptuneContextReadyV1"] or not imports.issubset(allowed)
            or b"CWCreateNptDevice" not in image or reference["CW12X.DLL"][1].encode() not in image):
        raise ValueError("unexpected Neptune device bootstrap or system graphics imports")


def build(args, src, app):
    tools = args.tools.resolve(strict=True)
    if args.from_upstream:
        shaders(args.vkd3d_prefix, src, app)
    if args.dx11:
        arch = "i686" if args.dx11 == "x86" else "x86_64"
        cxx = tools / f"{arch}-w64-mingw32-clang++"
        subprocess.run([cxx, "-std=c++17", "-O2", "-msse2", "-DUNICODE", "-D_UNICODE",
                        "-static", "-mwindows", "-Wl,--no-insert-timestamp", "-iquote", src,
                        HERE / "City11.cpp", "-o", app / "City11.exe",
                        "-ld3d11", "-ldxgi", "-ldxguid", "-luser32", "-lgdi32", "-lole32"],
                       cwd=src, check=True)
        return
    target = "cocoa_way_dxgi"
    binary = "multithread.exe"
    units = UNITS
    if args.neptune:
        target = "cocoa_way_neptune_client"
        binary = "SquidNeptune.exe"
        units = ("Main.cpp", "D3D12Multithreading.cpp", *UNITS[2:])
        flags = ["-Wl,--strip-debug", "-Wl,--stack,8388608"]
    else:
        vk = args.vulkan_include.resolve(strict=True)
        if not (vk / "vulkan/vulkan_core.h").is_file():
            raise ValueError("expected vulkan/vulkan_core.h below --vulkan-include")
        flags = ["-idirafter", vk]
    cc = tools / "x86_64-w64-mingw32-clang"
    cxx = tools / "x86_64-w64-mingw32-clang++"
    rc = tools / "x86_64-w64-mingw32-windres"
    for tool in (cc, cxx, rc):
        if not tool.is_file() or not os.access(tool, os.X_OK):
            raise ValueError(f"missing LLVM-MinGW tool: {tool.name}")
    full = src.parent / "full"
    config = ["cmake", "-G", "Ninja", "-S", HERE.parent, "-B", full,
              "-DCMAKE_SYSTEM_NAME=Windows", "-DCMAKE_SYSTEM_PROCESSOR=x86_64",
              f"-DCMAKE_C_COMPILER={cc}", f"-DCMAKE_RC_COMPILER={rc}",
              "-DCMAKE_BUILD_TYPE=Release"]
    if args.aether_root:
        config.append(f"-DCW_AETHER_ROOT={args.aether_root.resolve(strict=True)}")
    if args.neptune:
        config.extend(["-DCW_NPT_CLOSE_PORT=ON", "-DCW_NPT_START_GATE=ON"])
        libraries = [full / "libcocoa_way_neptune_client.a", full / "libcocoa_way_dxgi.a", "-lbcrypt"]
    else:
        libraries = [full / "libcocoa_way_dxgi.a"]
    subprocess.run(config, cwd=src.parent, check=True)
    subprocess.run(["cmake", "--build", full, "--target", target, "--parallel", "2"],
                   cwd=src.parent, check=True)
    subprocess.run([cxx, "-std=c++17", "-O2", "-DUNICODE", "-D_UNICODE", "-DNDEBUG",
                    "-DWINVER=0x0A00", "-D_WIN32_WINNT=0x0A00", "-static",
                    f"-I{src}", f"-I{HERE.parent}", *flags,
                    "-Wno-ignored-qualifiers", "-Wno-microsoft", "-Wno-address-of-temporary",
                    "-fms-extensions", "-mwindows", "-Wl,--no-insert-timestamp", *units,
                    *libraries, "-ld3d12", "-ldxgi", "-ldxguid",
                    "-ld3dcompiler", "-lshell32", "-lole32", "-luuid", "-luser32",
                    "-o", app / binary], cwd=src, check=True)
    if args.neptune:
        check_neptune(tools, app / binary)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--prepare-only", action="store_true")
    parser.add_argument("--from-upstream", action="store_true")
    parser.add_argument("--vkd3d-prefix", type=Path)
    parser.add_argument("--tools", type=Path)
    parser.add_argument("--vulkan-include", type=Path)
    parser.add_argument("--aether-root", type=Path)
    parser.add_argument("--dx11", choices=("x86", "x64"), help="build the standalone DX11 port instead of DX12")
    parser.add_argument("--neptune", action="store_true", help="cooperative x64 D3D12, no system device fallback")
    args = parser.parse_args()
    if args.neptune and (args.dx11 or args.prepare_only or args.vulkan_include):
        parser.error("--neptune is a separate D3D12 build and takes no Vulkan headers")
    if args.dx11 and (args.prepare_only or args.vulkan_include or args.aether_root):
        parser.error("--dx11 builds from source without DX12 proxy options or --prepare-only")
    if not args.prepare_only and not args.tools:
        parser.error("building requires --tools")
    if not (args.prepare_only or args.dx11 or args.neptune or args.vulkan_include):
        parser.error("DX12 requires --vulkan-include")
    if args.from_upstream and not args.prepare_only and not args.vkd3d_prefix:
        parser.error("building from upstream requires --vkd3d-prefix")
    if args.vkd3d_prefix and not args.from_upstream:
        parser.error("--vkd3d-prefix requires --from-upstream")
    out = args.out.absolute()
    if os.path.lexists(out):
        parser.error("--out must be a new directory")
    os.umask(0o077)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=".multithreading-") as name:
        work = Path(name).resolve()
        src, app = work / "src", work / "app"
        os.environ.update(TMPDIR=str(work), TMP=str(work), TEMP=str(work),
                          CMAKE_BUILD_PARALLEL_LEVEL="2", CCACHE_DISABLE="1")
        prepare(args.source, src, app, args.from_upstream, dx11=bool(args.dx11), neptune=args.neptune)
        if args.prepare_only:
            src.rename(app / "src")
        else:
            build(args, src, app)
        app.rename(out)
    print("prepared" if args.prepare_only else "built", out)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as exc:
        sys.exit(f"multithreading: {exc}")
