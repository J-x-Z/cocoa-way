#!/usr/bin/env python3
"""Pack the locked preview workspaces from a read-only crates.io sparse cache (macOS).

python3 -IBS scripts/cargo_sources.py --offline --output NEW
Move the resulting directory as a unit. Use its reported --cargo-sources-sha256
with --cargo-sources DIR in prepare.py or build-surface-kit.py. No user config,
credentials, local path crates or build products are included.
"""
import argparse
from contextlib import ExitStack, contextmanager
import ctypes
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TMP = ROOT / "target/tmp"
INDEX = "index.crates.io-1949cf8c6b5b557f"
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
HOST = "aarch64-apple-darwin"
WORKSPACES = ((".", HOST, ()), ("graphics/surface-metal", HOST, ("--features", "linear-game")),
              ("graphics/wayland-lite", "aarch64-unknown-linux-musl", ("--features", "game-slot")))


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def inventory():
    import tomllib

    locks, crates = {}, {}
    for folder, _, _ in WORKSPACES:
        path = ROOT / folder / "Cargo.lock"
        raw = path.read_bytes()
        locks[path.relative_to(ROOT).as_posix()] = hashlib.sha256(raw).hexdigest()
        for p in tomllib.loads(raw.decode())["package"]:
            if "source" not in p:  # Includes the repository's patched Smithay and Wayland.
                continue
            name, version, pin = p["name"], p["version"], p.get("checksum", "")
            require(p["source"] == REGISTRY and re.fullmatch(r"[a-zA-Z0-9_-]+", name)
                    and re.fullmatch(r"[0-9][a-zA-Z0-9.+_-]*", version)
                    and re.fullmatch("[0-9a-f]{64}", pin), "unapproved lock entry: " + name)
            require(crates.setdefault((name, version), pin) == pin, "conflicting checksums: " + name)
    return locks, crates


def seed(registry, home, crates):
    # Like build-waypipe-ab.py, give Cargo only the selected index pages and
    # archives, never the developer's writable registry or unpacked sources.
    files = {Path("index", INDEX, "config.json"): None}
    for (name, version), pin in sorted(crates.items()):
        n = name.lower()
        prefix = (Path(str(len(n))) if len(n) < 3 else
                  Path("3", n[0]) if len(n) == 3 else Path(n[:2], n[2:4]))
        files[Path("index", INDEX, ".cache", prefix, n)] = None
        files[Path("cache", INDEX, f"{name}-{version}.crate")] = pin
    missing = [str(p) for p in files if not (registry / p).is_file()]
    require(not missing, "missing offline registry inputs:\n" + "\n".join(missing))
    for rel, pin in files.items():
        source, dest = registry / rel, home / "registry" / rel
        require(not source.is_symlink(), "redirected registry input: " + str(rel))
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, dest)
        if pin:
            with dest.open("rb") as f:
                require(hashlib.file_digest(f, "sha256").hexdigest() == pin, "archive checksum: " + rel.name)


def fingerprint(directory, locks, crates):
    # Bind actual bytes to the reviewed digest, not just Cargo's editable
    # .cargo-checksum.json files. Neither absolute paths nor mtimes travel.
    require(directory.is_dir() and directory.resolve(strict=True) == directory, "expected canonical source directory")
    packages = {f"{n}-{v}": h for (n, v), h in crates.items()}
    require({p.name for p in directory.iterdir()} == packages.keys(), "unexpected Cargo source inventory")
    digest = hashlib.sha256(json.dumps(locks, sort_keys=True).encode())
    for name, pin in sorted(packages.items()):
        root = directory / name
        require(stat.S_ISDIR(root.lstat().st_mode), "not a source directory: " + name)
        for path in sorted(root.rglob("*")):
            mode = path.lstat().st_mode
            if stat.S_ISDIR(mode):
                continue
            require(stat.S_ISREG(mode), "non-file in vendored crate: " + name)
            with path.open("rb") as f:
                digest.update(path.relative_to(directory).as_posix().encode() + b"\0"
                              + hashlib.file_digest(f, "sha256").digest())
        require(json.loads((root / ".cargo-checksum.json").read_bytes())["package"] == pin,
                "wrong vendored package: " + name)
    return digest.hexdigest()


def cargo_env(home, directory=None):
    home.mkdir(mode=0o700, exist_ok=True)
    if directory is not None:
        # This absolute location exists only for this invocation, including
        # Cargo commands whose working directory is outside the checkout.
        with (home / "config.toml").open("x", encoding="utf-8") as f:
            f.write('[source.crates-io]\nreplace-with = "cw-offline"\n[source.cw-offline]\n'
                    'directory = ' + json.dumps(str(directory), ensure_ascii=False) + '\n')
    return dict(CARGO_HOME=str(home), CARGO_NET_OFFLINE="true", RUSTUP_AUTO_INSTALL="0",
                CARGO_REGISTRIES_CRATES_IO_PROTOCOL="sparse")


def arguments(parser):
    parser.add_argument("--cargo-sources", type=Path, help="relocated scripts/cargo_sources.py tree; implies offline")
    parser.add_argument("--cargo-sources-sha256", help="approved tree digest from scripts/cargo_sources.py")


