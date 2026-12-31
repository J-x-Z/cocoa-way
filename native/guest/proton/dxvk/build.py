"""Build the verified, modified DXVK v2.6 i386 pair offline (macOS, Python 3.12+).

DXVK: Philip Rebohle, Joshua Ashton, Robin Kertels, Jeffrey Ellison and
contributors, zlib/libpng license. The package contains the upstream notices,
dependency licenses and an explicit modification notice.
"""
import argparse
import gzip
from hashlib import file_digest, sha256
import io
import json
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import sys
import tarfile
import tempfile


LLVM = "llvm-mingw-20261215-ucrt-macos-universal"
MINGW_SHA = "b4351e7d29b9b0a706802a29e9006b0c617e06608d8d781d521d463c783bf46c"
VERSION = "v2.6-cwq1"
PATCH = Path(__file__).resolve().with_name("query-capability.patch")
PATCH_SHA = "ac7aabbf58bbc6eb8c09de19e59861d309f34f9cbd46ac8a5a726b8ce4636dfe"
ARCHIVE_SHA = "9e95a121d7bf4122412036a1b746b6597aae7a7e3ed06a9dfb45ef467240ecb8"
DLLS = {
    "d3d11.dll": (3940352, "a048da238cfb41c5769eeb9cf2de8c2299ec29ac75c41a6dce445f76e6b6a0ce"),
    "dxgi.dll": (2572288, "f9be3d063c6458805001d0a91084d306eb41f5867a759211d50ccc1e280d2532"),
}
TOOLS = {
    LLVM: "efdb87e35f897d1f8ebd217eeff163cc2f83607ef87a87d2386d481fdee12dd7",
    "16.7.0": "d65f7055e9a7ffdfcf890a84f6cf638cbe72a376a86364412b01908ecb170266",
    "1.4.370.0": "ba84015e9bb503df88c7dc7dcab87ceb09f0b3767d09342f931af4804127072d",
}
VERSIONS = {"meson": "1.12.1", "ninja": "1.13.2"}
SHADERS = {"glslang": "16.7.0", "spirv-tools": "1.4.370.0"}
# Archive name, destination, upstream project, commit and compressed SHA-256.
SOURCES = {
    "dxvk": (".", "https://github.com/doitsujin/dxvk", "ad253b8a7e20b7cf16fce7d1c505928a434eac29",
             "c727fa2c4ed0e00e408e35b6ce38cb511a5a847ce20cbd510059e61f7cb98d65"),
    "vulkan": ("include/vulkan", "https://github.com/KhronosGroup/Vulkan-Headers",
               "234c4b7370a8ea3239a214c9e871e4b17c89f4ab", "b5dc57fc79fade0a2bc563bdbacf4f0902d0144c5ba85e9e162ab2995f9ac2ea"),
    "spirv": ("include/spirv", "https://github.com/KhronosGroup/SPIRV-Headers",
              "8b246ff75c6615ba4532fe4fde20f1be090c3764", "cfeed5f9a97d12a9761a26e7f5bd10fedb1a8ce92033075151ae3bc7206fc229"),
    "libdisplay-info": ("subprojects/libdisplay-info", "https://gitlab.freedesktop.org/JoshuaAshton/libdisplay-info",
                        "275e6459c7ab1ddd4b125f28d0440716e4888078", "c83c3e600f90a3ac98932e9259de62ad8ad3a65dd5efb1d2abcb1e4d1c8f494a"),
}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(p):
    with p.open("rb") as f:
        return file_digest(f, "sha256").hexdigest()


def tree_sha(root):
    h = sha256()
    for p in sorted(root.rglob("*")):
        name = str(p.relative_to(root)).encode()
        if p.is_symlink():
            data = b"L" + os.readlink(p).encode()
        elif p.is_file():
            data = b"F" + bytes.fromhex(digest(p))
        else:
            continue
        h.update(name + b"\0" + data + b"\0")
    return h.hexdigest()


