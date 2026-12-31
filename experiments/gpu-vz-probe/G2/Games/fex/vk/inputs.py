"""Use the already authenticated frozen FEX cache, without writing to it."""
import hashlib
import json
import lzma
import os
from pathlib import Path
import re
import subprocess as sp
import sys
import tempfile

SRC = Path(__file__).resolve().parent
D = SRC.parents[2] / ".build/play/fex-vk-prep"
if D.resolve() != D or SRC.stat().st_dev == Path("/").stat().st_dev:
    raise SystemExit("use the external development volume")
os.umask(0o077)
D.mkdir(mode=0o700, parents=True, exist_ok=True)
OLD = D.parent / "fex-prep"
CACHE = D / "cache"
DIST = "https://archive.ubuntu.com/ubuntu/"
PPA = "https://ppa.launchpadcontent.net/fex-emu/fex/ubuntu/"
ARM = "https://ports.ubuntu.com/ubuntu-ports/"
FINGERPRINT = "F6ECB3762474EDA9D21B7022871920D1991BC93C"
ROOTSHA = "7b8cd2695edc31126a40eaa71c7b9c3fd0b6885c0f78d86364cffec3d85b757d"
INDEX = "ed9ac41cb263efaecc5a06a0742dc56570e2fb5ff94c4f2e4b2fbdcddd73cf24"
BASE = {"fex": "30c2d1e2a3e22937b7003a002761c8c786a4b0d1069f12f4b3d7af9d2292b487",
        "glibc-dev": "6c8def1cafec89468fef8bd0d7a4eb66192a7850bf17c9decf7bca8fcf3dd5fa",
        "glibc": "c13775dc0c984403f3fcad229d14507a9f387763bd07ace1e5f93897ee6b8434"}
THUNK = "libstdc++6 libgcc-s1 gcc-16-base libx11-6 libxcb1 libxau6 libxdmcp6 libvulkan-dev".split()
LLVM = Path(os.environ.get("LLVM_BIN", "/opt/homebrew/opt/llvm/bin"))
ELF = LLVM / "llvm-readelf"
os.chdir(D)
os.environ.update(HOME=str(D), TMPDIR=str(D), XDG_CACHE_HOME=str(D), LC_ALL="C")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def check(cond, message):
    if not cond:
        raise SystemExit(str(message))


def get_index():
    data = OLD / "cache/amd64.xz"
    release = OLD / "cache/amd64.InRelease"
    with tempfile.TemporaryDirectory(dir=D) as tmp:
        env = dict(os.environ, GNUPGHOME=tmp)
        key = Path(tmp) / "key.gpg"
        sp.run(["gpg", "--no-options", "--batch", "--dearmor", "-o", key, OLD / "cache/ubuntu.asc"], env=env, check=True)
        sig = sp.check_output(["gpgv", "--status-fd", "1", "--keyring", key, release], env=env, text=True)
        check("[GNUPG:] VALIDSIG " + FINGERPRINT + " " in sig, "Ubuntu signature")
    check(digest(data) == INDEX and re.search(r"^ +"+INDEX+r"\s+\d+\s+main/binary-amd64/Packages.xz$", release.read_text(), re.M), "Ubuntu index")
    records = {}
    for section in lzma.decompress(data.read_bytes()).decode().strip().split("\n\n"):
        a = dict(line.split(": ", 1) for line in section.splitlines() if not line.startswith(" ") and ": " in line)
        if "Package" in a:
            records[a["Package"]] = a
    return records


def inputs(names, fetch=False):
    CACHE.mkdir(exist_ok=True)
    check(digest(OLD / "fex-play.tar.gz") == ROOTSHA, "FEX archive pin changed")
    pins = json.loads((SRC.parent / "pins.json").read_text())
    records = get_index()
    paths = {}
    receipt = {"fex-play.tar.gz": {"sha256": ROOTSHA}}
    for name, want in BASE.items():
        path = OLD / "cache" / (name + ".deb")
        check(digest(path) == want, name)
        cfg = pins["ppa" if name == "fex" else "amd64"]
        receipt[name] = {"url": cfg["base"] + "/" + cfg["packages"][name][0], "sha256": want}
        paths[name] = path
    total = 0
    for name in names:
        r = records[name]
        url = DIST + r["Filename"]
        size = int(r["Size"])
        total += size
        check(total < 65000000 and r["Architecture"] in ("amd64", "all"), name)
        path = CACHE / (name + ".deb")
        if not path.exists() and fetch:
            tmp = path.with_suffix(".part")
            try:
                sp.run(["curl", "-qfsSL", "--proto", "=https", "--retry", "1", "--max-time", "60",
                        "--max-filesize", str(size), "-o", tmp, url], check=True)
                check(digest(tmp) == r["SHA256"], name)
                tmp.replace(path)
            finally:
                tmp.unlink(missing_ok=True)
        check(path.is_file() and path.stat().st_size == size and digest(path) == r["SHA256"], "missing or bad package: " + name)
        receipt[name] = {"version": r["Version"], "url": url, "sha256": r["SHA256"]}
        paths[name] = path
    print("verified frozen inputs:", len(paths), "extra bytes", total, flush=True)
    return paths, receipt


if __name__ == "__main__":
    inputs(THUNK, "--fetch" in sys.argv)
