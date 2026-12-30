"""Offline build of Wine 11's i386 Wayland builtin for ARM64 WoW64.

Uses the unmodified Wine driver and winecrt0 sources (LGPL-2.1-or-later).
The build host runs only LLVM and winebuild, never the resulting PE.
"""
import argparse
from hashlib import sha256
import io
import json
import os
from pathlib import Path
import re
import shlex
import struct
import subprocess
import sys
import tarfile
import tempfile


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
RELEASE = "99e3a83c048915b1d0b03572503fe48b72782d82c2994f25929f5a551249b76b"
TOOLS = {
    "clang": "873f2260e1cfab1b37658349182444b4ffe6e96801dacae7379202c087f5e5ae",
    "lld-link": "f115e80d578459aed4101f723da920d2df61ae38a4dfe86952f74584fc59019a",
    "llvm-ar": "10b3d606d68cbc7295da509eaad2bf3f5c07200d8fef1d87720e1ceb3ef8d508",
    "llvm-nm": "c28b50e64959295cdd83b72a4f69ba7b91cd85dba78a16b75230194027135e6e",
    "llvm-readobj": "e42161473b7f61a93d2f8821a3cd60d6cf1faf89e1230b76aacbc868299bda16",
}
LOCK = "40dc1e917f2a1992d6bd765cf2412f90918d92c54e75646b97243f6d24dcb83e"
IMPORTS = "4c3ad923fa7aef29c19a4080e8915c1f27c4976d7a876c9292ad76e687e93c85"
WOW = "de77d81ae14eabd0b73709760211365144beac508460adb49e53d7e95434eeb4"
RES = "658d2099d72a6e306497470fdeb6b53645e2d62e9a233bbabc84f3d8d5753cde"
BUILTIN = "f2cac14d27bbe389603bd7cbaadd4c4935199186f6196ff5f97bbdb0a3fabe0d"
NAME = "winewayland.drv"
DRIVER = "c380a06f24a940ff85508d5478c92d8259b538b546434e1676455dac00c259c6"
UNITS = ("winewayland.drv/dllmain", "winecrt0/crt_dllmain", "winecrt0/unix_lib", "winecrt0/debug")


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def checked(path, pin):
    require(path.resolve(strict=True) == path and path.is_file(), "invalid input " + path.name)
    data = path.read_bytes()
    require(sha256(data).hexdigest() == pin, "changed " + path.name)
    return data


def check_components():
    components = json.loads((HERE / "components.json").read_bytes())["wow64"]
    require(components[NAME] == [8704, DRIVER], "unexpected driver pin")
    require(components["wow64.tar.gz"] == [66995450, WOW], "unexpected WoW64 archive pin")


def objects(run, work, lock, args):
    wine = args.sources / "wine"
    flags = ["--no-default-config", "--target=i686-windows-msvc", "-std=gnu11", "-ffreestanding",
             "-fno-builtin", "-fno-stack-protector", "-nostdinc", "-D__WINESRC__", "-D__WINE_PE_BUILD",
             "-I" + str(wine / "include"), "-I" + str(wine / "include/msvcrt"),
             "-isystem", args.llvm / "lib/clang/23/include", "-fno-modules", "-fno-crash-diagnostics",
             "-ffile-prefix-map=" + str(wine) + "/=", "-O2", "-Wall", "-Werror"]
    deps, objs = set(), []
    for unit in UNITS:
        name = Path(unit).name
        src = "wine/dlls/" + unit + ".c"
        checked(args.sources / src, lock[src][2])
        obj = name + ".obj"
        raw = run("clang", *flags, "-MD", "-MT", obj, "-MF", name + ".d", "-c", args.sources / src, "-o", "-")
        require(raw[:2] == b"\x4c\x01", "not an i386 object")
        (work / obj).write_bytes(raw[:4] + bytes(4) + raw[8:])  # COFF timestamp
        objs.append(obj)
        # Clang emits Make continuations and escapes spaces in source roots.
        depfile = (work / (name + ".d")).read_text().replace("\\\n", " ")
        paths = shlex.split(depfile)[1:]
        deps.update(str(Path(p.replace("$$", "$")).relative_to(args.sources)) for p in paths)
    names = ("\n".join(sorted(deps)) + "\n").encode()
    require(sha256(names).hexdigest() == "6bab7f21332fe304dd66eabe6359906e1c37892e76a3fc87a54ae52a2900004f",
            "changed Wine header closure")
    for dep in deps:
        checked(args.sources / dep, lock[dep][2])
    return objs, {dep: lock[dep][2] for dep in sorted(deps)}


