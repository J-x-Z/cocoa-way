"""Static WineHQ AMD64 import checks for the WineD3D and wineboot deltas."""
import os
from pathlib import Path
import re
import struct
import subprocess

from wine import require

BOOT = "wineboot.exe"
DLL = "newdev.dll"
API = "UpdateDriverForPlugAndPlayDevicesA"


def llvm(tool, blob, *args):
    exe = "llvm-" + tool
    if os.environ.get("LLVM_BIN"):
        exe = Path(os.environ["LLVM_BIN"]) / exe
    return subprocess.check_output([exe, *args, "-"], input=blob).decode()


def pe_info(blob):
    s = llvm("readobj", blob, "--coff-imports", "--coff-exports")
    require("Format: COFF-x86-64\n" in s and "AddressSize: 64bit\n" in s, "PE machine")
    imports = {}
    for dep, group in re.findall(r"^Import \{\n  Name: (.+?)\n([^}]+)\}", s, re.M):
        names = re.findall(r"^  Symbol: (.*?) \((\d+)\)$", group, re.M)
        require(names and len(names) == group.count("  Symbol: "), dep)
        imports.setdefault(dep.lower(), set()).update(n or "#" + i for n, i in names)
    exports = set()
    for i, n in re.findall(r"^Export \{\n  Ordinal: (\d+)\n  Name: (.*)$", s, re.M):
        exports.update((n, "#" + i))
    return imports, exports, "DelayImport {" in s


def elf_info(blob, native):
    s = llvm("readobj", blob, "--needed-libs")
    fmt = "elf64-littleaarch64" if native else "elf64-x86-64"
    require("Format: " + fmt + "\n" in s, s[:110])
    return set(s.split("NeededLibraries [", 1)[1].split("]", 1)[0].split())


def verify_links(pe, elf, host):
    pending = ["scene.exe", "winevulkan.dll", "vulkan-1.dll"]
    seen, links = set(), 0
    while pending:
        name = pending.pop()
        if name in seen:
            continue
        seen.add(name)
        imports, _, delay = pe[name]
        require(not delay, f"review new delayed imports in {name}")
        for dep, names in imports.items():
            require(dep in pe, f"{name}: missing {dep}")
            missing = names - pe[dep][1]
            require(not missing, f"{name} -> {dep}: {sorted(missing)[:6]}")
            pending.append(dep)
            links += len(names)
    require({"d3d11.dll", "dxgi.dll", "wined3d.dll", "opengl32.dll", "d3dcompiler_47.dll"} <= seen, seen)
    require("vkGetInstanceProcAddr" in pe["winevulkan.dll"][1], "winevulkan dynamic entry")
    require({"opengl32.so", "winevulkan.so", "win32u.so", "ntdll.so", "libvulkan.so.1"} <= elf.keys(), "ELF set")
    require("libvulkan-host.so" in host, "thunk")
    for libs, external in [(elf, set()), (host, {"ld-linux-aarch64.so.1", "libc.so.6", "libm.so.6"})]:
        for lib, deps in libs.items():
            missing = deps - libs.keys() - external
            require(not missing, f"{lib}: {missing}")
    print(len(seen) - 1, "PE DLLs,", links, "imports matched to exports (not forwarding targets);",
          len(elf), "x64 ELF,", len(host), "ARM64 ELF; guest libc, libm, loader, ICD and render node external")


