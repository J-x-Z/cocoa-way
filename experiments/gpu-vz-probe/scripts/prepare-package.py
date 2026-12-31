#!/usr/bin/env python3
"""Fetch locked source tarballs only; localize manifests without running Git."""
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
from urllib.parse import urlparse

root = Path(__file__).resolve().parent.parent
base = root / ".build/package-work"
base.mkdir(exist_ok=True)
pins = json.loads((root / ".build/contract/Package.resolved").read_text())["pins"]
original_versions = {pin["identity"]: pin["state"].get("version", "unknown") for pin in pins}
overrides = json.loads((root / "Integration/package-overrides.json").read_text())
for pin in pins:
    if pin["identity"] in overrides:
        pin["state"].update({key: overrides[pin["identity"]][key] for key in ["revision", "version"]})
receipt = []

def extract(archive, destination):
    destination.mkdir(exist_ok=True)
    with tarfile.open(archive) as tar:
        for member in tar:
            parts = Path(member.name).parts[1:]
            if not parts:
                continue
            if ".." in parts or member.isdev():
                raise ValueError("unsafe archive member")
            member.name = str(Path(*parts))
            tar.extract(member, destination, filter="data")

upstream = base / "containerization"
if not (upstream / "Package.swift").exists():
    extract(root / ".build/containerization-src.tar.gz", upstream)
for pin in pins:
    name = pin["identity"]
    location = urlparse(pin["location"])
    assert location.netloc == "github.com"
    repo = location.path.strip("/").removesuffix(".git")
    revision = pin["state"]["revision"]
    archive = base / (name + ".tar.gz")
    source = base / name
    marker = source / ".g0-revision"
    if name in overrides and (not marker.exists() or marker.read_text().strip() != revision):
        if source.exists():
            proof = root / "evidence/advance-original-package-sources" / name
            proof.mkdir(parents=True, exist_ok=True)
            for relative in ["Package.swift.upstream", "Sources/_CryptoExtras/RSA/RSA_boring.swift",
                             "Sources/_CryptoExtras/Key Derivation/PBKDF2/BoringSSL/PBKDF2_commoncrypto.swift"]:
                item = source / relative
                if item.exists(): shutil.copyfile(item, proof / item.name)
            assert source.resolve().parent == base.resolve() and not source.is_symlink()
            shutil.rmtree(source)
        if archive.exists(): archive.rename(base / (name + "-original-" + original_versions[name] + ".tar.gz"))
    if not archive.exists():
        subprocess.run(["curl", "-fSL", "--max-time", "30", "--max-filesize", "25165824",
                        "https://codeload.github.com/" + repo + "/tar.gz/" + revision,
                        "-o", str(archive)], check=True, timeout=35)
    if not (source / "Package.swift").exists():
        extract(archive, source)
    marker.write_text(revision + "\n")
    receipt.append({"identity": name, "revision": revision, "version": pin["state"].get("version"),
                    "sha256": hashlib.sha256(archive.read_bytes()).hexdigest()})
    print("PIN_FETCHED", name, flush=True)
(root / "evidence/advance-package-pins.json").write_text(json.dumps(receipt, indent=2) + "\n")

def localize(text):
    pattern = re.compile(r'\.package\s*\(')
    result = []; cursor = 0
    while match := pattern.search(text, cursor):
        start = match.start(); index = match.end(); depth = 1; quoted = False; escaped = False
        while index < len(text) and depth:
            char = text[index]
            if quoted:
                if escaped: escaped = False
                elif char == "\\": escaped = True
                elif char == '"': quoted = False
            elif char == '"': quoted = True
            elif char == '(': depth += 1
            elif char == ')': depth -= 1
            index += 1
        chunk = text[start:index]
        url = re.search(r'url:\s*"(https://github.com/[^"\s]+)"', chunk)
        if url:
            name = url.group(1).rstrip("/").removesuffix(".git").split("/")[-1].lower()
            target = base / name
            if not target.is_dir():
                print("UNLOCKED_CONDITIONAL_URL", url.group(1), flush=True)
            else:
                chunk = '.package(path: "' + str(target) + '")'
        result.append(text[cursor:start] + chunk); cursor = index
    result.append(text[cursor:])
    return "".join(result)

for package in [upstream, *(base / pin["identity"] for pin in pins)]:
    for manifest in package.glob("Package*.swift"):
        original = manifest.with_suffix(manifest.suffix + ".upstream")
        if not original.exists(): original.write_bytes(manifest.read_bytes())
        manifest.write_text(localize(original.read_text()))
print("LOCAL_MANIFESTS_READY source-code-unmodified", flush=True)