def imports(run, work, objs, args):
    # Reuse only the provider assignment, never an ARM import object. The
    # stack sizes come from the actual i386 COFF references, not a spec guess.
    table = json.loads(checked(args.imports, IMPORTS))["verified_both_views"]
    table["ntdll"].append("_alldiv")
    providers = {sym: lib for lib, names in table.items() for sym in names}
    need = {lib: {} for lib in table}
    symbols = run("llvm-nm", "--undefined-only", *objs).decode().splitlines()
    for line in symbols:
        if not line.strip().startswith("U "):
            continue
        symbol = line.split()[-1]
        if not symbol.startswith("__imp__") and symbol != "__alldiv":
            continue  # defined in the other CRT objects or by the linker
        decorated = symbol.removeprefix("__imp_")[1:]
        plain = decorated.split("@")[0]
        require(plain in providers and re.fullmatch(r"\w+(?:@\d+)?", decorated), "unknown " + symbol)
        need[providers[plain]][plain] = decorated

    require(args.wow64.stat().st_size == 66995450, "unexpected WoW64 archive size")
    source = checked(args.wow64, WOW)
    pins = {}
    with tarfile.open(fileobj=io.BytesIO(source), mode="r|gz") as archive:
        for entry in archive:
            lib = Path(entry.name).stem
            if lib not in need or entry.name != "files/lib/wine/i386-windows/" + lib + ".dll":
                continue
            require(entry.isfile() and lib not in pins, "unexpected provider")
            data = archive.extractfile(entry).read()
            report = run("llvm-readobj", "--coff-exports", "-", data=data).decode()
            exports = set(re.findall(r"^\s+Name: (\S+)", report, re.M))
            require("Format: COFF-i386" in report and need[lib] and need[lib].keys() <= exports,
                    "incompatible i386 provider " + lib)
            if lib == "ntdll":
                require("__wine_unix_call_dispatcher" in exports, "missing Unix dispatcher")
            pins[lib] = sha256(data).hexdigest()
    require(pins.keys() == need.keys(), "incomplete i386 Wine providers")
    for lib, names in need.items():
        text = f"LIBRARY {lib}.dll\nEXPORTS\n" + "".join(f"  {s}\n" for s in sorted(names.values()))
        (work / (lib + ".def")).write_text(text, encoding="ascii")
        run("llvm-dlltool", "-m", "i386", "-k", "-d", lib + ".def", "-l", lib + ".lib")
    return need, pins


def link(run, work, objs, need, resource):
    (work / "ver.res").write_bytes(checked(resource, RES))
    run("lld-link", "/machine:x86", "/dll", "/nodefaultlib", "/entry:DllMainCRTStartup@12",
        "/subsystem:windows", "/threads:1", "/timestamp:0", "/noimplib", "/WX", "/out:" + NAME,
        *objs, *(lib + ".lib" for lib in sorted(need)), "ver.res")
    path = work / NAME
    before = path.read_bytes()
    run("winebuild", "--builtin", NAME)
    pe = path.read_bytes()
    require(pe == before[:64] + b"Wine builtin DLL".ljust(32, b"\0") + before[96:], "builtin stamp")
    u32 = lambda i: struct.unpack_from("<I", pe, i)[0]
    off = u32(60)
    opt = off + 24
    flags = struct.unpack_from("<H", pe, off + 22)[0]
    require(pe[:2] == b"MZ" and pe[off:off+6] == b"PE\0\0\x4c\x01" and flags & 0x2102 == 0x2102
            and u32(off + 8) == 0 and pe[opt:opt+2] == b"\x0b\x01" and u32(opt + 16)
            and all(u32(opt + 96 + 8*i) for i in (1, 2, 5)), "invalid PE32 DLL")
    require(os.fsencode(work) not in pe
            and b"__wine_unix_call_dispatcher\0" in pe, "paths or Unix dispatcher")
    report = run("llvm-readobj", "--coff-imports", NAME).decode()
    actual = {}
    for block in report.split("Import {")[1:]:
        lib = re.search(r"\bName: (\w+)\.dll\b", block).group(1).lower()
        require(lib not in actual, "duplicate import library")
        actual[lib] = sorted(re.findall(r"^\s+Symbol: (\S+) ", block, re.M))
    require(actual == {k: sorted(v) for k, v in need.items()}, "unexpected linked imports: " + str(actual))
    require(len(pe) == 8704 and sha256(pe).hexdigest() == DRIVER, "driver differs from component pin")
    return pe, actual, u32(opt + 16)


