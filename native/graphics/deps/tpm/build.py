"""Rebuild only the uninstalled Windows VMM's Apple Silicon TPM dependency.

python3 -IBS native/graphics/deps/tpm/build.py --source libtpms-0.10.3.tar.gz \
    --out target/tmp/neptune-tpm-0.10.3
Requires Xcode, Homebrew autoconf/automake/libtool/pkgconf and openssl@4.
The output is independent of the VMM's approved library and state.
"""
import argparse
import json
import os
from pathlib import Path
import platform
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1]))
from deps.build import BIN, runner
from deps.virgl.build import TEMP, digest, floor, publish, read, require, save, unpack


SOURCE = dict(root="libtpms-0.10.3", license="LICENSE",
              url="https://github.com/stefanberger/libtpms/archive/refs/tags/v0.10.3.tar.gz",
              commit="e09759c53e2184f5a4865f21aa03ef7036e29bbb",
              sha256="624b1bb12f0c491c1bcad7ea5255997a3b2620a05daae3d6ad0f803891cb4723")
SSL = Path("/opt/homebrew/opt/openssl@4")
CRYPTO = SSL / "lib/libcrypto.4.dylib"
LIB = "libtpms.0.dylib"
EXPORTS = ("RegisterCallbacks", "ChooseTPMVersion", "MainInit", "Terminate",
           "Process", "VolatileAll_Store")
OPTIONS = ("--with-openssl", "--with-tpm1", "--with-tpm2", "--enable-hardening")
DEPLOYMENT = "15.0"


def configure(source, work, run):
    src = work / "src"
    unpack(source, src, SOURCE)
    tools = {"clang": BIN / "clang", "autoconf": "autoconf", "automake": "automake",
             "libtool": "/opt/homebrew/bin/glibtoolize"}
    versions = {k: run(v, "--version").splitlines()[0] for k, v in tools.items()}
    run("autoreconf", "--force", "--install", cwd="src", LIBTOOLIZE=tools["libtool"])
    run("./configure", *OPTIONS, cwd="src", CPPFLAGS=f"-I{SSL}/include",
        LDFLAGS=f"-L{SSL}/lib", CFLAGS="-O2 -g0")
    config = (src / "config.h").read_text().splitlines()
    for key in ("WITH_TPM1", "WITH_TPM2", "HAVE_LIBCRYPTO", "USE_OPENSSL_CRYPTO_LIBRARY"):
        require(f"#define {key} 1" in config, f"missing {key}")
    flags = dict(line.split(" = ", 1) for line in (src / "src/Makefile").read_text().splitlines()
                 if line.startswith(("AM_CFLAGS = ", "HARDENING_CFLAGS = ", "HARDENING_LDFLAGS = ")))
    for name in ("SYMMETRIC", "EC", "ECDSA", "RSA", "SSKDF"):
        require(f"-DUSE_OPENSSL_FUNCTIONS_{name}=1" in flags["AM_CFLAGS"].split(),
                f"unexpected OpenSSL selection: {name}")
    require("-fstack-protector-strong" in flags["HARDENING_CFLAGS"].split(), "missing hardening")

    # GNU libtool requires an absolute install prefix. Change only the Darwin
    # install name in its generated link recipes, before the linker runs.
    script = src / "libtool"
    text = script.read_text()
    old = r"-install_name \$rpath/\$soname"
    require(old in text, "unrecognized Darwin libtool")
    script.write_text(text.replace(old, r"-install_name @rpath/\$soname"))
    return dict(versions=versions, flags=flags, deployment=DEPLOYMENT, configure=OPTIONS)


def collect(work, run, info):
    src = work / "src"
    lib = src / "src/.libs" / LIB
    data = read(lib)
    require(data[:8] == bytes.fromhex("cffaedfe0c000001") and
            int.from_bytes(data[12:16], "little") == 6, "expected arm64 Mach-O dylib")
    require(not any(s in data for s in (os.fsencode(work), b"/Volumes/", b"/Users/")),
            "private path in library")
    linked = run(BIN / "otool", "-L", lib).splitlines()[1:]
    names = [line.split(" (compatibility version", 1)[0].strip() for line in linked]
    require(names == ["@rpath/" + LIB, str(CRYPTO), "/usr/lib/libSystem.B.dylib"] and
            "(compatibility version 11.0.0, current version 11.3.0)" in linked[0] and
            "LC_RPATH" not in run(BIN / "otool", "-l", lib), f"unexpected dylib links: {linked}")
    defined = set(run(BIN / "nm", "-arch", "arm64", "-g", "-U", "-j", lib).splitlines())
    api = ["TPMLIB_" + name for name in EXPORTS]
    require(all("_" + name in defined for name in api), "incomplete VMM exports")
    result = work / "result"
    save(result / LIB, data)
    (result / LIB).chmod(0o700)
    for name in ("LICENSE", "CREDITS"):
        save(result / name, read(src / name))
    files = {p.name: digest(read(p)) for p in result.iterdir()}
    info.update(schema=1, source=SOURCE, builder=digest(read(HERE / "build.py")), arch="arm64",
                files=files, exports=api, linked=names, bytes=len(data))
    save(result / "receipt.json", (json.dumps(info, indent=2, sort_keys=True) + "\n").encode())
    return result


def build(source, out, work):
    floor()
    run = runner(work, DEPLOYMENT)
    crypto = digest(read(CRYPTO))
    info = configure(source, work, run)
    print("Building libtpms 0.10.3 (TPM 1.2 + 2.0, -j2)", flush=True)
    run("make", "-C", "src", "-j2", "libtpms.la", cwd="src")
    read(CRYPTO, crypto)
    info["libcrypto_sha256"] = crypto
    result = collect(work, run, info)
    publish(out, result)
    print(info["files"][LIB], LIB)


def main():
    p = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    p.add_argument("--source", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True, help="new directory directly under target/tmp")
    a = p.parse_args()
    require(sys.flags.isolated and sys.flags.no_site and sys.dont_write_bytecode, "use python3 -IBS")
    require(sys.platform == "darwin" and platform.machine() == "arm64" and os.geteuid() != 0,
            "requires an unprivileged Apple Silicon Mac")
    os.umask(0o077)
    out = a.out.absolute()
    require(TEMP.resolve(strict=True) == TEMP and out.parent == TEMP and
            not os.path.lexists(out), "unsafe or existing output")
    with tempfile.TemporaryDirectory(dir=TEMP, prefix=".tpm-") as scratch:
        build(a.source, out, Path(scratch))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, tarfile.TarError) as exc:
        sys.exit(f"libtpms: {exc}")
