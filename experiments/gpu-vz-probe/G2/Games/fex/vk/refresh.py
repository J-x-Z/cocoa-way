"""Build a pinned private x86 Mesa kit, or verify it offline. Never load guest code."""
import argparse
import gzip
import hashlib
import io
import json
import lzma
import os
from pathlib import Path
import re
import subprocess as sp
import tarfile
import tempfile

D = Path(__file__).resolve().parents[3] / ".build/play/mesa-refresh"
if D.resolve() != D or D.stat().st_dev == Path("/").stat().st_dev:
    raise SystemExit("wrong workspace")
os.chdir(D)
os.umask(0o077)
os.environ.update(HOME=str(D), TMPDIR=str(D), GNUPGHOME=str(D), XDG_CACHE_HOME=str(D),
                  LC_ALL="C", COPYFILE_DISABLE="1")
LLVM = Path(os.environ.get("LLVM_BIN", "/opt/homebrew/opt/llvm/bin"))
FEX = D.parent / "fex-prep"
VK = D.parent / "fex-vk-prep"
NAME = "fex-vk-mesa-26.2.8"
OUT = D / NAME
DIST = "https://archive.ubuntu.com/ubuntu/"
KEY = "F6ECB3762474EDA9D21B7022871920D1991BC93C"
BASE = "7b8cd2695edc31126a40eaa71c7b9c3fd0b6885c0f78d86364cffec3d85b757d"
R2 = "e5454a8deaaa7a2ebe00e2f0403d5abdf928947469d7fe49ef45c60266583483"
DELIVERY = "37e090d6d407bba95b6a4f34667c9d442548a4c384129c02226cef35cd0fc410"
PINS = {
    "tenacious": (D / "tenacious", "bc794dfefacc35a9cd5bdb236749cefc04f8f73debe43ea6fc1b7ee7358febd6",
                  "c3340b7e0f0fcba26e90a9ebd11616712de1e723e9970656afde953f26e538cf", "sha512"),
    "resolute": (FEX / "cache/amd64", "45f95ce276cdba3e41870516a130e03c58b8b7a79e9546b0efe9e526d255740c",
                 "ed9ac41cb263efaecc5a06a0742dc56570e2fb5ff94c4f2e4b2fbdcddd73cf24", "sha256"),
}
CHANGE = {
    "mesa-vulkan-drivers": ("26.2.8-2ubuntu1", "cd6eefedb60f501b27849faa44b5d821af1ccc6b9e325d7dd8ac3e5a9697e153",
                            "libvulkan_virtio.so", "libvulkan_virtio.so"),
    "libdrm2": ("2.4.134-3", "e1081e93faa5a674a46500e61c1e9d6fba9188cf43be5dfb3fc17cd0b857903f",
                "libdrm.so.2.134.0", "libdrm.so.2"),
}


def check(condition, why):
    if not condition:
        raise SystemExit(str(why))


def sha(body):
    return hashlib.sha256(body).hexdigest()


def pinned(path, expected):
    check(path.resolve() == path and path.is_file(), path)
    body = path.read_bytes()
    check(sha(body) == expected, "bad pin: " + str(path))
    return body


def signed(suite, evidence):
    stem, rel, idx, algo = PINS[suite]
    release = stem.with_suffix(".InRelease")
    text = pinned(release, rel).decode()
    status = sp.run(["gpgv", "--keyring", D/"ubuntu.gpg", "--status-fd", "1", release],
                    check=True, text=True, capture_output=True).stdout
    check("[GNUPG:] VALIDSIG " + KEY + " " in status, "archive key mismatch")
    check("\nSuite: " + suite + "\n" in text and "\nOrigin: Ubuntu\n" in text, suite)
    data = pinned(stem.with_suffix(".xz"), idx)
    h = hashlib.new(algo, data).hexdigest()
    check(re.search(r"^ +" + h + r" +" + str(len(data)) + r" main/binary-amd64/Packages\.xz$", text, re.M), "index")
    url = DIST + "dists/" + suite + "/"
    evidence[suite] = dict(release=url+"InRelease", release_sha256=rel, signer=KEY, index_sha256=idx,
                           index=url+"main/binary-amd64/by-hash/"+algo.upper()+"/"+h)
    result = {}
    for para in lzma.decompress(data).decode().split("\n\n"):
        row = dict(l.split(": ", 1) for l in para.splitlines() if not l.startswith(" ") and ": " in l)
        if "Package" in row:
            result[row["Package"]] = row
    return result


