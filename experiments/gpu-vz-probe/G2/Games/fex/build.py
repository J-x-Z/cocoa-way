#!/usr/bin/env python3
"""Build the portable archive on macOS. Uses only the pinned offline cache."""
import gzip
import os
from pathlib import Path
import re
import shutil
import subprocess as sp
import sys
import tarfile
import tempfile

sys.dont_write_bytecode = True
from verify import SOURCE, BASE, CACHE, check, digest, verify

LLVM = Path(os.environ.get("LLVM_BIN", "/opt/homebrew/opt/llvm/bin"))
CLANG, READELF = LLVM / "clang", LLVM / "llvm-readelf"
ARCHIVE = "fex-play.tar.gz"


def extract(pkg, destination, *members):
    destination.mkdir(parents=True, exist_ok=True)
    tar = sp.check_output(["bsdtar", "-xOf", CACHE / (pkg + ".deb"), "data.tar*"])
    sp.run(["bsdtar", "-xf", "-", *("./" + m for m in members)], cwd=destination,
           input=tar, check=True)


def stage(out, build):
    paths = {
        "fex": {"usr/bin/FEX": "bin/FEX", "usr/bin/FEXServer": "bin/FEXServer",
                "usr/share/fex-emu/GuestThunks/libVDSO-guest.so": "thunks/libVDSO-guest.so",
                "usr/share/doc/fex-emu-armv8.0/copyright": "notices/FEX"},
        "gcc": {"usr/lib/aarch64-linux-gnu/libgcc_s.so.1": "arm64/libgcc_s.so.1"},
        "stdcpp": {"usr/lib/aarch64-linux-gnu/libstdc++.so.6.0.33": "arm64/libstdc++.so.6"},
        "gcc-notice": {"usr/share/doc/gcc-14-base/copyright": "notices/GCC"},
        "glibc": {"usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2": "rootfs/lib64/ld-linux-x86-64.so.2",
                  "usr/lib/x86_64-linux-gnu/libc.so.6": "rootfs/lib/x86_64-linux-gnu/libc.so.6",
                  "usr/lib/x86_64-linux-gnu/libm.so.6": "rootfs/lib/x86_64-linux-gnu/libm.so.6",
                  "usr/share/doc/libc6/copyright": "notices/glibc"},
    }
    for pkg, members in paths.items():
        src = build / pkg
        extract(pkg, src, *members)
        for name, target in members.items():
            f = out / target
            f.parent.mkdir(parents=True, exist_ok=True)
            check((src / name).is_file() and not (src / name).is_symlink(), "Unexpected member: " + name)
            shutil.copyfile(src / name, f)
            f.chmod(0o755 if target.startswith(("bin/", "rootfs/lib64/")) else 0o644)
    for name in ("run.sh", "pins.json"):
        shutil.copyfile(SOURCE / name, out / name)
    (out / "run.sh").chmod(0o755)


def compile_probe(out, build):
    include = build / "dev/usr/include"
    crt = build / "dev/usr/lib/x86_64-linux-gnu"
    extract("glibc-dev", build / "dev", "usr/include", *("usr/lib/x86_64-linux-gnu/" + o
             for o in ("Scrt1.o", "crti.o", "crtn.o")))
    builtin = Path(sp.check_output([CLANG, "-print-resource-dir"], text=True).strip()) / "include"
    sp.run([CLANG, "--target=x86_64-linux-gnu", "-march=x86-64", "-nostdinc",
            "-isystem", builtin, "-isystem", include / "x86_64-linux-gnu", "-isystem", include,
            "-std=c11", "-fPIE", "-O2", "-Wall", "-Wextra", "-Werror", "-c",
            SOURCE / "smoke.c", "-o", build / "smoke.o"], check=True)
    sp.run(["ld.lld", "-m", "elf_x86_64", "-pie", "-z", "now", "-z", "relro",
            "-z", "noexecstack", "--build-id=sha1", "--dynamic-linker=/lib64/ld-linux-x86-64.so.2",
            "-rpath", "/lib/x86_64-linux-gnu:/lib64", crt / "Scrt1.o", crt / "crti.o",
            build / "smoke.o", out / "rootfs/lib/x86_64-linux-gnu/libc.so.6",
            crt / "crtn.o", "-o", out / "smoke-x86_64"], check=True)
    (out / "smoke-x86_64").chmod(0o755)


