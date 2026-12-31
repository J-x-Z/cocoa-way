"""Stream the two verified WineHQ packages; retain only the x64 dependency closure."""
from pathlib import Path
import struct
import subprocess as sp
import tarfile

PE = "lib/wine/x86_64-windows/"
UNIX = "lib/wine/x86_64-unix/"


def require(condition, msg):
    if not condition:
        raise SystemExit(msg)


START = """
ntdll.dll kernel32.dll kernelbase.dll apisetschema.dll msvcrt.dll ucrtbase.dll
wineboot.exe services.exe conhost.exe winedevice.exe mountmgr.sys nsiproxy.sys
ntoskrnl.exe plugplay.exe rpcss.exe svchost.exe wevtsvc.dll ndis.sys
setupapi.dll advapi32.dll sechost.dll userenv.dll shell32.dll shfolder.dll
explorer.exe rundll32.exe cmd.exe start.exe reg.exe regsvr32.exe
comctl32.dll comdlg32.dll version.dll actxprxy.dll ole32.dll oleaut32.dll
combase.dll rpcrt4.dll shlwapi.dll shcore.dll user32.dll gdi32.dll win32u.dll
wintrust.dll crypt32.dll bcrypt.dll bcryptprimitives.dll rsaenh.dll
wininet.dll mpr.dll ws2_32.dll nsi.dll iphlpapi.dll dnsapi.dll
secur32.dll samlib.dll msacm32.dll winmm.dll imm32.dll uxtheme.dll
cfgmgr32.dll propsys.dll profapi.dll dbghelp.dll
msv1_0.dll cryptbase.dll msctf.dll dwmapi.dll mswsock.dll netapi32.dll
stdole2.tlb stdole32.tlb
""".split()
GRAPHICS = "winevulkan.dll vulkan-1.dll d3dcompiler_47.dll".split()
UNIX_BASE = "wine ntdll.so win32u.so mountmgr.so nsiproxy.so bcrypt.so ws2_32.so crypt32.so dnsapi.so secur32.so msv1_0.so netapi32.so".split()


def imports(b):
    def u32(i):
        return struct.unpack_from("<I", b, i)[0]
    h = u32(60)
    require(b[h:h+4] == b"PE\0\0", "invalid PE")
    machine, sections = struct.unpack_from("<HH", b, h+4)
    require(machine == 0x8664 and b[h+24:h+26] == b"\x0b\x02", "not PE32+ AMD64")
    table = h + 24 + struct.unpack_from("<H", b, h+20)[0]
    ranges = [struct.unpack_from("<III", b, table + i*40 + 12) for i in range(sections)]
    def off(rva):
        for va, count, pos in ranges:
            if va <= rva < va + count:
                return rva - va + pos
        raise ValueError("unmapped RVA " + hex(rva))
    def directory(index, stride, name_offset):
        rva = u32(h + 24 + 112 + index*8)
        names = set()
        if rva:
            i = off(rva)
            while u32(i + name_offset):
                a = off(u32(i + name_offset))
                names.add(b[a:b.index(b"\0", a)].decode("ascii").lower())
                i += stride
        return sorted(names)
    return directory(1, 20, 12), directory(13, 32, 4)


def deb(path):
    with sp.Popen(["bsdtar", "-xOf", path, "data.tar.zst"], stdout=sp.PIPE) as ar, \
         sp.Popen(["zstd", "-qdc"], stdin=ar.stdout, stdout=sp.PIPE) as z:
        ar.stdout.close()
        with tarfile.open(fileobj=z.stdout, mode="r|", bufsize=256 << 10) as tar:
            for m in tar:
                if m.isfile() and ".." not in Path(m.name).parts:
                    yield m.name.removeprefix("./"), tar.extractfile(m)
        z.stdout.read()
        require(z.wait() == 0 and ar.wait() == 0, f"Package stream failed: {path}")


def members(paths):
    for key in ("common", "amd64"):
        for name, stream in deb(paths[key]):
            if name.startswith("opt/wine-stable/"):
                yield name.removeprefix("opt/wine-stable/"), stream
            elif name.endswith("/copyright"):
                yield "notices/" + key, stream


def closure(db, graphics):
    pending = set(START + (GRAPHICS if graphics else []))
    chosen = set()
    while pending:
        name = PE + pending.pop()
        if name in db and name not in chosen:
            chosen.add(name)
            pending.update(db[name])
    missing = {dep for name in chosen for dep in db[name] if PE + dep not in chosen}
    require(not missing, f"Unresolved Wine imports: {missing}")
    chosen.update(UNIX + lib for lib in UNIX_BASE)
    if graphics:
        chosen.update((UNIX + "winevulkan.so", UNIX + "opengl32.so"))
    chosen.update(("bin/wine", "bin/wineserver"))
    chosen.update(name for name in db if name.startswith(("share/wine/", "notices/")))
    require(chosen <= db.keys(), f"Missing Wine files: {chosen - db.keys()}")
    return chosen


def split(paths):
    # First pass indexes eager imports only; delayed Wine APIs are optional.
    db = {}
    for name, stream in members(paths):
        db[name] = []
        if name.startswith(PE) and name.endswith((".dll", ".exe", ".drv", ".sys", ".cpl")):
            blob = stream.read()
            if blob.startswith(b"MZ"):
                db[name] = imports(blob)[0]
    base = closure(db, False)
    todo = closure(db, True)
    console, addon = {}, {}
    for name, stream in members(paths):
        if name in todo:
            group = console if name in base else addon
            group["wine/" + name] = stream.read()
            todo.remove(name)
    require(not todo, f"Incomplete Wine slice: {todo}")
    return console, addon