def package(path, row, digest):
    data = pinned(path, digest)
    check(row["Architecture"] in ("amd64", "all") and len(data) == int(row["Size"]), path)
    for alg in ("SHA256", "SHA512"):
        if alg in row:
            check(hashlib.new(alg.lower(), data).hexdigest() == row[alg], path)
    check("SHA256" in row or "SHA512" in row, path)
    return sp.check_output(["bsdtar", "-xOf", "-", "data.tar*"], input=data)


def member(data, name):
    result = sp.check_output(["bsdtar", "-xOf", "-", "./usr/"+name], input=data)
    check(result, name)
    return result


def readkit(blob, name):
    result = {}
    with tarfile.open(fileobj=io.BytesIO(blob), mode="r:gz") as tar:
        for item in tar:
            parts = Path(item.name).parts
            check(item.isfile() and parts[0] == name and ".." not in parts, item.name)
            path = "/".join(parts[1:])
            check(path not in result, path)
            result[path] = tar.extractfile(item).read()
    sums = result.pop("SHA256SUMS").decode().splitlines()
    check(sorted(sums) == sorted(sha(body)+"  "+p for p, body in result.items()), name+" hashes")
    return result


def stage(tmp, report, new):
    old = signed("resolute", report)
    base = readkit(pinned(FEX/"fex-play.tar.gz", BASE), "fex-play")
    kit = readkit(pinned(VK/"fex-vk-mesa-r2.tar.gz", R2), "fex-vk-mesa")
    pins = json.loads(kit["pins.json"])
    check(pins["fex-play.tar.gz"]["sha256"] == BASE, "FEX pin")
    runtime = {Path(k).name: v for k, v in base.items() if k.startswith("rootfs/")}
    libc = package(FEX/"cache/glibc.deb", old["libc6"], pins["glibc"]["sha256"])
    libdir = "lib/x86_64-linux-gnu/"
    for lib, body in runtime.items():
        check(member(libc, libdir+lib) == body, lib)
    # Match the original runtime bytes, not just the names in the old receipt.
    untouched = {sha(v): k for k, v in kit.items() if k.startswith("x64/")}
    for _, _, _, lib in CHANGE.values():
        del untouched[sha(kit["x64/"+lib])]
    for pkg, pin in pins.items():
        if pkg in CHANGE or pkg in ("fex-play.tar.gz", "fex", "glibc", "glibc-dev", "libvulkan-dev", "gcc-16-base"):
            continue
        row = old[pkg]
        check(pin["url"] == DIST+row["Filename"] and pin["version"] == row["Version"], pkg)
        data = package(VK/"cache"/(pkg+".deb"), row, pin["sha256"])
        files = sp.check_output(["bsdtar", "-tf", "-"], input=data).decode().splitlines()
        for f in files:
            if f.startswith("./usr/"+libdir) and ".so." in f:
                body = sp.check_output(["bsdtar", "-xOf", "-", f], input=data)
                if untouched.pop(sha(body), None):
                    break
        else:
            raise SystemExit("no ELF match: "+pkg)
    check(not untouched, untouched)
    for pkg, (version, expected, file, lib) in CHANGE.items():
        row = new[pkg]
        check(row["Version"] == version and row["Architecture"] == "amd64", pkg)
        url = DIST + row["Filename"]
        path = D / Path(url).name
        if not path.exists():
            path = tmp / path.name
            sp.run(["curl", "-qfsSL", "--proto", "=https", "--max-time", "120",
                    "--max-filesize", row["Size"], "-o", path, url], check=True)
        data = package(path, row, expected)
        pins[pkg] = dict(url=url, version=version, sha256=expected, sha512=row["SHA512"], suite="tenacious")
        kit["x64/"+lib] = member(data, libdir+file)
        kit["notices/"+pkg] = member(data, "share/doc/"+pkg+"/copyright")
        if pkg == "mesa-vulkan-drivers":
            icd = json.loads(member(data, "share/vulkan/icd.d/virtio_icd.json"))
            check(icd["ICD"]["library_path"] == lib, "ICD path")
            icd["ICD"]["library_path"] = "./x64/"+lib
            kit["virtio_icd.json"] = (json.dumps(icd, indent=2)+"\n").encode()
    kit["pins.json"] = (json.dumps(pins, indent=2)+"\n").encode()
    report.update(r2_sha256=R2, base_sha256=BASE, updated={p:pins[p] for p in CHANGE},
                  glibc=old["libc6"]["Version"], signed_unchanged_x64=19)
    return kit, runtime


