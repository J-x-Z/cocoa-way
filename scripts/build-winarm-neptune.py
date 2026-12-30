#!/usr/bin/env python3
"""Offline CWNC-only BridgeVM helper. Never installs or launches the resulting Contents."""
import argparse
from hashlib import sha256
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
RUNTIME = ROOT / "scripts/build-winarm-runtime.py"
RUNTIME_SHA = "1197412118e7b62d0dae022e888a9b903d65ed22cfefa20d9f044a58c48fb1c7"
CLOSE = ROOT / "native/hvf/cwn_close"
INPUTS = {
    "media.patch": "4edacc6eb4824d4fc9318b63d84716b77894ab22b32ceb5635a6ed5c8fd17d35",
    "endpoint.c": "3f30424a798c7280c18149580acee78b4dd9140871747f4ec2d52ffc4cba2be4",
    "gpu_lab.rs": "15047a26f5c64ada3501463104c30e72bcee1caa84865167f53a05796a72e5be",
    "gpu_port.rs": "6b1569235d362620cc782511002af7fed26bb5a025d563d14e8f0fbfa567a1bc",
    "vmm.patch": "3770a574ae537db31a8033ab75f6b6c4f0621d5b024089aa376b5f67a48b9dc4",
    "renderer.patch": "70d58ff930883fd20ad9b78ae8cfaa1fd082e93a8d0ec4bd652906c0b6af018b",
    "agent-slim.patch": "3ce6a43dd862b2f145012ff0e233ff46752a952c57453ccc0dc4d967e4dcd90a",
}
VIRGL = "libvirglrenderer.1.dylib"
VIRGL_PIN = "f97c9801da38729a5652d0bce0323f8be2fed944d79da46ecceb00e3fe46a72e"
FRAMEWORKS = "@executable_path/../Frameworks"
# Separate offline build inputs. Neither package is an approved boot image.
SOURCE_CLIENT = "f53fd1a557f8bbdccce9e270caf2757050d670edef71798d89b2ca9bcd727e41"
SIGNED_CLIENT = "d9a5a5f1d45699de37208937fe557914f973f4b39363784dfe928f2574a9c02c"
SOURCE_TPM = "7a73a74e09199ea4604de8985700e05fd3fe1c8adf2ba47895b9a492935af90d"
FLOOR = 300 << 30
SCRATCH = 2 << 30


def sources():
    # Use the portable recipe's helper and pins, not its installation build or output.
    if RUNTIME.is_symlink() or sha256(RUNTIME.read_bytes()).hexdigest() != RUNTIME_SHA:
        raise ValueError("portable Windows runtime recipe changed")
    recipe = runpy.run_path(str(RUNTIME))
    paths, w, h = recipe["lab_paths"], recipe["w"], recipe["helper"]()
    w.require(paths.ROOT == ROOT == h["ROOT"] and w.TARGET == ROOT / "target", "wrong HVF source tree")
    common = (("keyboard", "KEY_PATCH_SHA"), ("nvme-setup", "NVME_PATCH"),
              ("readonly-source", "READ_PATCH"), ("input-socket", "INPUT_PATCH"),
              ("frame-notify", "FRAME_PATCH"))
    pins = {ROOT / "native/hvf/patches" / (name + ".patch"): recipe[key] for name, key in common}
    pins.update({CLOSE / name: pin for name, pin in INPUTS.items()})
    for path, pin in pins.items():
        paths.owned(path, ROOT.stat().st_dev, directory=False)
        w.require(h["digest"](path) == pin, "changed CWNC input: " + path.name)
    return paths, w, h, pins


def reserve(target, extra=0):
    if shutil.disk_usage(target).free < FLOOR + extra:
        raise ValueError("CWNC requires a 300 GiB external reserve plus build space")


