"""Build only the macOS arm64 virgl inputs for the Windows Neptune process server.

Supply two upstream archives, the Khronos gl.xml, the Vulkan include directory
and the PyYAML source package (see sources.json). No install or host runtime.
Use the resulting virgl/ and build/ as CW_VIRGL_SOURCE_DIR and CW_VIRGL_BUILD_DIR.
The link-only dylib is NOT the independently authenticated VMM client.
"""

import argparse
import ctypes
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import runpy
import shlex
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import xml.etree.ElementTree as ET


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
TEMP = ROOT / "target/tmp"
MANIFEST = (HERE / "sources.json").read_bytes()
PINS = json.loads(MANIFEST)
DXN = Path("subprojects/directx-native")
SERVER = "server/virgl_render_server.p/"
OBJECTS = {
    SERVER + "render_server.c.o": "_render_server_main",
    SERVER + "render_common.c.o": "_render_log_init",
    SERVER + "render_state.c.o": "_render_state_init",
    SERVER + "meson-generated_.._.._src_gallium_u_format_table.c.o": "_util_format_description",
}
ARCHIVES = {
    "src/libvirgl.a": "_npt_renderer_init",
    "src/gallium/libgallium.a": "_util_format_has_alpha",
    "src/mesa/libmesa.a": "__mesa_hash_table_create",
    str(DXN / "libdirectx-native.a"): "_dxn_event_signal",
}
DYLIB = "src/libvirglrenderer.1.dylib"
LINK_INPUTS = {**OBJECTS, **ARCHIVES, DYLIB: "_virgl_renderer_init"}
OPTIONS = ["--buildtype=release", "--wrap-mode=nodownload", "--force-fallback-for=directx-native-headers",
           "-Dplatforms=", "-Dvtest=false", "-Dvenus=true", "-Dneptune=true", "-Dcheck-gl-errors=false",
           "-Drender-server-mode=process", "-Drender-server-worker=process", "-Dvulkan-dload=true"]


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def read(path, pin=None):
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as file:
        st = os.fstat(file.fileno())
        require(stat.S_ISREG(st.st_mode) and 0 < st.st_size <= 64 << 20, f"invalid input: {path.name}")
        data = file.read(st.st_size + 1)
    require(len(data) == st.st_size and (pin is None or digest(data) == pin), f"changed input: {path.name}")
    return data


