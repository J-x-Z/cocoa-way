# SPDX-License-Identifier: GPL-3.0-or-later
"""Offline x64 VKD3D-Proton 3.2 + Veneer + Cocoa-Way IA pair (macOS arm64).

python3 -IBS native/guest/proton/vkd3d/build.py --sources ARCHIVES --sdk AETHER \
    --output target/tmp/vkd3d-3.2
Supply the ten files named in source-lock.json, Meson 1.12.1 and Ninja 1.13.2.
Use --topology-c instead of --sdk AETHER for the pinned C translation. While
both C pins are null the build reports measurements and refuses publication.
No checkout, install, Wine or PE execution.
"""
import argparse
from hashlib import file_digest, sha256
import json
import os
from pathlib import Path
import runpy
import shutil
import stat
import subprocess
import sys
import tempfile


HERE = Path(__file__).resolve().parent
TEMP = HERE.parents[3] / "target/tmp"
TOPOLOGY = HERE.parent / "topology"
LOCK = HERE / "source-lock.json"
SDK = "99e3a83c048915b1d0b03572503fe48b72782d82c2994f25929f5a551249b76b"
PATCH = HERE / "0008-cw-checked-texel-and-x64-abi.patch"
PATCHES = ("0002-coarse-texel-alignment.patch", "0003-query-resolve-words.patch",
           "0004-decompression-count-array.patch")
TOOLS = {"meson": "1.12.1", "ninja": "1.13.2"}
OPTIONS = ("--wrap-mode=nodownload", "--buildtype=release", "--strip", "-Db_ndebug=true",
           "-Dc_link_args=-Wl,--no-insert-timestamp", "-Dcpp_link_args=-Wl,--no-insert-timestamp")
FRONT = Path("libs/d3d12/d3d12.dll")
CORE = Path("libs/d3d12core/d3d12core.dll")
KEY = "cw_ia_key_v1.obj"
C_SOURCE_SHA = "0c186113d09be98daa10171d55b8381b6870dd2705d872b09923147aa1f480c9"
C_NOTICE = (b"The Aether IA policy in MODIFIED.txt is translated from topology.aeth by\n"
            b"Cocoa-Way topology/prepare.py and compiled as C with LLVM-MinGW.\n"
            b"No Aether SDK was used to build this VKD3D pair. GPL-3.0-or-later.\n")
EPOCH = "1796342400"


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def sha(path, expected=None):
    with path.open("rb") as f:
        value = file_digest(f, "sha256").hexdigest()
    require(not expected or value == expected, f"unexpected {path.name}: {value}")
    return value


def topology_c_pins(components):
    pins = components["topology_c"]
    require(isinstance(pins, dict) and set(pins) == {KEY, CORE.name}, "invalid topology_c inventory")
    for name, pin in pins.items():
        require(isinstance(pin, list) and len(pin) == 2 and type(pin[0]) is int and pin[0] > 0
                and isinstance(pin[1], str) and len(pin[1]) == 64 and pin[1] != "0" * 64
                and all(c in "0123456789abcdef" for c in pin[1]),
                f"missing or invalid approved topology_c pin for {name} in components.json")
    return pins


def reserve():
    require(shutil.disk_usage(TEMP).free >= 302 << 30, "need 300 GiB reserve plus build space")


def sandbox_runner(work, *tool_dirs):
    tools = work / "tools"
    tmp = work / "tmp"
    tmp.mkdir()
    env = dict(PATH=os.pathsep.join(map(str, (tools / "bin", *tool_dirs,
                                             Path(sys.executable).parent, "/usr/bin", "/bin"))),
               HOME=tmp, CFFIXED_USER_HOME=tmp, TMPDIR=str(tmp) + "/", TMP=tmp, TEMP=tmp, LC_ALL="C",
               XDG_CACHE_HOME=tmp, CLANG_MODULE_CACHE_PATH=tmp / "modules", CCACHE_DISABLE="1",
               PYTHONDONTWRITEBYTECODE="1", PYTHONNOUSERSITE="1", SOURCE_DATE_EPOCH=EPOCH,
               COPYFILE_DISABLE="1", XCRUN_NO_CACHE="1", LLVM_THREAD_POOL_SIZE="1", OMP_NUM_THREADS="1")
    profile = ('(version 1)(allow default)(deny network*)(deny file-write*)'
               '(allow file-write* (subpath (param "WORK")) (literal "/dev/null"))'
               '(deny process-exec (regex #"/(git|codesign|curl|wget)$"))')

    def run(*argv, cwd=work, stdin=subprocess.DEVNULL):
        p = subprocess.run(["/usr/bin/sandbox-exec", "-D", f"WORK={work}", "-p", profile, *argv],
                           env=env, cwd=cwd, stdin=stdin, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                           text=True, errors="replace")
        require(p.returncode == 0, f"{Path(argv[0]).name} exited {p.returncode}:\n{p.stdout[-3200:]}")
        return p.stdout

    return run