def audit(tmp, kit, runtime):
    files = {Path(k).name:v for k,v in kit.items() if k.startswith("x64/") or k == "probe-x86_64"}
    files.update(runtime)
    needs, imports, exports = {}, {}, {}
    for name, body in files.items():
        path = tmp / name
        path.write_bytes(body)
        elf = sp.check_output([LLVM/"llvm-readelf", "--wide", "-h", "-d", "--dyn-syms", path], text=True)
        check("X86-64" in elf and "ELF64" in elf, name)
        if name != "probe-x86_64":
            check("Library soname: ["+name+"]" in elf, name)
        else:
            check("$ORIGIN/x64:/lib/x86_64-linux-gnu:/lib64" in elf, "probe RPATH")
        needs[name] = re.findall(r"NEEDED.*?\[([^\]]+)\]", elf)
        check(not set(needs[name]).difference(files), (name, needs[name]))
        refs, defs = set(), set()
        for row in elf.splitlines():
            s = row.split()
            if len(s) < 8 or not s[0].endswith(":") or s[4] not in ("GLOBAL","WEAK","UNIQUE"):
                continue
            sym = s[7].replace("@@", "@")
            if s[6] != "UND" and s[5] in ("DEFAULT","PROTECTED"):
                defs.add(sym)
                if "@@" in s[7]:
                    defs.add(sym.split("@")[0])
            elif s[6] == "UND" and s[4] == "GLOBAL":
                refs.add(sym)
        imports[name], exports[name] = refs, defs
    def closure(start):
        seen = {start}
        todo = [start]
        while todo:
            for dep in needs[todo.pop()]:
                if dep not in seen:
                    seen.add(dep)
                    todo.append(dep)
        return seen
    launch = closure("probe-x86_64")
    driver = closure("libvulkan_virtio.so")
    check(launch | driver == set(files), "unreachable library")
    for group in (launch, driver):
        missing = set.union(*(imports[n] for n in group)) - set.union(*(exports[n] for n in group))
        check(not missing, sorted(missing)[:12])
    def versions(names):
        symbols = set.union(*(imports[x] for x in names))
        tags = set(s.split("@")[-1] for s in symbols if "@" in s)
        return {k: max((v for v in tags if re.fullmatch(k+r"_[\d.]+", v)),
                       key=lambda v: tuple(map(int, v.split("_")[-1].split("."))), default=None)
                for k in ("GLIBC","GCC","CXXABI","GLIBCXX")}
    return dict(needed=needs, unresolved_strong=[], count=len(files), icd=versions(["libvulkan_virtio.so"]),
                payload=versions(set(files)-set(runtime)), sha256={n:sha(b) for n,b in files.items()})


def alignment(tmp):
    lib = tmp/"libvulkan_virtio.so"
    pinned(lib, "b2f4af718e1aa99c54dd15c510796eb4295fa29aee154bd2a603f435a6acf3f3")
    rel = sp.check_output([LLVM/"llvm-readelf", "-rW", lib], text=True)
    check(re.search(r"001b2018 .*JUMP_SLOT.* drmIoctl ", rel), "drmIoctl relocation")
    lines = []
    for lo, hi in (("1a7f0","1a800"), ("a22f7","a23b5"), ("a2a64","a2a70"),
                   ("a110a","a115f"), ("a28d8","a2915"), ("a2a0f","a2a2d")):
        asm = sp.check_output([LLVM/"llvm-objdump", "-d", "--no-show-raw-insn", "--x86-asm-syntax=intel",
                               "--start-address=0x"+lo, "--stop-address=0x"+hi, lib], text=True)
        lines += [" ".join(line.split()) for line in asm.splitlines() if re.match(r"^\s*[0-9a-f]+:", line)]
    for instr in ("0x1b2018", "a232e: mov qword ptr [rbp - 0x130], 0x4",
                  "a236d: mov esi, 0xc0106443", "a2384: mov qword ptr [rbp - 0x130], 0x9",
                  "a2396: call 0x1a7f0", "a2a64: mov dword ptr [r14 + 0x290], eax",
                  "a110a: mov eax, dword ptr [rdi + 0x290]", "a1122: and rax, rdx",
                  "a114d: mov esi, 0xc038644a", "a115a: call 0x1a7f0"):
        check(any(instr in line for line in lines), instr)
    return dict(static_only=True, plt="0x1a7f0 -> 0x1b2018 drmIoctl",
                condition="GETPARAM(4) succeeds with nonzero HOST_VISIBLE; GETPARAM(9) returns a nonzero power of two",
                effect="0xa2a64 stores alignment; 0xa110a..0xa115a rounds size up before CREATE_BLOB",
                fallback="0xa28df also queries 9 but only as a boolean, not an alignment",
                instructions=lines)