def audit(out):
    sp.run(["bash", "-n", out / "run.sh"], check=True)
    needed = {True: set(), False: set()}
    provided = {True: set(), False: set()}
    for f in sorted(out.rglob("*")):
        if not f.is_file() or f.read_bytes()[:4] != b"\x7fELF":
            continue
        name = f.relative_to(out).as_posix()
        arm = name.startswith(("arm64/", "bin/"))
        machine = "AArch64" if arm else "X86-64"
        info = sp.check_output([READELF, "-h", "-l", "-d", "-V", f], text=True)
        check(re.search(r"Machine:\s+.*" + machine, info, re.I), "Wrong machine: " + name)
        deps = set(re.findall(r"NEEDED.*?\[([^\]]+)\]", info))
        allowed = ({"libstdc++.so.6", "libgcc_s.so.1", "libc.so.6", "libm.so.6",
                    "ld-linux-aarch64.so.1"} if arm else {"ld-linux-x86-64.so.2", "libc.so.6", "libm.so.6"})
        check(deps <= allowed, "Missing ELF dependency: " + str(deps - allowed))
        symbols = sp.check_output([READELF, "--dyn-syms", "--wide", f], text=True)
        for row in symbols.splitlines():
            fields = row.split()
            if len(fields) < 8 or not fields[0].endswith(":") or fields[4] not in ("GLOBAL", "WEAK", "UNIQUE"):
                continue
            symbol = fields[7].replace("@@", "@")
            if fields[6] != "UND":
                provided[arm].add(symbol)
            elif fields[4] == "GLOBAL":
                needed[arm].add(symbol)
        if name.startswith("bin/"):
            check("interpreter: /lib/ld-linux-aarch64.so.1]" in info, "Bad ARM interpreter")
        if f.name == "smoke-x86_64":
            check("interpreter: /lib64/ld-linux-x86-64.so.2]" in info and deps == {"libc.so.6"}
                  and "/lib/x86_64-linux-gnu:/lib64" in info, "Invalid dynamic probe")
        print(name, "->", ", ".join(sorted(deps)))
    for arm in (True, False):
        missing = needed[arm] - provided[arm]
        # Only the native Arch loader, libc and libm are intentionally external.
        if arm:
            versions = [s.split("@GLIBC_")[1] for s in missing if "@GLIBC_" in s]
            newest = max(tuple(map(int, v.split("."))) for v in versions)
            check(newest <= (2, 43), "Newer ARM glibc required")
            print("Arch glibc maximum required version:", ".".join(map(str, newest)))
            missing = {s for s in missing if "@GLIBC_" not in s}
        check(not missing, "Unresolved strong symbols: " + str(sorted(missing)[:10]))
    check(any(s.startswith("sqrt@") for s in provided[False]), "Missing x86_64 libm sqrt")
    print("ELF symbol versions OK (native glibc checked by version only)")


def pack(out, build):
    files = sorted(p for p in out.rglob("*") if p.is_file())
    (out / "SHA256SUMS").write_text("".join(digest(p) + "  " + p.relative_to(out).as_posix() + "\n"
                                           for p in files))
    archive = build / ARCHIVE
    with archive.open("wb") as fp, gzip.GzipFile(filename="", fileobj=fp, mode="wb", mtime=0) as gz:
        with tarfile.open(fileobj=gz, mode="w", format=tarfile.USTAR_FORMAT) as tf:
            for p in sorted(out.rglob("*")):
                if not p.is_file():
                    continue
                info = tf.gettarinfo(str(p), arcname="fex-play/" + p.relative_to(out).as_posix())
                info.mtime = info.uid = info.gid = 0
                info.uname = info.gname = ""
                info.mode = 0o755 if p.stat().st_mode & 0o111 else 0o644
                with p.open("rb") as fd:
                    tf.addfile(info, fd)
    final = BASE / ARCHIVE
    if final.exists():
        check(not final.is_symlink() and digest(final) == digest(archive),
              "refusing to replace a different FEX payload")
    else:
        archive.rename(final)
    result = digest(BASE / ARCHIVE) + "  " + ARCHIVE + "\n"
    manifest = BASE / (ARCHIVE + ".sha256")
    if manifest.exists():
        check(not manifest.is_symlink() and manifest.read_text() == result, "changed payload manifest")
    else:
        with manifest.open("x") as f:
            f.write(result)
    print(result, end="")


if __name__ == "__main__":
    verify()
    with tempfile.TemporaryDirectory(prefix="stage-", dir=BASE) as td:
        build = Path(td)
        out = build / "fex-play"
        stage(out, build)
        compile_probe(out, build)
        audit(out)
        pack(out, build)