def shader_arguments(parser):
    for name, version in SHADERS.items():
        parser.add_argument("--" + name, required=True, type=Path,
                            help=f"{version} prefix or pinned {name}.tar.gz")


def shader_tools(args, work):
    roots = {name: getattr(args, name.replace("-", "_")) for name in SHADERS}
    archives = {name: path for name, path in roots.items() if path.is_file()}
    if archives:
        # The argument, not the filename, selects the authenticated bottle.
        vk = runpy.run_path(str(Path(__file__).resolve().parents[1] / "vkd3d/build.py"))
        lock = vk["source_lock"]()
        run = vk["sandbox_runner"](work)
        dest = work / "tools"
        for name, path in archives.items():
            vk["unpack_archive"](path, lock[name + ".tar.gz"]["sha256"], work, dest, run)
            roots[name] = dest / name / SHADERS[name]
    for name, version in SHADERS.items():
        tool = roots[name]
        require(tool.is_dir() and tree_sha(tool) == TOOLS[version], "changed tool tree: " + version)
    args.glslang, args.spirv_tools = roots["glslang"], roots["spirv-tools"]


def check_tools(args, work):
    llvm = args.llvm_mingw
    if llvm.is_file():
        # Only the host tools, generic headers and i686 sysroot were used.
        omit = ["--exclude=*/" + arch + "-w64-mingw32/*" for arch in ("x86_64", "armv7", "aarch64", "arm64ec")]
        with llvm.open("rb") as stream:
            require(file_digest(stream, "sha256").hexdigest() == MINGW_SHA, "wrong LLVM-MinGW release")
            stream.seek(0)
            subprocess.run(["/usr/bin/tar", "-xf", "-", *omit], stdin=stream, cwd=work, check=True,
                           env=dict(TMPDIR=str(work) + "/", HOME=str(work), PATH="/usr/bin:/bin"))
        llvm = work / LLVM
    require(llvm.is_dir() and tree_sha(llvm) == TOOLS[LLVM], "changed tool tree: " + LLVM)
    shader_tools(args, work)
    return llvm


def prepare(inputs, work):
    for name, (dest, _, commit, expected) in SOURCES.items():
        data = (inputs / (name + ".tar.gz")).read_bytes()
        require(sha256(data).hexdigest() == expected, "changed source: " + name)
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as t:
            require(t.pax_headers.get("comment") == commit, "wrong source commit")
            for m in t:
                if m.isdir():
                    continue
                require(m.isfile(), "unexpected source member")
                t.extract(m.replace(name=m.name.split("/", 1)[1]), work / "src" / dest, filter="data")


def runner(args, work, llvm):
    commands = {"meson": args.meson, "ninja": args.ninja}
    path = [llvm / "bin", args.glslang / "bin", args.meson.parent, args.ninja.parent,
            Path(sys.executable).parent, Path("/usr/bin"), Path("/bin")]
    env = dict(PATH=os.pathsep.join(map(str, path)),
               HOME=str(work), TMPDIR=str(work) + "/",
               TEMP=str(work), TMP=str(work), XDG_CACHE_HOME=str(work / "cache"),
               CLANG_MODULE_CACHE_PATH=str(work / "modules"), LC_ALL="C", PYTHONDONTWRITEBYTECODE="1",
               PYTHONNOUSERSITE="1", XCRUN_NO_CACHE="1", SOURCE_DATE_EPOCH="1740000000",
               GIT_CEILING_DIRECTORIES=str(work), GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="/dev/null")

    def run(command, *arguments, cwd=work, **kw):
        return subprocess.run([commands.get(command, command), *arguments], cwd=cwd, env=env, check=True, **kw)

    for name, version in VERSIONS.items():
        actual = run(name, "--version", stdout=subprocess.PIPE, text=True).stdout.strip()
        require(actual == version, f"expected {name} {version}, found {actual}")
    return run