def pack(files):
    files["SHA256SUMS"] = "".join(sha(b)+"  "+p+"\n" for p,b in sorted(files.items())).encode()
    data = io.BytesIO()
    with gzip.GzipFile(fileobj=data, mode="wb", mtime=0, filename="") as gz:
        with tarfile.open(fileobj=gz, mode="w", format=tarfile.USTAR_FORMAT) as tar:
            for p, body in sorted(files.items()):
                info = tarfile.TarInfo(NAME+"/"+p)
                info.size = len(body)
                info.mode = 0o755 if p in ("run.sh","probe-x86_64") else 0o644
                tar.addfile(info, io.BytesIO(body))
    return data.getvalue()


def emit(path, data):
    check(path.resolve() == path, path)
    if path.exists():
        check(path.read_bytes() == data, "refusing to replace "+str(path))
        return
    path.parent.mkdir(exist_ok=True, parents=True)
    with path.open("xb") as f:
        f.write(data)
    if path.name in ("run.sh", "probe-x86_64"):
        path.chmod(0o700)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fetch", action="store_true", help="rebuild from pinned deb URLs instead of offline verification")
    args = parser.parse_args()
    check(sum(f.stat().st_size for f in D.rglob("*") if f.is_file()) < 350*1024**2, "insufficient refresh budget")
    archive = D/(NAME+".tar.gz")
    report = {"resolute": None}
    pinned(D/"ubuntu.gpg", "aff7b0bd431039349cfd2b8e97e722f360f61dd02f1c2087f911d80c5bd57614")
    new = signed("tenacious", report)
    with tempfile.TemporaryDirectory(dir=D) as root:
        tmp = Path(root)
        if not args.fetch:
            blob = pinned(archive, DELIVERY)
            kit = readkit(blob, NAME)
            pins = json.loads(kit["pins.json"])
            for pkg, (version, expected, _, _) in CHANGE.items():
                row = new[pkg]
                check(row["Version"] == version and row["Architecture"] == "amd64" and
                      pins[pkg] == dict(url=DIST+row["Filename"], version=version, sha256=expected,
                                        sha512=row["SHA512"], suite="tenacious"), pkg)
            base = readkit(pinned(FEX/"fex-play.tar.gz", BASE), "fex-play")
            runtime = {Path(k).name:v for k,v in base.items() if k.startswith("rootfs/")}
        else:
            kit, runtime = stage(tmp, report, new)
        report["elf"] = audit(tmp, kit, runtime)
        report["alignment"] = alignment(tmp)
        packed = pack(kit)
        line = sha(packed)+"  "+archive.name+"\n"
        check(sha(packed) == DELIVERY, "kit digest changed")
        if not args.fetch:
            check(packed == blob, "archive layout or mode differs")
            pinned(D/(archive.name+".sha256"), sha(line.encode()))
            for p,b in kit.items():
                pinned(OUT/p, sha(b))
                check(bool((OUT/p).stat().st_mode & 0o111) == (p in ("run.sh","probe-x86_64")), p)
            check({str(f.relative_to(OUT)) for f in OUT.rglob("*") if f.is_file()} == set(kit), "extra files")
        else:
            report["archive_sha256"] = sha(packed)
            for p,b in kit.items():
                emit(OUT/p, b)
            emit(archive, packed)
            emit(D/(archive.name+".sha256"), line.encode())
            emit(D/"verification.json", (json.dumps(report, indent=2)+"\n").encode())
        print(line, end="")
        print("static ELF:", report["elf"]["count"], report["elf"]["payload"])


if __name__ == "__main__":
    main()
