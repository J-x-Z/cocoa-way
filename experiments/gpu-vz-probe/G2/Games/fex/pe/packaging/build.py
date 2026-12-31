"""Rebuild the console and DXVK tarballs from local, signed inputs only."""
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess as sp
import sys
import tarfile
import tempfile

sys.dont_write_bytecode = True
from sources import LIBS, packages
from verify_archives import ARCHIVES, FROZEN, PROBE, SCENE, check_pe, inputs, manifest, pinned, sha, verify
from wine import PE, UNIX, deb, imports, require, split

HERE = Path(__file__).resolve().parent


def inspect(blob, *args):
    return sp.check_output([*args, "-"], input=blob).decode()


def probe(work, console):
    sp.run(["clang", "--target=x86_64-w64-windows-gnu", "-march=x86-64", "-std=c11", "-ffreestanding",
            "-fno-stack-protector", "-nostdinc", "-Wall", "-Wextra", "-Werror", "-Os", "-c",
            HERE / "probe.c", "-o", "probe.obj"], cwd=work, check=True)
    sp.run(["llvm-dlltool", "-m", "i386:x86-64", "-d", HERE / "kernel32.def", "-l", "kernel32.lib"],
           cwd=work, check=True)
    sp.run(["lld-link", "/machine:x64", "/entry:mainCRTStartup", "/subsystem:console", "/nodefaultlib",
            "/timestamp:0", "/dynamicbase", "/nxcompat", "/out:cw-pe.exe", "probe.obj", "kernel32.lib"],
           cwd=work, check=True)
    blob = pinned(work / "cw-pe.exe", PROBE)
    info = inspect(blob, "llvm-readobj", "--file-headers", "--coff-imports")
    require("IMAGE_FILE_MACHINE_AMD64" in info and "IMAGE_SUBSYSTEM_WINDOWS_CUI" in info, "Probe ABI")
    require(imports(blob) == (["kernel32.dll"], []), "Probe imports")
    for dll, keys in (("kernel32.dll", re.findall(r"Symbol: (\w+) ", info)),
                      ("ntdll.dll", ["wine_get_version", "RtlGetVersion"])):
        exports = inspect(console["wine/" + PE + dll], "llvm-readobj", "--coff-exports")
        require(keys and set(keys) <= set(re.findall(r"Name: (\w+)", exports)), "Wine exports: " + dll)
    return blob


def native(paths):
    result = {}
    for pkg, libs in LIBS.items():
        for name, stream in deb(paths[pkg]):
            if name.endswith("/copyright"):
                result["notices/" + pkg] = stream.read()
            if name.startswith("usr/lib/x86_64-linux-gnu/") and ".so" in name:
                blob = stream.read()
                if blob.startswith(b"\x7fELF"):
                    info = inspect(blob, "llvm-readelf", "--wide", "-d")
                    for lib in libs:
                        if "Library soname: [" + lib + "]" in info:
                            result["x64/" + lib] = blob
        require(all("x64/" + lib in result for lib in libs), "Missing SONAME in " + pkg)
    return result


def fex(path, prefix):
    with tarfile.open(path, "r|gz") as tar:
        return {m.name.removeprefix(prefix): tar.extractfile(m).read()
                for m in tar if m.isfile() and m.name.startswith(prefix)}


def check_elf(files):
    names = {Path(name).name for name in files}
    defs, refs = set(), set()
    for name, blob in files.items():
        info = inspect(blob, "llvm-readelf", "--wide", "-h", "-d", "--dyn-syms")
        require("X86-64" in info, name)
        missing = set(re.findall(r"NEEDED.*?\[([^\]]+)\]", info)) - names
        require(not missing, f"{name} needs {missing}")
        for line in info.splitlines():
            row = line.split()
            if len(row) < 8 or not row[0].endswith(":") or row[4] not in ("GLOBAL", "WEAK", "UNIQUE"):
                continue
            symbol = row[7].replace("@@", "@")
            if row[6] != "UND":
                defs.add(symbol)
                if "@@" in row[7]:
                    defs.add(symbol.split("@")[0])
            elif row[4] == "GLOBAL":
                refs.add(symbol)
    require(not refs - defs, f"Missing x64 ELF symbols: {sorted(refs - defs)[:12]}")
    print(len(files), "x64 ELF files checked", flush=True)


