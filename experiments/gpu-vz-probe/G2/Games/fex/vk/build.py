#!/usr/bin/env python3
import sys
sys.dont_write_bytecode = True
import gzip
import json
import re
import shutil
import subprocess as sp
import tarfile
import tempfile
from pathlib import Path
from inputs import D, SRC, OLD, THUNK, ELF, LLVM, check, inputs, digest


def data(deb):
    return sp.check_output(["bsdtar", "-xOf", deb, "data.tar*"])


def extract(deb, target, *members):
    target.mkdir(parents=True, exist_ok=True)
    sp.run(["bsdtar", "-xf", "-", *("./"+f for f in members)],
           input=data(deb), cwd=target, check=True)


def elf(path, *args):
    return sp.check_output([ELF, "--wide", *args, path], text=True)


def install_lib(pkg, out, paths, soname):
    tar = data(paths[pkg])
    names = sp.check_output(["bsdtar", "-tf", "-"], input=tar).decode().splitlines()
    # The ABI SONAME is not necessarily a prefix of the packaged file name.
    stem = soname.split(".so", 1)[0] + ".so"
    members = [n for n in names if n.startswith("./usr/lib/x86_64-linux-gnu/"+stem) and
               re.fullmatch(re.escape(stem)+r"(\.\d+)*", Path(n).name)]
    check(members, "No shared object: " + pkg)
    dst = out / "x64" / soname
    for name in sorted(members, key=len, reverse=True):
        so = sp.check_output(["bsdtar", "-xOf", "-", name], input=tar)
        if so.startswith(b"\x7fELF"):
            dst.write_bytes(so)
            if "Library soname: [" + soname + "]" in elf(dst, "-d"):
                break
    else:
        raise SystemExit("Missing ELF with SONAME " + soname)
    notice = "./usr/share/doc/"+pkg+"/copyright"
    if notice in names:
        body = sp.check_output(["bsdtar", "-xOf", "-", notice], input=tar)
        if body:
            (out / "notices" / pkg).write_bytes(body)


def stage(paths, work, out):
    for sub in ("x64", "host", "notices"):
        (out / sub).mkdir(parents=True, exist_ok=True)
    for name, dest in (("usr/share/fex-emu/GuestThunks/libvulkan-guest.so", "x64/libvulkan.so.1"),
                       ("usr/lib/aarch64-linux-gnu/fex-emu/HostThunks/libvulkan-host.so", "host/libvulkan-host.so"),
                       ("usr/share/doc/fex-emu-armv8.0/copyright", "notices/FEX")):
        extract(paths["fex"], work, name)
        shutil.copyfile(work/name, out/dest)
    extract(paths["gcc-16-base"], work, "usr/share/doc/gcc-16-base/copyright")
    shutil.copyfile(work/"usr/share/doc/gcc-16-base/copyright", out/"notices/GCC")
    for pkg, name in (("libstdc++6","libstdc++.so.6"), ("libgcc-s1","libgcc_s.so.1"),
                      ("libx11-6","libX11.so.6"), ("libxcb1","libxcb.so.1"),
                      ("libxau6","libXau.so.6"), ("libxdmcp6","libXdmcp.so.6")):
        install_lib(pkg, out, paths, name)


def compile_probe(paths, work, out, caps=False):
    extract(paths["libvulkan-dev"], work, "usr/include")
    crt = work / "usr/lib/x86_64-linux-gnu"
    extract(paths["glibc-dev"], work, "usr/include", *("usr/lib/x86_64-linux-gnu/" + s
            for s in ("crti.o", "crtn.o", "Scrt1.o")))
    extract(paths["glibc"], work, "usr/lib/x86_64-linux-gnu/libc.so.6")
    clang = LLVM / "clang"
    builtins = Path(sp.check_output([clang, "-print-resource-dir"], text=True).strip()) / "include"
    inc = work / "usr/include"
    sp.run([clang, "--target=x86_64-linux-gnu", "-march=x86-64", "-nostdinc", "-isystem", builtins,
            "-isystem", inc/"x86_64-linux-gnu", "-isystem", inc, "-std=c11", "-O2", "-Wall", "-Wextra",
            "-Werror", "-fPIE", *(["-DCW_D3D_CAPS"] if caps else []),
            "-c", SRC/"probe.c", "-o", work/"probe.o"], check=True)
    # DT_RPATH intentionally reaches nested x86 dependencies, ahead of the ARM loader path.
    sp.run(["ld.lld", "-m", "elf_x86_64", "-pie", "-z", "now", "-z", "relro", "-z", "noexecstack",
            "--build-id=sha1", "--dynamic-linker=/lib64/ld-linux-x86-64.so.2", "--disable-new-dtags",
            "-rpath", "$ORIGIN/x64:/lib/x86_64-linux-gnu:/lib64", crt/"Scrt1.o", crt/"crti.o",
            work/"probe.o", out/"x64/libvulkan.so.1", crt/"libc.so.6", crt/"crtn.o",
            "-o", out/"probe-x86_64"], check=True)
    (out/"probe-x86_64").chmod(0o755)