def runner(a, work):
    run = sandbox_runner(work, a.meson.parent, a.ninja.parent)
    for tool, version in TOOLS.items():
        require(run(getattr(a, tool), "--version").strip() == version, f"need {tool} {version}")
    return run


def source_lock():
    data = LOCK.read_bytes()
    require(sha256(data).hexdigest() == "ab0812ce8d6324e69554e980c49f962e1fcf2cf0f4cb476fa19f6d73bcfdaa03",
            "unexpected " + LOCK.name)
    return json.loads(data)


def unpack_archive(path, expected, work, dest, run, *options):
    dest.mkdir(parents=True, exist_ok=True)
    # Authenticate the exact stream passed to tar, including the tool symlinks.
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as f, tempfile.TemporaryFile(dir=work) as copied:
        st = os.fstat(f.fileno())
        require(stat.S_ISREG(st.st_mode) and 0 < st.st_size < 160 << 20, "invalid " + path.name)
        shutil.copyfileobj(f, copied, 1024 * 1024)
        copied.seek(0)
        require(file_digest(copied, "sha256").hexdigest() == expected, "changed " + path.name)
        copied.seek(0)
        run("/usr/bin/tar", "-xf", "-", *options, cwd=dest, stdin=copied)


def unpack(a, work, run):
    lock = source_lock()
    for name, spec in lock.items():
        dest = work / "tools"
        options = []
        if "directory" in spec:
            dest = work / "src" / spec["directory"]
            options = ["--strip-components=1"]
        elif name == "mingw.tar.xz":
            options = ["--strip-components=1", *("--exclude=*/" + arch + "-w64-mingw32/*"
                        for arch in ("i686", "armv7", "aarch64", "arm64ec"))]
        unpack_archive(a.sources / name, spec["sha256"], work, dest, run, *options)
    return {k.removesuffix(".tar.gz"): work / "src" / s["directory"]
            for k, s in lock.items() if "directory" in s}


def sdk_tools(sdk):
    manifest = sdk / "manifest.json"
    sha(manifest, SDK)
    tools = {item["name"]: item for item in json.loads(manifest.read_bytes())["artifacts"]}
    for name in ("aethc-core", "llvm/bin/clang", "llvm/bin/opt", "llvm/bin/llc"):
        p = sdk / name
        require(p.resolve(strict=True) == p and p.stat().st_size == tools[name]["bytes"], name)
        sha(p, tools[name]["sha256"])


def compile_c_key(work, generated, run, pin):
    source = generated / "cw_ia_key_v1.c"
    sha(source, C_SOURCE_SHA)
    tools = work / "tools/bin"
    run(tools / "x86_64-w64-mingw32-clang", "-std=c11", "-O3", "-ffreestanding",
        "-Wall", "-Wextra", "-Werror", "-c", source.name, "-o", KEY, cwd=generated)
    key = generated / KEY
    with key.open("rb") as f:
        require(f.read(2) == b"\x64\x86" and 60 <= os.fstat(f.fileno()).st_size <= 1 << 20,
                "expected AMD64 COFF topology key")
    symbols = run(tools / "llvm-nm", "--defined-only", "--extern-only", key)
    require(symbols.split()[1:] == ["T", "cw_ia_key_v1"]
            and not run(tools / "llvm-nm", "--undefined-only", key).strip(),
            "unexpected C topology key ABI")
    require([key.stat().st_size, sha(key)] == pin, "changed C topology key")


