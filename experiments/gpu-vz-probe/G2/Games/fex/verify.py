#!/usr/bin/env python3
"""Authenticate frozen apt inputs; do not install or run package scripts."""
import argparse
import gzip
import hashlib
import json
import lzma
import os
from pathlib import Path
import subprocess as sp

SOURCE = Path(__file__).resolve().parent
BASE = SOURCE.parents[1] / ".build/play/fex-prep"
CACHE = BASE / "cache"


def check(ok, message):
    if not ok:
        raise SystemExit(message)


def obtain(name, url, limit, fetch):
    path = CACHE / name
    if not path.is_file():
        check(fetch, "Missing offline input: " + name)
        temp = path.with_suffix(".part")
        try:
            sp.run(["curl", "-qfsSL", "--proto", "=https", "--max-time", "90",
                    "--retry", "1", "--max-filesize", str(limit), "-o", str(temp), url], check=True)
            temp.replace(path)
        finally:
            temp.unlink(missing_ok=True)
    check(path.stat().st_size <= limit, "Oversize: " + name)
    return path


def digest(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def verify(fetch=False):
    check(BASE.resolve() == BASE and SOURCE.stat().st_dev != Path("/").stat().st_dev,
          "use the external development volume")
    os.umask(0o077)
    BASE.mkdir(mode=0o700, parents=True, exist_ok=True)
    os.chdir(BASE)
    os.environ.update(HOME=str(BASE), TMPDIR=str(BASE), GNUPGHOME=str(BASE / "gnupg"),
                      LC_ALL="C", XDG_CACHE_HOME=str(BASE))
    CACHE.mkdir(mode=0o700, exist_ok=True)
    Path("gnupg").mkdir(mode=0o700, exist_ok=True)
    for repo, cfg in json.loads((SOURCE / "pins.json").read_text()).items():
        ppa = repo == "ppa"
        fp = cfg["signer"]
        key = obtain(("ppa" if ppa else "ubuntu") + ".asc",
                     "https://keyserver.ubuntu.com/pks/lookup?op=get&search=0x" + fp, 100000, fetch)
        ring = BASE / "gnupg" / "verify.gpg"
        sp.run(["gpg", "--no-options", "--batch", "--yes", "--dearmor", "-o", str(ring), str(key)], check=True)
        prefix = cfg["base"] + "/dists/" + cfg["suite"] + "/"
        release = obtain(("" if ppa else repo + ".") + "InRelease", prefix + "InRelease", 2000000, fetch)
        res = sp.run(["gpgv", "--status-fd", "1", "--keyring", str(ring), str(release)],
                     stdout=sp.PIPE, stderr=sp.PIPE, text=True)
        check(res.returncode == 0 and "[GNUPG:] VALIDSIG " + fp + " " in res.stdout,
              "Bad signature: " + repo + " " + res.stderr)
        index = "main/binary-" + cfg["arch"] + "/" + cfg["index"]
        matches = [line.split() for line in release.read_text().splitlines()
                   if line.endswith(" " + index) and len(line.split()[0]) == 64]
        check(len(matches) == 1, "Missing SHA-256 for " + index)
        sha, size, _ = matches[0]
        path = obtain("Packages.gz" if ppa else repo + ".xz", prefix + index, 4500000, fetch)
        check(path.stat().st_size == int(size) and digest(path) == sha, "Index mismatch: " + repo)
        wanted = {item[0]: (name, item) for name, item in cfg["packages"].items()}
        with (gzip if ppa else lzma).open(path, "rt") as f:
            fields = {}
            for line in f:
                if line.strip():
                    if line.startswith(("Filename: ", "Size: ", "SHA256: ", "Architecture: ", "Version: ")):
                        k, v = line.rstrip().split(": ", 1)
                        fields[k] = v
                    continue
                filename = fields.get("Filename")
                if filename in wanted:
                    name, (_, n, expected) = wanted.pop(filename)
                    check((fields["Architecture"], int(fields["Size"]), fields["SHA256"]) ==
                          (cfg["arch"], n, expected), "Not signed as pinned: " + name)
                    deb = obtain(name + ".deb", cfg["base"] + "/" + filename, n, fetch)
                    check(deb.stat().st_size == n and digest(deb) == expected, "Package mismatch: " + name)
                    print(repo, name, fields["Version"], expected[:16], "OK", flush=True)
                fields = {}
        check(not wanted, "Pinned package missing from index: " + str(list(wanted)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--fetch", action="store_true", help="host only: obtain missing files over HTTPS")
    verify(parser.parse_args().fetch)