def audit(work, out):
    sp.run(["bsdtar", "-xzf", OLD/"fex-play.tar.gz"], check=True, cwd=work)
    base = work/"fex-play"
    for arm in (False, True):
        if arm:
            group = list((out/"host").glob("*.so")) + list((base/"arm64").iterdir())
        else:
            group = [out/"probe-x86_64", *list((out/"x64").iterdir()),
                     *[p for p in (base/"rootfs").rglob("*") if p.is_file()]]
        providers, refs = set(), set()
        for f in group:
            headers = elf(f, "-h", "-d")
            check(("AArch64" if arm else "X86-64") in headers, f)
            names = {p.name for p in group}
            if arm:
                names.update(("libc.so.6", "libm.so.6", "ld-linux-aarch64.so.1"))
            missing = set(re.findall(r"NEEDED.*?\[([^\]]+)\]", headers)) - names
            check(not missing, str(f) + " needs " + str(missing))
            for row in elf(f, "--dyn-syms").splitlines():
                s = row.split()
                if len(s) < 8 or not s[0].endswith(":") or s[4] not in ("GLOBAL", "WEAK", "UNIQUE"):
                    continue
                sym = s[7].replace("@@", "@")
                if s[6] != "UND":
                    providers.add(sym)
                    if "@@" in s[7]:
                        providers.add(sym.split("@")[0])
                elif s[4] == "GLOBAL":
                    refs.add(sym)
        missing = refs - providers
        if arm:
            missing = {x for x in missing if not re.search(r"@GLIBC_[0-9.]+$", x)}
        check(not missing, "unresolved: " + str(sorted(missing)[:8]))
        print("verified", "AArch64 (except native glibc)" if arm else "x86_64", len(group), "ELFs")
    check("libvulkan.so.1" in elf(out/"probe-x86_64", "-d"), "Vulkan link missing")


def pack(out, work, suffix=""):
    sp.run(["bash", "-n", out/"run.sh"], check=True)
    files = sorted(p for p in out.rglob("*") if p.is_file())
    (out/"SHA256SUMS").write_text("".join(digest(f)+"  "+str(f.relative_to(out))+"\n" for f in files))
    name = out.name + suffix + ".tar.gz"
    with (work/name).open("wb") as stream, gzip.GzipFile(filename="",fileobj=stream,mode="wb",mtime=0) as gz:
        with tarfile.open(fileobj=gz, mode="w", format=tarfile.USTAR_FORMAT) as tf:
            for f in sorted(p for p in out.rglob("*") if p.is_file()):
                info = tf.gettarinfo(str(f), arcname=out.name+"/"+str(f.relative_to(out)))
                info.mtime = info.uid = info.gid = 0
                info.uname = info.gname = ""
                info.mode = 0o755 if f.stat().st_mode & 0o111 else 0o644
                with f.open("rb") as fh:
                    tf.addfile(info, fh)
    if (D/name).exists():
        check(not (D/name).is_symlink() and digest(work/name) == digest(D/name),
              "refusing to replace a different test kit")
    else:
        (work/name).rename(D/name)
    line = digest(D/name)+"  "+name+"\n"
    stamp = D/(name+".sha256")
    if stamp.exists():
        check(not stamp.is_symlink() and stamp.read_text() == line, "stale kit checksum")
    else:
        with stamp.open("x") as handle:
            handle.write(line)
    print(line, end="")


if __name__ == "__main__":
    paths, sources = inputs(THUNK, "--fetch" in sys.argv)
    with tempfile.TemporaryDirectory(dir=D) as td:
        work = Path(td)
        out = work/"fex-vk"
        stage(paths, work, out)
        caps = "--d3d-caps" in sys.argv
        compile_probe(paths, work, out, caps=caps)
        audit(work, out)
        if "--check" not in sys.argv:
            (out/"pins.json").write_text(json.dumps(sources, indent=2)+"\n")
            shutil.copyfile(SRC/"run.sh", out/"run.sh")
            (out/"run.sh").chmod(0o755)
            pack(out, work, "-caps" if caps else "")