def overlay(a, work, src, run, c_pins):
    root = src["vkd3d"]
    sha(PATCH, "03ad279306e868b3f1cb75be517f93afa71bb4d805739fc0d1ef09fab00b7e6c")
    patches = [src["veneer"] / "patches/vkd3d-proton" / name for name in PATCHES] + [PATCH]
    for patch in patches:
        run("/usr/bin/patch", "-f", "-F", "0", "-p1", "-i", patch, cwd=root)

    script = TOPOLOGY / "prepare.py"
    sha(script, "4bb99e75e10224739857a1842e434564d34bf677d9e0b80285fa2451376342d8")
    generated = work / "ia"
    command = [sys.executable, "-IBS", script, "--source", root, "--out", generated]
    key = generated / KEY
    if c_pins is None:
        sdk_tools(a.sdk)
        run(*command, "--sdk", a.sdk)
        sha(key, "81cc4f08a5e43cb291fb42e6ffd8a49c73b2f7d5f8c3384f8ad21a5405423d56")
    else:
        run(*command)
        compile_c_key(work, generated, run, c_pins[KEY])
    # Use the exact state changes but link the COFF directly, not as an
    # archive member. The two placements produce different PE layouts.
    delta = (generated / "topology.patch").read_bytes()
    state, _ = delta.split(b"--- a/libs/vkd3d/meson.build\n")
    only = generated / "state.patch"
    only.write_bytes(state)
    run("/usr/bin/patch", "-f", "-F", "0", "-p1", "-i", only, cwd=root)
    sha(root / "libs/vkd3d/state.c", "d647a396f8d9961b1414d4e3ff3187785b723ddea007eef28c5e871823efe0f2")

    # 0008 fixes both values. Keep generated-header dependencies (and Meson's
    # build-root include path) without querying any enclosing repository.
    meson = root / "meson.build"
    text = meson.read_text()
    for name in ("vkd3d_build", "vkd3d_version"):
        start = text.index(name + " = vcs_tag(")
        end = text.index("\n\n", start)
        rule = (f"{name} = custom_target('{name}', input: '{name}.h.in', output: '{name}.h', "
                "command: ['/bin/cp', '@INPUT@', '@OUTPUT@'])")
        text = text[:start] + rule + text[end:]
    meson.write_text(text)
    return patches + [only], key


def compile_pair(a, work, root, run, key):
    tools = work / "tools"
    glsl = tools / "glslang/16.7.0"
    spv = tools / "spirv-tools/1.4.370.0"
    # Set DYLD only for the unmodified Homebrew shader compiler.
    shader = ["/usr/bin/env", f"DYLD_LIBRARY_PATH={glsl}/lib:{spv}/lib", str(glsl / "bin/glslang")]
    (work / "shader.ini").write_text(f"[binaries]\nglslang = {shader!r}\n")
    build = work / "build64"
    run(a.meson, "setup", "--cross-file", root / "build-win64.txt", "--cross-file", "shader.ini",
        "--native-file", "shader.ini", *OPTIONS, "--prefix", work / "unused-prefix", build, root)

    # Alter only this target's generated link rule. Keep Meson's .def, resource,
    # object and library ordering and the original thin archive membership.
    ninja = build / "build.ninja"
    head, tail = ninja.read_text().split(f"\nbuild {CORE}: cpp_LINKER ")
    state_rule = head.split("build libs/vkd3d/libvkd3d-proton.a.p/state.c.obj: ", 1)[-1].split("\n\n", 1)[0]
    require(" -I. " in state_rule and "vkd3d_build.h" in state_rule, "missing generated headers")
    block, rest = tail.split("\n\n", 1)
    require(block.count("main.c.obj |") == 1 and block.count("\n LINK_ARGS = ") == 1 and
            block.endswith("-Wl,--end-group") and "--no-insert-timestamp" in block,
            "unexpected d3d12core link rule")
    shutil.copyfile(key, build / "ia.obj")
    block = block.replace("main.c.obj |", "main.c.obj ia.obj |") + " -Wl,--threads=1,--strip-all"
    ninja.write_text(f"{head}\nbuild {CORE}: cpp_LINKER {block}\n\n{rest}")
    reserve()
    backend = "C" if a.topology_c else "Aether"
    print(f"Compiling x64 d3d12 + {backend} d3d12core (-j2)", flush=True)
    run(a.ninja, "-C", build, "-j2", FRONT, CORE)
    state = build / "libs/vkd3d/libvkd3d-proton.a.p/state.c.obj"
    sha(state, "bef096fee1dc0c881ad41ee407003f25c592c1ade9d05b073cd01647e869e2b0")
    require(" U cw_ia_key_v1" in run(tools / "bin/llvm-nm", "--undefined-only", state),
            "missing topology key call")
    dist = work / "result"
    dist.mkdir(mode=0o700)
    run(tools / "bin/llvm-strip", "--strip-all", "-o", dist / FRONT.name, build / FRONT)
    shutil.copyfile(build / CORE, dist / CORE.name)
    return dist, state


