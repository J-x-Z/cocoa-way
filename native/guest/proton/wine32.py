"""Offline build of Wine 11's i386 Wayland builtin for ARM64 WoW64.

Use --wine with clean Valve Wine e60892cc and --llvm-rc with LLVM 23.1.2,
or --sources with the original prepared inputs. Both use the pinned LLVM
toolchain, unmodified Wine sources (LGPL-2.1-or-later) and i386 providers.
The host runs only native build tools, never the resulting PE.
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
WAYLAND_LOCK = "7e4787b887abe4726041ae3d54de822839b8c3ae77ed149853711a5617653888"
LLVM_RC = "4033e7338633542ba6c5b659fb385ab66a73845e3d1d8d21a3c7fbaa75f9c3d0"
I386_INPUTS = "f91f7d9543102bdc836a1dc821a6292883984c05729885e10b7783ed36413809"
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


def upstream(run, work, args):
    # Share the ARM driver's pinned source projection, not its build products.
    sys.path.insert(0, str(HERE))
    from wayland import build as wl

    require(wl.digest(wl.LOCK) == WAYLAND_LOCK, "changed Wayland source table")
    pins = wl.PINS
    checked(args.llvm_rc, LLVM_RC)
    headers = {}
    for path in (args.wine / "include").rglob("*"):
        if path.suffix in (".h", ".rh", ".inl", ".rc", ".x"):
            name = path.relative_to(args.wine).as_posix()
            data = wl.read(path)
            headers[name] = wl.digest(data)
            wl.put(work / "wine" / name, data)
    listing = "".join(h + "  " + k + "\n" for k, h in sorted(headers.items()))
    require(dict(count=len(headers), sha256=wl.digest(listing.encode())) == pins["include"],
            "expected pristine Wine headers")
    units = {"dlls/" + u + ".c" for u in UNITS}
    units.update("dlls/winewayland.drv/" + f for f in ("unixlib.h", "waylanddrv_dll.h", "version.rc"))
    units.update(k for k in pins["wine"] if k == "tools/tools.h" or k.startswith("tools/winebuild/"))
    for name in units:
        data = checked(args.wine / name, pins["wine"][name])
        wl.put(work / "wine" / name, data)

    # Only native winebuild and the version resource are needed. No scanner,
    # Unix sysroot, configured Wine build directory or generated ARM objects.
    wl.put(work / "host/config.h", b'#define __WINE_CONFIG_H\n#define HAVE_SIGPROCMASK 1\n'
           b'#define PACKAGE_VERSION "e60892cc2398"\n')
    run("clang", "--no-default-config", "--ld-path=" + str(args.clt / "usr/bin/ld"),
        "-isysroot", args.clt / "SDKs/MacOSX.sdk", "-O1", "-Ihost", "-Iwine/include",
        "-D__WINESRC__", "-DWINE_UNIX_LIB", '-DEXEEXT=""',
        *sorted("wine/" + k for k in units if k.startswith("tools/") and k.endswith(".c")),
        "-o", "winebuild")
    ver = run("clang", "--no-default-config", "--target=i686-windows-msvc", "-E", "-P", "-x", "c",
              "-DRC_INVOKED", "-D__WINESRC__", "-D__WINE_DLGS_H", "-nostdinc", "-Iwine/include",
              wl.DRIVER / "version.rc")
    # Join Wine's adjacent numeric literals for llvm-rc.
    wl.put(work / "version.rc", re.sub(rb'(?<=[0-9.])"[ \t]+"(?=[0-9.])', b"", ver))
    run("llvm-rc", "/no-preprocess", "/fo", "version.res", "version.rc")
    files = {"wine/" + k: v for k, v in headers.items()}
    files.update({"wine/" + k: pins["wine"][k] for k in units})
    return files, pins["imports"], pins["sources"]["wine"]


def objects(run, work, lock, args, root):
    wine = root / "wine"
    flags = ["--no-default-config", "--target=i686-windows-msvc", "-std=gnu11", "-ffreestanding",
             "-fno-builtin", "-fno-stack-protector", "-nostdinc", "-D__WINESRC__", "-D__WINE_PE_BUILD",
             "-I" + str(wine / "include"), "-I" + str(wine / "include/msvcrt"),
             "-isystem", args.llvm / "lib/clang/23/include", "-fno-modules", "-fno-crash-diagnostics",
             "-ffile-prefix-map=" + str(wine) + "/=", "-O2", "-Wall", "-Werror"]
    deps, objs = set(), []
    for unit in UNITS:
        name = Path(unit).name
        src = "wine/dlls/" + unit + ".c"
        checked(root / src, lock[src])
        obj = name + ".obj"
        raw = run("clang", *flags, "-MD", "-MT", obj, "-MF", name + ".d", "-c", root / src, "-o", "-")
        require(raw[:2] == b"\x4c\x01", "not an i386 object")
        (work / obj).write_bytes(raw[:4] + bytes(4) + raw[8:])  # COFF timestamp
        objs.append(obj)
        # Clang emits Make continuations and escapes spaces in source roots.
        depfile = (work / (name + ".d")).read_text().replace("\\\n", " ")
        paths = shlex.split(depfile)[1:]
        deps.update(str(Path(p.replace("$$", "$")).relative_to(root)) for p in paths)
    names = ("\n".join(sorted(deps)) + "\n").encode()
    require(sha256(names).hexdigest() == "6bab7f21332fe304dd66eabe6359906e1c37892e76a3fc87a54ae52a2900004f",
            "changed Wine header closure")
    inputs = {dep: lock[dep] for dep in sorted(deps)}
    for dep, pin in inputs.items():
        checked(root / dep, pin)
    require(sha256(json.dumps(inputs, sort_keys=True).encode()).hexdigest() == I386_INPUTS,
            "changed Wine compilation inputs")
    return objs, inputs


def imports(run, work, objs, args, table):
    # Reuse only the provider assignment, never an ARM import object. The
    # stack sizes come from the actual i386 COFF references, not a spec guess.
    table = {k: list(v) for k, v in table.items()}
    table["ntdll"].append("_alldiv")
    providers = {sym: lib for lib, names in table.items() for sym in names}
    require(len(providers) == sum(map(len, table.values())), "ambiguous provider")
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
        require(need[providers[plain]].setdefault(plain, decorated) == decorated,
                "conflicting i386 calling conventions: " + plain)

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
    for name, pin in TOOLS.items():
        checked(args.llvm / "bin" / name, pin)
    winebuild = work / "winebuild" if args.wine else args.winebuild
    env = dict(HOME=str(work), TMPDIR=str(work) + "/", LC_ALL="C", SOURCE_DATE_EPOCH="1",
               PATH=str(args.llvm / "bin") + ":/usr/bin:/bin", XCRUN_NO_CACHE="1",
               CLANG_MODULE_CACHE_PATH=str(work / "modules"), XDG_CACHE_HOME=str(work),
               CFFIXED_USER_HOME=str(work), TMP=str(work), TEMP=str(work))

    def run(name, *argv, data=b""):
        tool = "llvm-ar" if name == "llvm-dlltool" else name  # LLVM multicall
        exe = {"winebuild": winebuild, "llvm-rc": args.llvm_rc}.get(tool, args.llvm / "bin" / tool)
        return subprocess.check_output([name, *argv], executable=exe, cwd=work, env=env,
                                       input=data, timeout=30)

    if args.wine:
        root, resource = work, work / "version.res"
        lock, table, url = upstream(run, work, args)
        provenance = dict(wine=url, wayland_lock=WAYLAND_LOCK, llvm_rc=LLVM_RC,
                          provider_table=sha256(json.dumps(table, sort_keys=True).encode()).hexdigest())
        flags = "--wine DIR --llvm-rc FILE --clt DIR"
    else:
        root, resource = args.sources, args.resource
        source = json.loads(checked(root / "lock.json", LOCK))
        lock = {k: v[2] for k, v in source["files"].items()}
        table = json.loads(checked(args.imports, IMPORTS))["verified_both_views"]
        provenance = dict(valve_lock=LOCK, umu=source["links"]["umu"], provider_table=IMPORTS)
        flags = "--sources DIR --imports FILE --resource FILE --winebuild FILE"
    # Even a locally rebuilt host executable must match before --builtin.
    checked(winebuild, BUILTIN)
    objs, deps = objects(run, work, lock, args, root)
    need, providers = imports(run, work, objs, args, table)
    pe, actual, entry = link(run, work, objs, need, resource)
    receipt = dict(schema="cw-winewayland-i386-v1", executed_pe=False,
                   recipe=(f"python3 -IBS native/guest/proton/wine32.py {flags} "
                           "--wow64 FILE --llvm DIR --output NEW_DIR"),
                   script_sha256=sha256(Path(__file__).read_bytes()).hexdigest(),
                   inputs=deps, release=RELEASE, tools=TOOLS, winebuild=BUILTIN, resource=RES, **provenance,
                   wow64_tar_gz=WOW, i386_providers=providers, imports=actual, entry_rva=entry,
                   destination="files/lib/wine/i386-windows/" + NAME,
                   size=len(pe), sha256=sha256(pe).hexdigest())
    return pe, (json.dumps(receipt, sort_keys=True, indent=2) + "\n").encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--wine", type=Path, help="unconfigured Valve Wine e60892cc source root")
    source.add_argument("--sources", type=Path, help="legacy root containing lock.json and wine/")
    parser.add_argument("--llvm-rc", type=Path, help="with --wine: macOS LLVM 23.1.2 resource compiler")
    parser.add_argument("--clt", type=Path, help="with --wine: macOS Command Line Tools root")
    parser.add_argument("--imports", type=Path, help="legacy pinned COFF imports.json")
    parser.add_argument("--resource", type=Path, help="legacy Wine Wayland ver.res")
    parser.add_argument("--winebuild", type=Path, help="legacy native Wine builtin stamp tool")
    parser.add_argument("--wow64", type=Path, required=True, help="verified wow64.tar.gz with i386 providers")
    parser.add_argument("--llvm", type=Path, required=True, help="LLVM 23 prefix containing bin/ and lib/")
    parser.add_argument("--output", type=Path, required=True, help="new in-project directory; parent must exist")
    args = parser.parse_args()
    legacy = ("imports", "resource", "winebuild")
    if args.wine:
        require(args.llvm_rc and not any(getattr(args, k) for k in legacy),
                "--wine requires --llvm-rc and no legacy inputs")
        args.wine = args.wine.resolve(strict=True)
        args.llvm_rc = args.llvm_rc.resolve(strict=True)
        args.clt = (args.clt or Path("/Library/Developer/CommandLineTools")).resolve(strict=True)
    else:
        require(not args.llvm_rc and not args.clt and all(getattr(args, k) for k in legacy),
                "--sources requires --imports, --resource and --winebuild only")
        for name in ("sources", *legacy):
            setattr(args, name, getattr(args, name).absolute())
    for name in ("wow64", "llvm"):
        setattr(args, name, getattr(args, name).absolute())

    out = args.output.absolute()
    require(out.parent.resolve(strict=True) == out.parent and out.is_relative_to(ROOT)
            and not os.path.lexists(out), "expected a fresh output directory inside the project")
    os.umask(0o077)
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