def environment(paths, w, work, start_gate):
    prefix = paths.brew()
    tools, sdk = paths.xcode()
    for binary in ("cargo", "rustc"):
        paths.installed(prefix, "bin/" + binary, executable=True)
    cache = paths.target_directory(paths.installation("CARGO_HOME"))
    w.require(cache.parent == w.TARGET and cache.name.startswith("cargo-"),
              "use a dedicated offline Cargo cache at target/cargo-*")
    # Import only immutable registry inputs. Cargo's locks, unpacked sources,
    # config, build-script outputs and target state never use the donor cache.
    home = work / "cargo-home"
    (home / "registry").mkdir(parents=True)
    for name in ("index", "cache"):
        (home / "registry" / name).symlink_to(paths.target_directory(cache / "registry" / name))
    if (cache / "git/db").is_dir():
        (home / "git").mkdir()
        (home / "git/db").symlink_to(paths.target_directory(cache / "git/db"))
    flags = [f"-Clinker={tools}/clang", f"--remap-path-prefix={work}=/cocoa-way/build",
             f"--remap-path-prefix={work / 'src'}=/cocoa-way/bridgevm", f"-Lnative={work}"]
    w.require("\x1f" not in str(work) and not any(c in str(work) for c in ":\r\n"), "invalid build path")
    env = dict(PATH=f"{tools}:{prefix}/bin:/usr/bin:/bin", HOME=str(work), TMPDIR=str(work),
               XDG_CACHE_HOME=str(work), DEVELOPER_DIR=str(paths.installation("DEVELOPER_DIR")),
               SDKROOT=str(sdk), XCRUN_NO_CACHE="1", CC=str(tools / "clang"), CXX=str(tools / "clang++"),
               CARGO_HOME=str(home), CARGO_NET_OFFLINE="true", CARGO_INCREMENTAL="0",
               CARGO_PROFILE_RELEASE_DEBUG="0", CARGO_PROFILE_RELEASE_STRIP="debuginfo",
               CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags), BRIDGEVM_VENUS_PREFIX=str(work),
               GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="/dev/null", GIT_OPTIONAL_LOCKS="0",
               GIT_NO_REPLACE_OBJECTS="1", GIT_NO_LAZY_FETCH="1", GIT_CEILING_DIRECTORIES=str(work))
    if start_gate:
        env["CW_NPT_START_GATE"] = "1"
    return env


def check_link(run, otool, path, *, helper):
    # No absolute donor install name, external search root or unshipped library.
    deps = [line.strip().split(" (compatibility version", 1)[0]
            for line in run(otool, "-L", path).splitlines()[1:]]
    virgl = "@rpath/" + VIRGL
    if deps.count(virgl) != 1 or any(dep != virgl and not dep.startswith(("/System/Library/", "/usr/lib/"))
                                      for dep in deps):
        raise ValueError("unexpected CWNC dynamic dependency: " + path.name)
    roots = re.findall(r"^\s*path (.+) \(offset \d+\)$", run(otool, "-l", path), re.M)
    if (helper and FRAMEWORKS not in roots) or any(root not in (FRAMEWORKS, "@loader_path") for root in roots):
        raise ValueError("unexpected CWNC runtime search path: " + path.name)


