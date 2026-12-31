"""Authenticate local metadata and build the original per-archive receipts, offline."""
import gzip
import lzma
import os
from pathlib import Path
import re
import subprocess as sp
import tempfile

from verify_archives import sha
from wine import require

HQ = "https://dl.winehq.org/wine-builds/ubuntu/"
UB = "https://archive.ubuntu.com/ubuntu/"
PPA_FP = "D43F640145369C51D786DDEA76F1A20FF987672F"
UB_FP = "F6ECB3762474EDA9D21B7022871920D1991BC93C"
WINE_VERSION = "11.0.0.0~noble-1"
WINE_INDEX = "ce8b48b6bad7a2174e645ece42811d330628e27b7bf22dc31965fd6a52396d73"
WINE = {"common": "04e7b4b995262c734019099d93277d8f219f7d180ebb65b5ccb3df7f97be1078",
        "amd64": "6cb835e2171b5572b17f1c06729735c2c7e40178239d7fa6c29ef14bd9b40d16"}
ROOT = "7b8cd2695edc31126a40eaa71c7b9c3fd0b6885c0f78d86364cffec3d85b757d"
THUNK = "42c4ae2334127ed992366c3f7703238daddef45866eb62c91b46340bc0a3f843"
LIBS = {
    "libunwind8":["libunwind.so.8"], "liblzma5":["liblzma.so.5"],
    "libfreetype6":["libfreetype.so.6"], "libbrotli1":["libbrotlidec.so.1","libbrotlicommon.so.1"],
    "libbz2-1.0":["libbz2.so.1.0"],"libpng16-16t64":["libpng16.so.16"],"zlib1g":["libz.so.1"],
    "libfontconfig1":["libfontconfig.so.1"],"libexpat1":["libexpat.so.1"],
    "libgcc-s1":["libgcc_s.so.1"],"gcc-16-base":[]
}


def verify_release(key, release, fp, work):
    with tempfile.TemporaryDirectory(dir=work) as temp:
        env = dict(os.environ, GNUPGHOME=temp)
        ring = Path(temp) / "key.gpg"
        sp.run(["gpg", "--no-options", "--batch", "--dearmor", "-o", ring, key], env=env, check=True)
        result = sp.run(["gpgv", "--status-fd", "1", "--keyring", ring, release],
                        env=env, capture_output=True, text=True)
        require(result.returncode == 0 and "[GNUPG:] VALIDSIG " + fp + " " in result.stdout,
                f"Bad signature: {release}")
    print("VALIDSIG", fp, flush=True)


def index(file, release, location, expected, wanted):
    actual = sha(file)
    require(actual == expected and re.search(r"^\s*"+actual+r"\s+"+str(file.stat().st_size)+r"\s+"+
            re.escape(location)+r"$",release.read_text(),re.M), "Bad index "+str(file))
    opener = gzip if file.suffix == ".gz" else lzma
    fields = {}
    with opener.open(file,"rt") as f:
        for line in f:
            if not line.strip():
                if fields.get("Package") in wanted and fields.get("Architecture") in ("amd64","all"):
                    yield fields
                fields = {}
            elif line.startswith(("Package: ","Architecture: ","Version: ","Filename: ","Size: ","SHA256: ")):
                name, value = line.rstrip().split(": ",1)
                fields[name] = value


def packages(d, work):
    base, vk = d.parent / "fex-prep", d.parent / "fex-vk-prep"
    paths, pins = {}, {}

    def add(row, origin, name):
        size, digest = int(row["Size"]), row["SHA256"]
        path = d / "cache" / (name + ".deb")
        shared = vk / "cache" / path.name
        if origin == UB and shared.is_file():
            path = shared
        require(path.is_file() and path.stat().st_size == size and sha(path) == digest,
                f"Missing or changed: {path}")
        paths[name] = path
        pins[name] = dict(url=origin + row["Filename"], version=row["Version"], bytes=size, sha256=digest)

    hrel, urel = d / "winehq.InRelease", base / "cache/amd64.InRelease"
    verify_release(d / "winehq.key", hrel, PPA_FP, work)
    verify_release(base / "cache/ubuntu.asc", urel, UB_FP, work)
    for row in index(d / "winehq.gz", hrel, "main/binary-amd64/Packages.gz",
                     WINE_INDEX, {"wine-stable", "wine-stable-amd64"}):
        if row["Version"] == WINE_VERSION:
            key = "common" if row["Package"] == "wine-stable" else "amd64"
            require(row["SHA256"] == WINE[key], "Unexpected WineHQ pin")
            add(row, HQ, key)
    for row in index(base / "cache/amd64.xz", urel, "main/binary-amd64/Packages.xz",
                     "ed9ac41cb263efaecc5a06a0742dc56570e2fb5ff94c4f2e4b2fbdcddd73cf24", LIBS):
        add(row, UB, row["Package"])
    for row in index(d / "universe.xz", urel, "universe/binary-amd64/Packages.xz",
                     "1587be86d66d38542325215e0e109f75bd695c8f24d793ace2762038a6ad581e", {"dxvk-wine64"}):
        add(row, UB, row["Package"])
    require(set(paths) == set(WINE) | set(LIBS) | {"dxvk-wine64"}, "Incomplete package set")
    for path, digest in ((base / "fex-play.tar.gz", ROOT), (vk / "fex-vk.tar.gz", THUNK)):
        require(sha(path) == digest, f"FEX input changed: {path}")
        paths[path.name] = path
        pins[path.name] = {"sha256": digest}
    return paths, pins