def save(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("xb") as file:
        file.write(data)


def unpack(path, dest, spec):
    # Both tar readers and the file projection see only previously hashed bytes.
    data = read(path, spec["sha256"])
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
        total = 0
        for entry in archive:
            if not entry.isfile():
                continue
            parts = entry.name.split("/")
            require(len(parts) > 1 and parts[0] == spec["root"] and
                    not set(parts).intersection({"", ".", ".."}), "unexpected archive path")
            total += entry.size
            require(total <= 64 << 20, "source budget exceeded")
            save(dest.joinpath(*parts[1:]), archive.extractfile(entry).read())
    require((dest / spec["license"]).is_file(), "missing upstream notice")


def snapshot(src, glob, dest, expected):
    check = hashlib.sha256()
    for file in sorted(src.glob(glob)):
        data = read(file)
        check.update(file.name.encode() + b"\0" + hashlib.sha256(data).digest())
        save(dest / file.name, data)
    require(check.hexdigest() == expected, f"unexpected file set: {src.name}")


def replace_once(path, before, after):
    data = path.read_text()
    require(data.count(before) == 1, "unexpected source: " + path.name)
    path.write_text(data.replace(before, after))


def prepare(a, work, sdk):
    src = work / "virgl"
    unpack(a.virgl, src, PINS["virgl"])
    unpack(a.dxn, src / DXN, PINS["dxn"])
    snapshot(a.yaml, "*.py", work / "python/yaml", PINS["pyyaml_6.0.3_python_only"])
    for folder, pin in PINS["headers_1.4.363.0"].items():
        snapshot(a.headers / folder, "*.h", work / "include" / folder, pin)

    gl = PINS["gl"]
    read(sdk / "System/Library/Frameworks/OpenGL.framework/Headers/gl3.h", gl["gl3.h"])
    registry = read(a.gl_xml, gl["sha256"])
    save(work / "gl.xml", registry)
    save(work / "notices/Khronos-GL.txt", ET.fromstring(registry).findtext("comment").encode())
    # Use only the pinned in-tree GL emitter, not the lab's build/install script.
    emitter = work / "apple_gl.py"
    save(emitter, read(ROOT / gl["generator"], gl["generator_sha256"]))
    runpy.run_path(str(emitter))["configure"](src, work / "gl.xml", sdk)

    # Same Darwin-only Vulkan loader projection as the original bridge. CW12
    # has its own @rpath loader in neptune12/loader.c; neither uses a system ICD.
    loader = src / "src/venus/vkr_library.c"
    text = loader.read_text()
    begin = text.index('   lib->handle = dlopen("libvulkan.dylib"')
    end = text.index("#else", begin)
    replace_once(loader, text[begin:end],
                 '   lib->handle = dlopen("@loader_path/../lib/libMoltenVK.dylib", RTLD_NOW | RTLD_LOCAL);\n')
    # The broker provides the executable. Never embed the Meson staging path.
    replace_once(src / "meson.build", """'"' + render_server_install_dir / 'virgl_render_server' + '"'""",
                 """'""'""")
    # This target is for linking only, not an installed/signed renderer.
    replace_once(src / "src/meson.build", "   virglrenderer_sources,\n",
                 "   virglrenderer_sources,\n   link_args : ['-Wl,-no_adhoc_codesign'],\n")
    for name, pin in PINS["prepared"].items():
        read(work / name, pin)


def runner(a, work, tools, sdk):
    for sub in ("tmp", "home", "cache", "modules"):
        (work / sub).mkdir()
    env = dict(PATH=os.pathsep.join(map(str, (tools, Path(sys.executable).parent, a.ninja.parent,
                                                a.meson.parent, "/usr/bin", "/bin", "/usr/sbin"))),
               HOME=work / "home", CFFIXED_USER_HOME=work / "home", TMPDIR=work / "tmp",
               TMP=work / "tmp", TEMP=work / "tmp", XDG_CACHE_HOME=work / "cache",
               XCRUN_NO_CACHE="1", CLANG_MODULE_CACHE_PATH=work / "modules", LC_ALL="C",
               PYTHONNOUSERSITE="1", PYTHONDONTWRITEBYTECODE="1", PYTHONPATH=work / "python",
               DEVELOPER_DIR=a.developer, SDKROOT=sdk, MACOSX_DEPLOYMENT_TARGET="15.0",
               CC=tools / "clang", CXX=tools / "clang++", OBJC=tools / "clang", NINJA=a.ninja,
               CPPFLAGS="-I" + shlex.quote(str(work / "include")),
               OBJCFLAGS="-I" + shlex.quote(str(work / "include")),
               LDFLAGS="-Wl,-headerpad_max_install_names", PKG_CONFIG_LIBDIR=work / "empty",
               ZERO_AR_DATE="1", OMP_NUM_THREADS="2", CMAKE_BUILD_PARALLEL_LEVEL="2",
               CCACHE_DISABLE="1", SCCACHE_DISABLE="1")
    profile = ('(version 1)(allow default)(deny network*)(deny file-write*)'
               '(allow file-write* (subpath (param "WORK")) (literal "/dev/null"))'
               '(deny process-exec (regex #"/(git|codesign|curl|wget)$"))')

    def run(*cmd):
        p = subprocess.run(["/usr/bin/sandbox-exec", "-D", f"WORK={work}", "-p", profile, *cmd],
                           cwd=work, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                           stderr=subprocess.STDOUT, text=True, errors="replace")
        require(p.returncode == 0, f"{Path(cmd[0]).name} exited {p.returncode}:\n{p.stdout[-3500:]}")
        return p.stdout
    return run


def floor():
    require(shutil.disk_usage(TEMP).free >= 301 << 30, "need 300 GiB reserve plus build headroom")


def compile_inputs(a, work, run, tools):
    versions = {"meson": run(a.meson, "--version").strip(), "ninja": run(a.ninja, "--version").strip(),
                "clang": run(tools / "clang", "--version").splitlines()[0]}
    require(versions["meson"] == "1.12.1" and versions["ninja"] == "1.13.2" and
            "Apple clang version 21.0.0" in versions["clang"], f"unexpected tools: {versions}")
    run(a.meson, "setup", "build", "virgl", "--prefix=/", *OPTIONS)
    # Check config at configure time; Meson must have selected the Darwin process worker.
    build = work / "build"
    read(build / "config.h", PINS["generated"]["config.h"])
    read(build / "src/virgl-version.h", PINS["generated"]["src/virgl-version.h"])
    rules = (build / "build.ninja").read_text()
    for name in LINK_INPUTS:
        require(f"\nbuild {name}: " in rules, f"missing Ninja target: {name}")
    floor()
    print("Building Windows Neptune server link inputs only (-j2)", flush=True)
    run(a.ninja, "-C", "build", "-j2", *LINK_INPUTS)
    return versions


def collect(work, run, tools):
    build = work / "build"
    out = work / "result"
    require(not (build / "server/virgl_render_server").exists(), "unexpected upstream server")
    require({p.name for p in (build / SERVER).glob("*.o")} == {Path(p).name for p in OBJECTS},
            "unexpected upstream server object")
    for name, pin in PINS["generated"].items():
        save(out / "build" / name, read(build / name, pin))
    snapshot(build / "src", "vkr_*_gen.h", out / "build/src", PINS["vkr_generated_headers"])

    for name, required in LINK_INPUTS.items():
        path = build / name
        data = read(path)
        require(os.fsencode(work) not in data and os.fsencode(ROOT) not in data,
                f"embedded build path: {name}")
        if name in ARCHIVES:
            require(data.startswith(b"!<arch>\n"), f"not a self-contained static library: {name}")
        else:
            # Little-endian 64-bit Mach-O, CPU_TYPE_ARM64, MH_OBJECT or MH_DYLIB.
            kind = 6 if name == DYLIB else 1
            require(data[:8] == bytes.fromhex("cffaedfe0c000001") and int.from_bytes(data[12:16], "little") == kind,
                    f"wrong Mach-O target: {name}")
        # Require the declared interface on the intended object, not an
        # inlinable static helper or another archive's copy of the symbol.
        listing = run(tools / "nm", "-arch", "arm64", "-U", "-j", path)
        symbols = {line.strip() for line in listing.splitlines()}
        require(required in symbols, f"{name}: missing definition {required}")
        require("_main" not in symbols, f"{name}: unexpected upstream entry point")
        save(out / "build" / name, data)
    commands = run(tools / "otool", "-l", build / DYLIB)
    linked = run(tools / "otool", "-L", build / DYLIB).splitlines()[1:]
    deps = [line.split(" (compatibility version", 1)[0].strip() for line in linked]
    require(deps and deps[0] == "@rpath/libvirglrenderer.1.dylib" and
            all(dep.startswith(("/usr/lib/", "/System/Library/")) for dep in deps[1:]) and
            "LC_CODE_SIGNATURE" not in commands and "LC_RPATH" not in commands,
            f"unexpected dylib layout: {deps}, signature={'LC_CODE_SIGNATURE' in commands}, "
            f"rpath={'LC_RPATH' in commands}")
    return deps


def publish(out, result):
    # Do not replace even an empty directory, including one created during this build.
    rename = ctypes.CDLL(None, use_errno=True).renamex_np
    rename.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint]
    rename.restype = ctypes.c_int
    if rename(os.fsencode(result), os.fsencode(out), 4):  # RENAME_EXCL
        code = ctypes.get_errno()
        raise OSError(code, os.strerror(code))