def build(work, args):
    source = json.loads(checked(args.sources / "lock.json", LOCK))
    for name, pin in TOOLS.items():
        checked(args.llvm / "bin" / name, pin)
    checked(args.winebuild, BUILTIN)
    env = dict(HOME=str(work), TMPDIR=str(work) + "/", LC_ALL="C", SOURCE_DATE_EPOCH="1",
               PATH=str(args.llvm / "bin") + ":/usr/bin:/bin", XCRUN_NO_CACHE="1",
               CLANG_MODULE_CACHE_PATH=str(work / "modules"), XDG_CACHE_HOME=str(work))

    def run(name, *argv, data=b""):
        tool = "llvm-ar" if name == "llvm-dlltool" else name  # LLVM multicall
        exe = args.winebuild if tool == "winebuild" else args.llvm / "bin" / tool
        return subprocess.check_output([name, *argv], executable=exe, cwd=work, env=env,
                                       input=data, timeout=30)

    objs, deps = objects(run, work, source["files"], args)
    need, providers = imports(run, work, objs, args)
    pe, actual, entry = link(run, work, objs, need, args.resource)
    receipt = dict(schema="cw-winewayland-i386-v1", executed_pe=False,
                   recipe=("python3 -IBS native/guest/proton/wine32.py --sources DIR --imports FILE "
                           "--resource FILE --winebuild FILE --wow64 FILE --llvm DIR --output NEW_DIR"),
                   script_sha256=sha256(Path(__file__).read_bytes()).hexdigest(),
                   valve_lock=LOCK, umu=source["links"]["umu"], inputs=deps, release=RELEASE,
                   tools=TOOLS, winebuild=BUILTIN, resource=RES, provider_table=IMPORTS,
                   wow64_tar_gz=WOW, i386_providers=providers, imports=actual, entry_rva=entry,
                   destination="files/lib/wine/i386-windows/" + NAME,
                   size=len(pe), sha256=sha256(pe).hexdigest())
    return pe, (json.dumps(receipt, sort_keys=True, indent=2) + "\n").encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sources", type=Path, required=True, help="root containing lock.json and wine/")
    parser.add_argument("--imports", type=Path, required=True, help="pinned COFF imports.json")
    parser.add_argument("--resource", type=Path, required=True, help="Wine Wayland ver.res")
    parser.add_argument("--winebuild", type=Path, required=True, help="native Wine builtin stamp tool")
    parser.add_argument("--wow64", type=Path, required=True, help="verified wow64.tar.gz with i386 providers")
    parser.add_argument("--llvm", type=Path, required=True, help="LLVM 23 prefix containing bin/ and lib/")
    parser.add_argument("--output", type=Path, required=True, help="new in-project directory; parent must exist")
    args = parser.parse_args()
    for name in ("sources", "imports", "resource", "winebuild", "wow64", "llvm"):
        setattr(args, name, getattr(args, name).absolute())

    out = args.output.absolute()
    require(out.parent.resolve(strict=True) == out.parent and out.is_relative_to(ROOT)
            and not os.path.lexists(out), "expected a fresh output directory inside the project")
    check_components()
    with tempfile.TemporaryDirectory(prefix=".wine32-", dir=out.parent) as scratch:
        work = Path(scratch)
        pe, receipt = build(work, args)
        pin = sha256(receipt).hexdigest()
        stage = work / "result"
        stage.mkdir(mode=0o700)
        for name, data, expected in ((NAME, pe, DRIVER), ("receipt.json", receipt, pin)):
            path = stage / name
            with path.open("xb") as f:
                f.write(data)
                os.fchmod(f.fileno(), 0o400)
            require(path.stat().st_mode & 0o777 == 0o400, "changed output mode")
            checked(path, expected)

        # Reserve the name exclusively, then replace only our own empty directory.
        out.mkdir(mode=0o700)
        try:
            stage.rename(out)
        except OSError:
            out.rmdir()
            raise
    print(json.dumps(dict(directory=str(out), receipt_sha256=pin, size=len(pe),
                          sha256=DRIVER, executed_pe=False)))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, OSError, subprocess.SubprocessError, tarfile.TarError) as exc:
        sys.exit(f"Wine i386 build failed: {exc}")