OPTIONS = ["--cross-file=src/build-win32.txt", "--cross-file=shader.ini", "--native-file=shader.ini",
            "--buildtype=release", "--wrap-mode=nodownload",
            "--force-fallback-for=libdisplay-info", "-Db_ndebug=if-release", "-Denable_d3d8=false",
            "-Denable_d3d9=false", "-Denable_d3d10=false", "-Dc_args=-mstackrealign",
            "-Dcpp_args=-mstackrealign -include algorithm", "-Dcpp_link_args=-Wl,--no-insert-timestamp,--threads=1"]


def compile_pair(run, work, args):
    # macOS strips inherited DYLD_* when ninja invokes the system shell.
    glslang = ["/usr/bin/env", f"DYLD_LIBRARY_PATH={args.glslang}/lib:{args.spirv_tools}/lib", str(args.glslang / "bin/glslang")]
    (work / "shader.ini").write_text(f"[binaries]\nglslang = {glslang!r}\n")
    run("meson", "setup", "obj", "src", *OPTIONS)
    run("ninja", "-C", "obj", "-j3", "src/d3d11/d3d11.dll", "src/dxgi/dxgi.dll")


def binary(run, work, dist, name):
    out = dist / "x32" / (name + ".dll")
    run("i686-w64-mingw32-strip", "--strip-all", "-o", out, work / "obj/src" / name / out.name)
    pe = out.read_bytes()
    pin = sha256(pe).hexdigest()
    require((len(pe), pin) == DLLS[out.name], f"{out.name} differs from {VERSION}: {pin}")
    require(VERSION.encode() in pe and os.fsencode(work) not in pe, "bad payload " + name)
    report = run("llvm-readobj", "--file-headers", "--coff-exports", "--coff-imports", out,
                 stdout=subprocess.PIPE, text=True).stdout
    require(all(k in report for k in ("COFF-i386", "IMAGE_FILE_DLL", "Magic: 0x10B", "FileAlignment: 4096"))
            and re.search(r"TimeDateStamp: .* \(0x0\)", report) and re.search(r"AddressOfEntryPoint: 0x[1-9A-F]", report),
            "wrong PE type")
    spec = (work / "src/src" / name / (name + ".def")).read_text()
    expected = dict(re.findall(r"(\w+)\s+@(\d+)", spec))
    exports = {s: o for o, s in re.findall(r"Export \{\s+Ordinal: (\d+)\s+Name: (\w+)", report)}
    require(expected and exports == expected, "wrong exports: " + str(exports))
    imports = sorted(re.findall(r"import \{\s+name: (\S+)", report.lower()))
    system = {"kernel32.dll", "user32.dll", "setupapi.dll", "advapi32.dll", "gdi32.dll"}
    if name == "d3d11":
        system.add("dxgi.dll")
    require("kernel32.dll" in imports and all(s in system or s.startswith("api-ms-win-crt-") for s in imports),
            "unexpected runtime dependency: " + str(imports))
    if name == "d3d11":
        require(b"pipelineStatisticsQuery disabled (DXGI_ERROR_UNSUPPORTED)" in pe, "missing gate")
    out.chmod(0o400)
    return dict(sha256=pin, size=len(pe), exports=exports, imports=imports)