def graphics(paths, pins, scene, console, addon):
    wanted = {"usr/lib/dxvk/wine64/d3d11.dll.so": "dxvk/d3d11.dll",
              "usr/lib/dxvk/wine64/dxgi.dll.so": "dxvk/dxgi.dll",
              "usr/share/doc/dxvk-wine64/copyright": "notices/DXVK"}
    for name, stream in deb(paths["dxvk-wine64"]):
        if name in wanted:
            addon[wanted[name]] = stream.read()
    available = {Path(k).name for k in (*console, *addon) if k.startswith(("wine/" + PE, "dxvk/"))}
    for blob in (scene, addon["dxvk/d3d11.dll"], addon["dxvk/dxgi.dll"]):
        check_pe(blob, available)
    thunk = fex(paths["fex-vk.tar.gz"], "fex-vk/")
    require(thunk.pop("x64/libgcc_s.so.1") == console["x64/libgcc_s.so.1"], "x64 GCC mismatch")
    addon.update((k, v) for k, v in thunk.items() if k.startswith(("host/", "x64/", "notices/")))
    pins["thunk-inputs"] = json.loads(thunk["pins.json"])
    pins["scene-external"] = {"sha256": SCENE}


def pack(directory, name, files, pins):
    files["pins.json"] = (json.dumps(pins, indent=2, sort_keys=True) + "\n").encode()
    files["SHA256SUMS"] = manifest({k: hashlib.sha256(v).hexdigest() for k, v in files.items()})
    require(sum(map(len, files.values())) < 235 << 20, "Payload limit")
    path = directory / (name + ".tar.gz")
    with path.open("xb") as target, gzip.GzipFile(fileobj=target, mode="wb", filename="",
                                                mtime=0, compresslevel=3) as gz:
        with tarfile.open(fileobj=gz, mode="w|", format=tarfile.GNU_FORMAT) as tar:
            for key, data in sorted(files.items()):
                item = tarfile.TarInfo(name + "/" + key)
                item.size = len(data)
                if key.endswith((".sh", ".exe", "x86_64-unix/wine")) or key.startswith("wine/bin/"):
                    item.mode = 0o755
                tar.addfile(item, io.BytesIO(data))
    actual = sha(path)
    require(actual == ARCHIVES[name], f"Rebuild differs: {path} SHA-256 {actual}")
    with path.with_suffix(".gz.sha256").open("x") as sidecar:
        sidecar.write(f"{actual}  {path.name}\n")


def build(d, scene):
    scripts = {key: pinned(d / key, digest) for key, digest in FROZEN.items()}
    out = Path(tempfile.mkdtemp(prefix="pack-verify-", dir=d.parent))
    print("Output:", out, flush=True)
    with tempfile.TemporaryDirectory(dir=out) as scratch:
        os.environ.update(HOME=scratch, TMPDIR=scratch, LC_ALL="C", XDG_CACHE_HOME=scratch)
        if os.environ.get("LLVM_BIN"):
            os.environ["PATH"] = os.environ["LLVM_BIN"] + os.pathsep + os.environ["PATH"]
        for script in scripts.values():
            sp.run(["bash", "-n"], input=script, check=True)
        paths, pins = packages(d, Path(scratch))
        console, addon = split(paths)
        console.update(native(paths))
        console["cw-pe.exe"] = probe(Path(scratch), console)
        console["run.sh"] = scripts["run.sh"]
        addon["scene.sh"] = scripts["scene.sh"]
        libs = fex(paths["fex-play.tar.gz"], "fex-play/rootfs/")
        libs.update((k, v) for group in (console, addon) for k, v in group.items()
                    if k.startswith(("x64/", "wine/bin/", "wine/" + UNIX)))
        check_elf(libs)
        graphics(paths, pins, scene, console, addon)
        # Keep the original console receipt independent of add-on-only inputs.
        extra = {"dxvk-wine64", "fex-vk.tar.gz", "thunk-inputs", "scene-external"}
        pack(out, "fex-pe", console, {k: v for k, v in pins.items() if k not in extra})
        pack(out, "fex-pe-dxvk", addon, pins)
    verify(out, scene)


if __name__ == "__main__":
    build(*inputs())