def source_flags(directory, guest):
    # Keep package/file/line in panics without embedding the developer's home,
    # checkout or temporary vendor location. Cargo's encoded form keeps spaces.
    current = os.environ.get("CARGO_ENCODED_RUSTFLAGS")
    flags = current.split("\x1f") if current else []
    if current is None:
        flags.extend(arg for arg in os.environ.get("RUSTFLAGS", "").split(" ") if arg)
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    rustup = Path(os.environ.get("RUSTUP_HOME", Path.home() / ".rustup"))
    roots = [(ROOT, "src"), (directory or cargo / "registry/src", "crates"),
             (rustup / "toolchains", "rust")]
    if guest:
        roots.append((guest.parent.parent, "guest-rust"))
    # rustc gives the last matching prefix priority.
    for path, name in sorted(roots, key=lambda pair: len(pair[0].parts)):
        if not path.is_absolute() or path == Path("/"):
            continue
        require("\x1f" not in str(path), "invalid Cargo path separator")
        flags.append(f"--remap-path-prefix={path}=/cocoa-way/{name}")
    return "\x1f".join(flags)


@contextmanager
def selected(args):
    root, pin = args.cargo_sources, args.cargo_sources_sha256
    with ExitStack() as stack:
        directory = root.absolute() if root else None
        settings = {}
        if directory or pin is not None:
            require(directory and pin and re.fullmatch("[0-9a-f]{64}", pin),
                    "supply --cargo-sources and --cargo-sources-sha256")
            require(fingerprint(directory, *inventory()) == pin, "Cargo source tree or workspace locks changed")
            tmp = stack.enter_context(tempfile.TemporaryDirectory(dir=scratch(), prefix=".cw-cargo-home-"))
            settings.update(cargo_env(Path(tmp), directory))
        settings["CARGO_ENCODED_RUSTFLAGS"] = source_flags(directory, args.guest_rustc)
        previous = {k: os.environ.get(k) for k in settings}
        try:
            os.environ.update(settings)
            yield
        finally:
            for key, value in previous.items():
                if value is None:
                    os.environ.pop(key, None)
                else:
                    os.environ[key] = value


def scratch():
    require(sys.platform == "darwin" and TMP.resolve() == TMP and ROOT.stat().st_dev != Path("/").stat().st_dev
            and shutil.disk_usage(ROOT).free > 300 << 30, "need external macOS checkout and 300 GiB reserve")
    # A clean source archive has no target/ hierarchy.
    TMP.mkdir(mode=0o700, parents=True, exist_ok=True)
    require(TMP.stat().st_dev == ROOT.stat().st_dev, "target/tmp is on a different volume")
    return TMP


def metadata(work, directory):
    env = dict(os.environ, **cargo_env(work / "check", directory), TMPDIR=str(work),
               CARGO_TARGET_DIR=str(work / "target"))
    counts = {}
    for folder, target, features in WORKSPACES:
        raw = subprocess.check_output(["cargo", "metadata", "--offline", "--locked", "--format-version", "1",
                                      "--manifest-path", ROOT / folder / "Cargo.toml", "--filter-platform", target,
                                      *features], cwd=work, env=env, timeout=120)
        packages = json.loads(raw)["packages"]
        for p in packages:
            parent = Path(p["manifest_path"]).parent
            if p["name"] in ("smithay", "wayland-backend"):
                require(p["source"] is None and parent == ROOT / "vendor" / p["name"],
                        "expected repository patch: " + p["name"])
            if p["source"] is None:
                require(parent.is_relative_to(ROOT) and not parent.is_relative_to(ROOT / "target"),
                        "unexpected local crate: " + p["name"])
            else:
                require(p["source"] == REGISTRY and parent == directory / (p["name"] + "-" + p["version"]),
                        "crate did not resolve from the offline tree: " + p["name"])
        counts[folder] = len(packages)
    return counts


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--offline", required=True, action="store_true", help="required; never fetch missing crates")
    parser.add_argument("--registry", type=Path, help="read-only Cargo registry/ containing cache/ and index/")
    parser.add_argument("--output", required=True, type=Path, help="new directory on the checkout volume")
    a = parser.parse_args()
    os.umask(0o077)
    dest = a.output.absolute()
    scratch()
    require(not os.path.lexists(dest) and dest.parent.resolve(strict=True) == dest.parent
            and dest.parent.stat().st_dev == TMP.stat().st_dev, "expected fresh same-volume --output")
    require(shutil.disk_usage(TMP).free > 302 << 30, "reserve 300 GiB plus 2 GiB for vendoring")
    locks, crates = inventory()
    registry = a.registry or Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry"
    with tempfile.TemporaryDirectory(dir=TMP, prefix=".cw-cargo-") as tmp:
        work = Path(tmp)
        home, sources = work / "cargo", work / "sources"
        seed(registry, home, crates)
        env = dict(os.environ, **cargo_env(home), TMPDIR=tmp, CARGO_TARGET_DIR=str(work / "target"))
        sync = [arg for sub, _, _ in WORKSPACES[1:] for arg in ("--sync", ROOT / sub / "Cargo.toml")]
        subprocess.run(["cargo", "vendor", "--quiet", "--locked", "--offline", "--versioned-dirs",
                        "--manifest-path", ROOT / "Cargo.toml", *sync, sources],
                       cwd=work, env=env, stdout=subprocess.DEVNULL, check=True, timeout=300)
        pin = fingerprint(sources, locks, crates)
        counts = metadata(work, sources)
        require(inventory()[0] == locks, "workspace locks changed during preparation")
        scratch()
        rename = ctypes.CDLL(None, use_errno=True).renamex_np
        rename.argtypes = (ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint)
        if rename(bytes(sources), bytes(dest), 4):  # Darwin RENAME_EXCL
            raise OSError(ctypes.get_errno(), "exclusive source publication failed")
    print(json.dumps(dict(crates=len(crates), locks=locks, metadata=counts, cargo_sources_sha256=pin)))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as exc:
        sys.exit(f"Offline Cargo sources: {exc}")
