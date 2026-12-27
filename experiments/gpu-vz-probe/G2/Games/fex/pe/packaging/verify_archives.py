"""Check the original COAST pins and both internal manifests without extracting files."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import sys
import tarfile

sys.dont_write_bytecode = True
from wine import PE, imports, require

ARCHIVES = {
    "fex-pe": "e8343394719cd3875a8eb7d5aed5de71842ae44b204b261aca77484a6a136b37",
    "fex-pe-dxvk": "a30918f0c5b913f88c5a89ff440b7c0297d6a7b0bad06757c4d31e43752f1b75",
}
FROZEN = {
    "run.sh": "585a97ada210c67abf90578d43ebca5b7ba5afae74d0fdc2973c57cef17ced99",
    "scene.sh": "bdf56c3c6a536c2c80f67f29fa0828a651766c1a5c177afbd2633ae282d28d1c",
}
SCENE = "e2e8099d66b07087dda30c9ac6c5652b296eea202b643576c7ee6982ea8ceb2b"
PROBE = "1f44f0c15a70b155f63d0c9ccb3999b27a77645cf4555dc0ab855bd1c0104b88"


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def pinned(path, digest):
    require(path.is_file(), f"Missing input: {path}")
    data = path.read_bytes()
    require(hashlib.sha256(data).hexdigest() == digest, f"SHA-256 mismatch: {path}")
    return data


def inputs():
    parser = argparse.ArgumentParser(description="D is the read-only external input directory.")
    parser.add_argument("--scene", type=Path, required=True, help="external AMD64 scene, never packaged")
    args = parser.parse_args()
    if not os.environ.get("D") or not Path(os.environ["D"]).is_dir():
        parser.error("set D to an existing input directory")
    return Path(os.environ["D"]).resolve(), pinned(args.scene, SCENE)


def manifest(hashes):
    return "".join(f"{digest}  {name}\n" for name, digest in sorted(hashes.items())).encode()


def check_pe(blob, available):
    normal, delay = imports(blob)
    missing = (set(normal) | set(delay)) - available
    require(not missing, f"Missing AMD64 imports: {missing}")


def verify(directory, scene):
    available = set()
    for name, expected in ARCHIVES.items():
        path = directory / (name + ".tar.gz")
        require(sha(path) == expected, f"Archive SHA-256 mismatch: {path}")
        require(path.with_suffix(".gz.sha256").read_bytes() == f"{expected}  {path.name}\n".encode(),
                f"Incorrect sidecar: {path}")
        hashes, modes = {}, {}
        sums, pins = None, {}
        with tarfile.open(path, "r|gz", bufsize=256 << 10) as tar:
            for item in tar:
                rel = item.name.removeprefix(name + "/")
                require(item.isfile() and rel != item.name and rel not in modes and
                        not Path(rel).is_absolute() and ".." not in Path(rel).parts, item.name)
                modes[rel] = item.mode
                stream = tar.extractfile(item)
                if rel == "SHA256SUMS":
                    sums = stream.read()
                    continue
                if rel == "pins.json":
                    receipt = stream.read()
                    pins = json.loads(receipt)
                    hashes[rel] = hashlib.sha256(receipt).hexdigest()
                else:
                    hashes[rel] = hashlib.file_digest(stream, "sha256").hexdigest()
                if rel.startswith(("wine/" + PE, "dxvk/")):
                    available.add(Path(rel).name)
        require(sums == manifest(hashes), f"Internal SHA256SUMS mismatch: {name}")
        require(SCENE not in hashes.values(), "Scene embedded in archive")
        if name == "fex-pe":
            require(hashes["cw-pe.exe"] == PROBE, "Unexpected console PE")
            commands = ["run.sh", "cw-pe.exe", "wine/bin/wineserver", "wine/lib/wine/x86_64-unix/wine"]
        else:
            require(pins["scene-external"]["sha256"] == SCENE, "Unexpected scene pin")
            commands = ["scene.sh"]
        require(hashes[commands[0]] == FROZEN[commands[0]], "Unexpected frozen launcher")
        require(all(modes[key] & 0o111 for key in commands), f"Missing executable mode: {name}")
        print(path.name, expected, len(hashes), "members + SHA256SUMS")
    check_pe(scene, available)
    print("External scene: AMD64, imports and SHA-256 verified", SCENE)


if __name__ == "__main__":
    verify(*inputs())