def package(work, src, patches, key, dist, state, c_pins):
    components = json.loads((HERE.parent / "components.json").read_bytes())
    files = {p.name: [p.stat().st_size, sha(p)] for p in (dist / FRONT.name, dist / CORE.name)}
    require(files[FRONT.name] == components["dx12"][FRONT.name], "changed d3d12.dll")
    if c_pins is None:
        require(files[CORE.name] == components["topology"][CORE.name], "changed Aether d3d12core.dll")
    else:
        require(c_pins == components["topology_c"], "topology_c pins changed during build")
        measured = {KEY: [key.stat().st_size, sha(key)], CORE.name: files[CORE.name]}
        require(measured == c_pins, "changed C topology key or d3d12core.dll")
    for name in files:
        (dist / name).chmod(0o400)
    notices = dist / "notices"
    for name, tree in {**src, "llvm-mingw": work / "tools", "glslang": work / "tools/glslang/16.7.0",
                       "spirv-tools": work / "tools/spirv-tools/1.4.370.0"}.items():
        dest = notices / name
        dest.mkdir(parents=True)
        for item in (*tree.glob("LICENSE*"), tree / "AUTHORS", tree / "COPYING"):
            if item.is_dir():
                shutil.copytree(item, dest / item.name)
            elif item.is_file():
                shutil.copyfile(item, dest / item.name)
        require(any(dest.iterdir()), "missing attribution: " + name)
    (notices / "MODIFIED.txt").write_text(
        "Modified VKD3D-Proton 3.2 (LGPL-2.1-or-later), not an upstream binary.\n"
        "Veneer 0002/0003/0004 by Benehiko and contributors (GPL-3.0-or-later).\n"
        "Cocoa-Way 0008: checked texel views and x64 ABI; Aether IA topology (GPL-3.0-or-later).\n")
    shutil.copyfile(LOCK, dist / LOCK.name)
    record = dict(schema=1, executed_pe=False, target="x86_64-w64-mingw32", sdk=SDK, tools=TOOLS,
                  epoch=EPOCH, options=OPTIONS, builder=sha(Path(__file__)), sources=sha(LOCK),
                  patches={p.name: sha(p) for p in patches}, key=sha(key), state=sha(state), dlls=files)
    if c_pins is not None:
        (notices / "TOPOLOGY-C.txt").write_bytes(C_NOTICE)
        record.update(sdk=None, topology="c", key_source=C_SOURCE_SHA)
    (dist / "receipt.json").write_text(json.dumps(record, indent=2, sort_keys=True) + "\n")
    reserve()
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--sources", type=Path, required=True, help="directory of ten pinned source/tool archives")
    backend = parser.add_mutually_exclusive_group(required=True)
    backend.add_argument("--sdk", type=Path, help="Aether SDK with manifest " + SDK)
    backend.add_argument("--topology-c", action="store_true", help="build the same IA policy via LLVM-MinGW C")
    parser.add_argument("--output", type=Path, required=True,
                        help="new target/tmp/NAME or target/tmp/KIT/vkd3d for --build-root")
    for tool, version in TOOLS.items():
        parser.add_argument("--" + tool, type=Path, default=shutil.which(tool), help=f"{tool} {version}")
    a = parser.parse_args()
    require(sys.flags.isolated and sys.flags.no_site and sys.dont_write_bytecode, "use python3 -IBS")
    require(sys.platform == "darwin" and os.uname().machine == "arm64" and os.geteuid() != 0,
            "unprivileged macOS arm64 required")
    os.umask(0o077)
    out = a.output.absolute()
    require(out.name not in ("", ".", "..") and ":" not in out.name and TEMP.resolve() == TEMP,
            "unsafe output directory")
    TEMP.mkdir(mode=0o700, parents=True, exist_ok=True)
    assembler = runpy.run_path(str(HERE.parent / "prepare.py"))
    if out.parent != TEMP:
        require(out.name == "vkd3d" and out.parent.parent == TEMP
                and assembler["external"](out.parent) == HERE.stat().st_dev,
                "expected target/tmp/KIT/vkd3d on this checkout volume")
    require(TEMP.resolve(strict=True) == TEMP and not os.path.lexists(out), "unsafe or existing output")
    parent = out.parent.stat()
    require(a.meson and a.ninja, "missing Meson or Ninja")
    a.meson, a.ninja = a.meson.absolute(), a.ninja.absolute()
    a.sources = a.sources.resolve(strict=True)
    c_pins = None
    if a.topology_c:
        c_pins = topology_c_pins(json.loads((HERE.parent / "components.json").read_bytes()))
    else:
        a.sdk = a.sdk.resolve(strict=True)
    reserve()
    with tempfile.TemporaryDirectory(dir=TEMP, prefix=".vkd3d-") as tmp:
        work = Path(tmp)
        run = runner(a, work)
        print("Checking archives, toolchain and IA topology", flush=True)
        src = unpack(a, work, run)
        patches, key = overlay(a, work, src, run, c_pins)
        dist, state = compile_pair(a, work, src["vkd3d"], run, key)
        files = package(work, src, patches, key, dist, state, c_pins)
        assembler["publish"](dist, out, parent)
    print(json.dumps(files, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError) as error:
        sys.exit(f"vkd3d: {error}")