def build(a, work):
    sdk = a.developer / "Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk"
    tools = a.developer / "Toolchains/XcodeDefault.xctoolchain/usr/bin"
    prepare(a, work, sdk)
    # Keep only the verified source projection, not Meson metadata or private paths.
    result = work / "result"
    for folder in ("virgl", "include", "notices"):
        shutil.copytree(work / folder, result / folder)
    run = runner(a, work, tools, sdk)
    versions = compile_inputs(a, work, run, tools)
    deps = collect(work, run, tools)
    floor()

    save(result / "notices/sources.json", MANIFEST)
    paths = sorted(f for f in result.rglob("*") if f.is_file())
    files = {p.relative_to(result).as_posix(): digest(p.read_bytes()) for p in paths}
    checks = "".join(f"{h}  {p}\n" for p, h in files.items()).encode()
    save(result / "SHA256SUMS", checks)
    receipt = dict(schema=1, target="neptune-window-link-only", arch="arm64", versions=versions,
                   options=OPTIONS, deployment_target="15.0", dylib_dependencies=deps,
                   builder=digest(read(HERE / "build.py")), sources=digest(MANIFEST),
                   sha256sums=digest(checks), files=len(files),
                   link_inputs={n: files["build/" + n] for n in LINK_INPUTS})
    data = (json.dumps(receipt, indent=2, sort_keys=True) + "\n").encode()
    save(result / "receipt.json", data)
    publish(a.out, result)
    print("receipt.json", digest(data), "files", len(files))


def main():
    p = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    p.add_argument("--virgl", type=Path, required=True, help="virglrenderer source .tar.gz")
    p.add_argument("--dxn", type=Path, required=True, help="virgl directx-native .tar.gz, not DXMT's")
    p.add_argument("--gl-xml", type=Path, required=True, help="Khronos OpenGL registry")
    p.add_argument("--yaml", type=Path, required=True, help="PyYAML 6.0.3 yaml/ package")
    p.add_argument("--headers", type=Path, required=True, help="Vulkan include/ with vulkan/ and vk_video/")
    p.add_argument("--meson", type=Path, required=True)
    p.add_argument("--ninja", type=Path, required=True)
    p.add_argument("--developer", type=Path, default="/Applications/Xcode.app/Contents/Developer")
    p.add_argument("--out", type=Path, required=True, help="new direct child of this tree's target/tmp")
    a = p.parse_args()
    require(sys.flags.isolated and sys.flags.no_site and sys.dont_write_bytecode, "use python3 -IBS")
    require(sys.platform == "darwin" and platform.machine() == "arm64" and os.geteuid() != 0,
            "requires an unprivileged Apple Silicon Mac")
    os.umask(0o077)
    a.out = a.out.absolute()
    require(TEMP.resolve(strict=True) == TEMP and a.out.parent == TEMP and not os.path.lexists(a.out)
            and not any(c in str(a.out) for c in "$;\r\n"), "unsafe or existing output")
    floor()
    for name in ("developer", "meson", "ninja", "yaml", "headers"):
        setattr(a, name, getattr(a, name).resolve(strict=True))
    with tempfile.TemporaryDirectory(dir=TEMP, prefix=".neptune-virgl-") as tmp:
        build(a, Path(tmp))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, tarfile.TarError) as exc:
        sys.exit(f"virgl: {exc}")