def boot_delay(blob):
    """Decode this pinned Wine build's AMD64 thunks, not just data directory 13."""
    def unpack(fmt, pos):
        return struct.unpack_from("<" + fmt, blob, pos)

    h, = unpack("I", 60)
    base, = unpack("Q", h + 48)
    require(unpack("II", h + 24 + 112 + 13 * 8) == (0, 0), "review standard delay imports")
    table = h + 24 + unpack("H", h + 20)[0]
    ranges = [unpack("III", table + i * 40 + 12) for i in range(unpack("H", h + 6)[0])]

    def off(va):
        return next(pos + va - base - rva for rva, size, pos in ranges
                    if rva <= va - base < rva + size)

    nm = llvm("nm", blob, "-n")
    symbols = {n: int(a, 16) for a, n in re.findall(r"^([0-9a-f]+) \w (__wine_\S+)$", nm, re.M)}
    loaders = {}
    for sym, va in symbols.items():
        if not sym.startswith("__wine_delay_load_"):
            continue
        stem = sym.removeprefix("__wine_delay_load_")
        desc = symbols["__wine_import_" + stem + "_desc"]
        attr, rva = unpack("II", off(desc))
        start = off(base + rva)
        name = blob[start:blob.index(b"\0", start)].decode("ascii").lower()
        require(attr == 1 and name == stem + ".dll", sym)
        loaders[va] = name

    # __imp_* -> lea slot(%rip),%rax; jmp __wine_delay_load_<library>.
    groups = {n: set() for n in loaders.values()}
    for addr, fn in re.findall(r"^([0-9a-f]+) D __imp_(\S+)$", nm, re.M):
        slot = int(addr, 16)
        p, = unpack("Q", off(slot))
        if p < base:
            continue
        code, disp, jump, delta = unpack("3siBi", off(p))
        if code != b"\x48\x8d\x05" or jump != 0xe9:
            continue
        require(p + 7 + disp == slot, fn)
        groups[loaders[p + 12 + delta]].add(fn)
    require(len(groups) == 8 and sum(map(len, groups.values())) == 47 and
            groups.get(DLL) == {API} and all(groups.values()), "unexpected Wine delays")
    return groups


def boot_links(files, delays):
    # Direct wineboot delay imports, then ordinary imports and used forwarders
    # recursively. Do not promote every optional API of every DLL to boot-critical.
    seen, links, missing = {}, 0, []
    forward_count = 0
    pending = []

    def inspect_one(n):
        if n not in seen:
            b = files[n]
            require(b[64:81] == b"Wine builtin DLL\0", n)
            imports, exports, standard = pe_info(b)
            require(not standard, n + " standard delay table changed")
            forwards = {}
            s = llvm("objdump", b, "-p")
            for row in s.splitlines():
                if "(forwarded to " not in row:
                    continue
                ordinal, sym, target = re.fullmatch(
                    r"\s*(\d+)\s+(?:(\S+) )?\(forwarded to (\S+)\)", row).groups()
                module, fn = target.rsplit(".", 1)
                module = module.lower()
                if not module.endswith(".dll"):
                    module += ".dll"
                forwards["#" + ordinal] = (module, fn)
                if sym:
                    forwards[sym] = (module, fn)
            seen[n] = imports, exports, forwards
            pending.append(n)
        return seen[n]

    inspect_one(BOOT)
    while pending:
        src = pending.pop()
        imports = seen[src][0]
        if src == BOOT:
            require(not (imports.keys() & delays.keys()), "overlapping boot imports")
            imports = imports | delays
        for dep, names in imports.items():
            for fn in names:
                links += 1
                n, sym = dep, fn
                chain = set()
                while True:
                    if n not in files:
                        missing.append((src, n, sym))
                        break
                    _, exports, forwards = inspect_one(n)
                    require(sym in exports and (n, sym) not in chain, (src, n, sym))
                    if sym not in forwards:
                        break
                    chain.add((n, sym))
                    n, sym = forwards[sym]
                    forward_count += 1
    return seen.keys(), missing, links, forward_count


def check_implementation(b):
    require(b"__wine_delay_load_" not in b, "review newdev delay imports")
    exports = llvm("readobj", b, "--coff-exports")
    require(f"Ordinal: 12\n  Name: {API}\n  RVA: 0x1780\n" in exports, API)
    code = llvm("objdump", b, "-d", "--start-address=0x180001780", "--stop-address=0x180001820")
    require(f"<{API}>:" in code and re.search(r"callq?\s+0x180001820 <" + API[:-1] + "W>", code),
            "expected newdev ANSI -> Unicode implementation")
    return {k: sorted(v) for k, v in pe_info(b)[0].items()}