def build(inputs, bundle, renderer, start_gate, rebuilt_tpm=None):
    paths, w, h, pins = inputs
    w.external_volume()
    reserve(w.TARGET, SCRATCH)
    paths.reference(w.BRIDGE, w.REV)
    paths.target_directory(renderer.parent)
    if rebuilt_tpm is None:
        paths.target_directory(bundle)
        w.preflight(bundle)
        tpm, tpm_pin = bundle / w.TPMS, w.PINS[w.TPMS]
        raw_pin = client_pin = VIRGL_PIN
    else:
        w.require(start_gate and bundle is None, "source build requires a gate and no donor")
        paths.target_directory(rebuilt_tpm.parent)
        tpm, tpm_pin = rebuilt_tpm, SOURCE_TPM
        raw_pin, client_pin = SOURCE_CLIENT, SIGNED_CLIENT
    w.pinned(tpm, w.TPMS, expected=tpm_pin)
    w.pinned(renderer, VIRGL, expected=raw_pin)
    scratch = paths.target_directory(w.TARGET / "tmp", create=True)
    with tempfile.TemporaryDirectory(dir=scratch, prefix="winarm-cwnc-") as name:
        work = Path(name)
        env = environment(paths, w, work, start_gate)
        sandbox = paths.sandbox(work)
        # Bypass xcrun shims: their cache is outside the sealed build directory.
        developer = Path(env["DEVELOPER_DIR"])
        git = paths.installed(developer, "usr/bin/git", executable=True)
        tools = Path(env["CC"]).parent.relative_to(developer)
        otool, libtool = (
            paths.installed(developer, tools / name, executable=True)
            for name in ("otool", "libtool")
        )

        def run(*args, cwd=work, seconds=30):
            return h["run"](*sandbox, *args, cwd=cwd, env=env, seconds=seconds)

        lib = work / "lib"
        lib.mkdir()
        w.copy_new(renderer, lib / VIRGL, 0o700)
        w.pinned(lib / VIRGL, VIRGL, expected=raw_pin)
        if rebuilt_tpm is not None:
            # Only sign the private copy. The renderer recipe pins its raw linker output.
            run("/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none",
                "--identifier", "org.cocoaway.preview.virgl", lib / VIRGL)
            w.pinned(lib / VIRGL, VIRGL, expected=client_pin)
        run("/usr/bin/codesign", "--verify", "--strict", lib / VIRGL)
        check_link(run, otool, lib / VIRGL, helper=False)
        (lib / "libvirglrenderer.dylib").symlink_to(VIRGL)

        src, archive = work / "src", work / "src.tar"
        env["SOURCE_DATE_EPOCH"] = run(git, "log", "-1", "--format=%ct", w.REV, cwd=w.BRIDGE)
        run(git, "archive", "--prefix=src/", "-o", archive, w.REV, cwd=w.BRIDGE)
        run("/usr/bin/tar", "-xf", archive)
        crate = src / "crates/bridgevm-hvf"
        for path, pin in pins.items():
            local = work / path.name
            w.copy_new(path, local)
            w.require(h["digest"](local) == pin, "input changed during staging: " + path.name)
            if path.suffix == ".patch":
                run(git, "apply", "--whitespace=error", local, cwd=src)
        w.copy_new(work / "gpu_lab.rs", crate / "examples/hvf_gic_boot_probe/agent_console/gpu_lab.rs")
        w.copy_new(work / "gpu_port.rs", crate / "src/virtio_console/gpu_port.rs")
        obj = work / "endpoint.o"
        run(env["CC"], "-arch", "arm64", "-Os", "-std=gnu11", "-fno-modules", "-Wall", "-Wextra",
            "-Werror", "-isysroot", env["SDKROOT"], "-c", work / "endpoint.c", "-o", obj)
        run(libtool, "-static", "-o", work / "libcw_cwn_close.a", obj)
        reserve(w.TARGET, SCRATCH)
        out = work / "rust"
        run("cargo", "build", "--locked", "--offline", "--release", "-j2", "-p", "bridgevm-hvf",
            "--example", "hvf_gic_boot_probe", "--features", "venus", "--target-dir", out,
            cwd=src, seconds=900)

        stage = work / "Contents"
        exe = stage / w.HELPER
        exe.parent.mkdir(parents=True)
        (stage / w.TPMS).parent.mkdir()
        w.copy_new(out / "release/examples/hvf_gic_boot_probe", exe, 0o700)
        check_link(run, otool, exe, helper=True)
        w.require(os.fsencode(work) not in exe.read_bytes(), "CWNC helper contains a temporary path")
        shipped = stage / "Frameworks" / VIRGL
        w.copy_new(lib / VIRGL, shipped, 0o700)
        w.pinned(shipped, VIRGL, expected=client_pin)
        staged_tpm = stage / w.TPMS
        w.copy_new(tpm, staged_tpm)
        w.pinned(staged_tpm, w.TPMS, expected=tpm_pin)
        for binary in (shipped, staged_tpm):
            run("/usr/bin/codesign", "--verify", "--strict", binary)
        if rebuilt_tpm is not None:
            deps = [row.strip().split(" (compatibility version", 1)[0]
                    for row in run(otool, "-L", staged_tpm).splitlines()[1:]]
            w.require(deps == ["@rpath/" + staged_tpm.name, str(w.crypto_library()), "/usr/lib/libSystem.B.dylib"]
                      and "LC_RPATH" not in run(otool, "-l", staged_tpm), "unexpected TPM dependencies")
        h["sign"](exe)
        digest = h["digest"](exe)
        reserve(w.TARGET)
        destination = Path(tempfile.mkdtemp(dir=w.TARGET, prefix="winarm-cwnc-")) / "Contents"
        stage.rename(destination)
        print(destination, digest)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("bundle", type=Path, nargs="?", help="local pinned Contents under target/")
    parser.add_argument("--neptune-close", type=Path, metavar="LIBVIRGL", help="pinned arm64 renderer under target/")
    parser.add_argument("--rebuilt-tpm", type=Path, metavar="LIBTPMS",
                        help="offline build with source-built TPM and raw virgl client instead of a donor")
    parser.add_argument("--start-gate", action="store_true", help="require PROBE/READY before allocation")
    parser.add_argument("--check-sources", action="store_true", help="check repository sources only; no build")
    args = parser.parse_args()
    if args.check_sources:
        if args.bundle or args.neptune_close or args.start_gate or args.rebuilt_tpm:
            parser.error("--check-sources takes no build options")
    elif args.rebuilt_tpm is not None:
        if args.bundle or not args.neptune_close or not args.start_gate:
            parser.error("--rebuilt-tpm requires --neptune-close and --start-gate, without a bundle")
    elif not args.bundle or not args.neptune_close:
        parser.error("bundle and --neptune-close are required for a build")
    try:
        inputs = sources()
        if args.check_sources:
            print(f"portable CWNC sources OK: {len(inputs[3])} pinned inputs")
        else:
            os.umask(0o077)
            build(inputs, args.bundle, args.neptune_close, args.start_gate, args.rebuilt_tpm)
    except (OSError, ValueError, ImportError, subprocess.SubprocessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