def package(run, work, llvm):
    dist = work / "dist"
    dist.mkdir(mode=0o700)
    (dist / "x32").mkdir(mode=0o700)
    dlls = {name: binary(run, work, dist, Path(name).stem) for name in DLLS}
    notice = ("Modified DXVK " + VERSION + " for i386. Not an upstream binary.\n"
              "Changes: query capability and allocation error handling, LLVM build compatibility.\n")
    members = {"x32/" + n: (dist / "x32" / n).read_bytes() for n in dlls}
    members["CW-MODIFIED.txt"] = notice.encode()
    members["licenses/llvm-mingw.txt"] = (llvm / "LICENSE.TXT").read_bytes()
    for name, (dest, *_) in SOURCES.items():
        for p in sorted((work / "src" / dest).glob("LICENSE*")):
            for f in ([p] if p.is_file() else sorted(p.glob("*.txt"))):
                members["LICENSE" if name == "dxvk" else f"licenses/{name}-{f.name}"] = f.read_bytes()
    archive = dist / ("dxvk-" + VERSION + "-x32.tar.gz")
    with archive.open("xb") as raw, gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0, compresslevel=9) as gz:
        with tarfile.open(fileobj=gz, mode="w", format=tarfile.USTAR_FORMAT) as tar:
            for n, data in sorted(members.items()):
                info = tarfile.TarInfo("dxvk-2.6/" + n)
                info.mode, info.size = 0o444, len(data)
                tar.addfile(info, io.BytesIO(data))
    archive.chmod(0o400)
    archive_sha = digest(archive)
    require(archive_sha == ARCHIVE_SHA, f"compressed package differs from {VERSION}: {archive_sha}")
    with tarfile.open(archive) as tar:
        for n, meta in dlls.items():
            require(file_digest(tar.extractfile("dxvk-2.6/x32/" + n), "sha256").hexdigest() == meta["sha256"],
                    "package mismatch")
    report = dict(version=VERSION, upstream="v2.6", executed_pe=False, sources=SOURCES,
                  llvm_archive=MINGW_SHA, tools=TOOLS, options=OPTIONS, script=digest(Path(__file__)),
                  patch=PATCH_SHA, dlls=dlls, archive=archive.name, sha256=archive_sha, **VERSIONS)
    receipt = dist / "receipt.json"
    receipt.write_text(json.dumps(report, sort_keys=True, indent=2) + "\n")
    receipt.chmod(0o400)
    return dist, dict(package=archive.name, sha256=archive_sha, receipt=digest(receipt), dlls=dlls)


def executable(name):
    path = shutil.which(name)
    if not path:
        raise argparse.ArgumentTypeError(f"missing executable: {name}")
    return Path(path).absolute()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sources", required=True, type=Path,
                        help="offline directory containing dxvk.tar.gz, vulkan.tar.gz, spirv.tar.gz and libdisplay-info.tar.gz")
    parser.add_argument("--llvm-mingw", required=True, type=Path, help=LLVM + ".tar.xz or its pinned i686-only tree")
    shader_arguments(parser)
    parser.add_argument("--meson", type=executable, default="meson", help="Meson 1.12.1 executable")
    parser.add_argument("--ninja", type=executable, default="ninja", help="Ninja 1.13.2 executable")
    parser.add_argument("--output", required=True, type=Path, help="new directory on the build volume; parent must exist")
    args = parser.parse_args()
    for name in ("sources", "llvm_mingw", "glslang", "spirv_tools"):
        setattr(args, name, getattr(args, name).resolve(strict=True))
    out = args.output.absolute()
    require(args.sources.is_dir(), "expected a directory of offline archives")
    require(out.parent.is_dir() and not os.path.lexists(out), "expected a fresh output path")
    require(digest(PATCH) == PATCH_SHA, "changed query patch")
    # Keep the entire build and its caches disposable, even on compilation failure.
    with tempfile.TemporaryDirectory(prefix=".dxvk-", dir=out.parent) as tmp:
        work = Path(tmp)
        prepare(args.sources, work)
        llvm = check_tools(args, work)
        run = runner(args, work, llvm)
        run("/usr/bin/patch", "-f", "-F", "0", "-p1", "-i", PATCH, cwd=work / "src")
        compile_pair(run, work, args)
        dist, report = package(run, work, llvm)
        require(not os.path.lexists(out), "output path appeared during build")
        dist.rename(out)
    print(json.dumps(dict(output=str(out), **report)))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, tarfile.TarError, subprocess.CalledProcessError) as exc:
        sys.exit(f"DXVK build failed: {exc}")
