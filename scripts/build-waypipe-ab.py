#!/usr/bin/env python3
"""Offline Waypipe A/B pair. Run with Python 3.12+ on the arm64 Mac."""

import hashlib
import io
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/wp-ab-pair"
REPO = ROOT.parent / "waypipe-darwin"
TAG = "refs/tags/v0.11.3-darwin.1"
REV = "b293606dc1ad88a14ac9409cb0d948a6ea901750"
HOST = "aarch64-apple-darwin"
GUEST = "aarch64-unknown-linux-musl"
RUST = Path(os.environ.get("RUSTUP_HOME", Path.home() / ".rustup")) / "toolchains/nightly-aarch64-apple-darwin/bin"
CLT = Path("/Library/Developer/CommandLineTools")
REGISTRY = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry"
INDEX = "index.crates.io-1949cf8c6b5b557f"


def seed_cache(lock):
    # Copy only lockfile entries. Cargo's own locks and cache database stay private.
    paths = [Path("index", INDEX, "config.json")]
    for p in tomllib.loads(lock.read_text())["package"]:
        if "source" not in p:
            continue
        name = p["name"]
        prefix = (Path(str(len(name))) if len(name) < 3 else
                  Path("3", name[0]) if len(name) == 3 else Path(name[:2], name[2:4]))
        paths.append(Path("index", INDEX, ".cache", prefix, name))
        paths.append(Path("cache", INDEX, f"{name}-{p['version']}.crate"))
    for rel in paths:
        if (REGISTRY / rel).is_file():  # Some optional/platform crates aren't needed.
            dest = OUT / "cargo/registry" / rel
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(REGISTRY / rel, dest)


def main():
    os.umask(0o077)
    if OUT.resolve() != OUT or ROOT.stat().st_dev == Path("/").stat().st_dev:
        raise SystemExit("Expected an external project checkout with a local target")
    for sub in ("tmp", "cache", "home", "cargo", "source"):
        (OUT / sub).mkdir(parents=True, exist_ok=True)
    env = dict(
        PATH=f"{RUST}:{CLT}/usr/bin:/opt/homebrew/bin:/usr/bin:/bin",
        TMPDIR=OUT / "tmp", TMP=OUT / "tmp", TEMP=OUT / "tmp",
        HOME=OUT / "home", XDG_CACHE_HOME=OUT / "cache",
        CLANG_MODULE_CACHE_PATH=OUT / "cache/clang", SDKROOT=CLT / "SDKs/MacOSX.sdk",
        CARGO_HOME=OUT / "cargo", CARGO_TARGET_DIR=OUT, CARGO_NET_OFFLINE="true",
        RUSTC=RUST / "rustc", RUSTDOC=RUST / "rustdoc", RAYON_NUM_THREADS="1",
        CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="rust-lld",
        GIT_OPTIONAL_LOCKS="0", GIT_NO_LAZY_FETCH="1",
    )
    policy = '''(version 1)(allow default)(deny network*)(deny file-write*)
                 (allow file-write* (subpath (param "OUTPUT")) (literal "/dev/null"))'''

    def run(*args, cwd=OUT, capture=False):
        return subprocess.run(["/usr/bin/sandbox-exec", "-D", f"OUTPUT={OUT}", "-p", policy, *args],
                              cwd=cwd, env=env, stdout=subprocess.PIPE if capture else None,
                              check=True).stdout

    git = ["git", "-C", REPO]
    if run(*git, "rev-parse", TAG + "^{commit}", capture=True).decode().strip() != REV:
        raise SystemExit("Waypipe release tag mismatch")
    src = OUT / "source"
    with tarfile.open(fileobj=io.BytesIO(run(*git, "archive", REV, capture=True))) as archive:
        archive.extractall(src, filter="data")
    seed_cache(src / "Cargo.lock")
    # src/wayland_gen.rs is tracked. Match compile_wrapper.sh without running Meson.
    version = tomllib.loads((src / "Cargo.toml").read_text())["package"]["version"]
    env["WAYPIPE_VERSION"] = (f"{version} (commit {REV})\nfeatures:\n"
                              "  lz4: false\n  zstd: false\n  dmabuf: false\n  video: false")
    for target in (GUEST, HOST):
        run(RUST / "cargo", "build", "--offline", "--locked", "--release",
            "--no-default-features", "-j1", "--bin", "waypipe", "--target", target, cwd=src)
        binary = OUT / target / "release/waypipe"
        print(hashlib.sha256(binary.read_bytes()).hexdigest(), binary, flush=True)
    run(binary, "--version")
    run(binary, "--help")


if __name__ == "__main__":
    main()
