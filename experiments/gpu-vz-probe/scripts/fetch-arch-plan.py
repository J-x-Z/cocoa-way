#!/usr/bin/env python3
"""Fetch exactly the guest's frozen full-upgrade plan, at most two HTTPS jobs."""
import concurrent.futures
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import time
from urllib.parse import unquote, urlparse

root = Path(__file__).resolve().parent.parent
source = Path(sys.argv[1]).resolve()
if not source.is_relative_to(root / "evidence/arch"):
    raise SystemExit("plan must be a local Arch evidence log")
entries = {}
for row in source.read_text(errors="replace").splitlines():
    match = re.search(r"ARCH_PACKAGE\|([^\r\n]+)", row)
    if not match:
        continue
    name, version, size, sha256, url = match.group(1).split("|")
    parsed = urlparse(url)
    filename = unquote(parsed.path.rsplit("/", 1)[-1])
    size = int(size)
    if (parsed.scheme != "https" or parsed.netloc != "mirrors.tuna.tsinghua.edu.cn"
            or not parsed.path.startswith("/archlinuxarm/aarch64/")
            or not re.fullmatch(r"[A-Za-z0-9_+.:@~-]+\.pkg\.tar\.(xz|zst|gz)", filename)
            or not re.fullmatch(r"[0-9a-f]{64}", sha256)
            or not 0 < size <= 220 * 1024**2):
        raise SystemExit("unsafe or oversized package plan entry: " + name)
    entries[name] = dict(name=name, version=version, size=size, sha256=sha256,
                         url=url, filename=filename)
if not 20 <= len(entries) <= 130 or sum(p["size"] for p in entries.values()) > 700 * 1024**2:
    raise SystemExit("package plan exceeds count/size bounds or is incomplete")
if any(name.startswith("linux-firmware") for name in entries):
    raise SystemExit("firmware data exclusion did not resolve as intended")
locked = json.loads((root / "Arch/packages.lock.json").read_text())
if list(entries.values()) != locked:
    raise SystemExit("guest resolution differs from the reviewed package lock; refusing downloads")
destination = root / ".build/arch/packages"
destination.mkdir(parents=True, exist_ok=True)
(destination.parent / "package-plan.json").write_text(json.dumps(list(entries.values()), indent=2) + "\n")
(destination.parent / "package-plan.rows").write_text("".join(
    "|".join(str(package[key]) for key in ("name", "version", "size", "sha256", "url")) + "\n"
    for package in locked))
deadline = time.monotonic() + 145

def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()

def fetch(package):
    path = destination / package["filename"]
    if path.exists() and path.stat().st_size == package["size"] and digest(path) == package["sha256"]:
        print("ARCH_HOST_PACKAGE_CACHED", package["name"], flush=True)
        return fetch_signature(package, path)
    remaining = int(deadline - time.monotonic())
    if remaining < 5:
        return False
    partial = path.with_suffix(path.suffix + ".part")
    command = ["curl", "--fail", "--location", "--silent", "--show-error",
               "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "10",
               "--max-time", str(min(130, remaining)), "--max-filesize", str(package["size"]),
               "--output", str(partial), package["url"]]
    if partial.exists() and 0 < partial.stat().st_size < package["size"]:
        command[1:1] = ["--continue-at", "-"]
    result = subprocess.run(command, check=False)
    if result.returncode or not partial.exists() or partial.stat().st_size != package["size"]:
        print("ARCH_HOST_PACKAGE_INCOMPLETE", package["name"], result.returncode, flush=True)
        return False
    if digest(partial) != package["sha256"]:
        raise RuntimeError("repository SHA256 mismatch: " + package["name"])
    partial.replace(path)
    print("ARCH_HOST_PACKAGE_PASS", package["name"], package["version"], package["size"],
          package["sha256"], flush=True)
    return fetch_signature(package, path)

def fetch_signature(package, path):
    signature = path.with_name(path.name + ".sig")
    if signature.exists() and 0 < signature.stat().st_size <= 65536:
        return True
    remaining = int(deadline - time.monotonic())
    if remaining < 5:
        return False
    partial = signature.with_suffix(".sig.part")
    result = subprocess.run(["curl", "--fail", "--location", "--silent", "--show-error",
        "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "10",
        "--max-time", str(min(20, remaining)), "--max-filesize", "65536",
        "--output", str(partial), package["url"] + ".sig"], check=False)
    if result.returncode or not partial.exists() or not 0 < partial.stat().st_size <= 65536:
        print("ARCH_HOST_SIGNATURE_INCOMPLETE", package["name"], result.returncode, flush=True)
        return False
    partial.replace(signature)
    print("ARCH_HOST_SIGNATURE_FETCHED", package["name"], flush=True)
    return True

print("ARCH_HOST_PACKAGE_PLAN", len(entries), sum(p["size"] for p in entries.values()), flush=True)
with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
    results = list(pool.map(fetch, entries.values()))
if not all(results):
    raise SystemExit("bounded batch incomplete; rerun against the same plan to reuse verified files")
print("ARCH_HOST_PACKAGE_SET_PASS count=" + str(len(entries)), flush=True)
