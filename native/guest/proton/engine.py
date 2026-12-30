"""Local builds of the game viewer and its private VZ/Venus host (macOS 27)."""

import hashlib
import os
from pathlib import Path
import shutil
import stat
import subprocess

HERE = Path(__file__).resolve().parent
NATIVE = HERE.parent.parent
GRAPHICS = NATIVE / "graphics"
VENUS = GRAPHICS / "venus"
HOST = VENUS / "darwin"
TRIPLE = "arm64-apple-macos27.0"
# virglrenderer 50282235, including its configured public version header.
HEADERS = {
    "virglrenderer.h": "0b39479c6dbad50d0b94adbd681e124d3c1a77cb0560309ed493241644730cf8",
    "venus_hw.h": "7bc1a8195294d681f4081719e7c4dfea396765e82b5583a2471fad9705aab64e",
    "virgl-version.h": "bea8c6c3b5f6509840d7365bfd0a6bb1d9671118e38da04464a419372faa97fb"
}
AETHER = {
    "aethc-core": "330d55e3637e857ea9b99d80729e8b93e3e13cd3533d1f96012cad7388d5cdea",
    "llvm/bin/opt": "9eac7609677e6b527451030e744082c079d870def358f788c6703b8cb68d3572",
    "llvm/bin/clang": "873f2260e1cfab1b37658349182444b4ffe6e96801dacae7379202c087f5e5ae",
}


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def signed(path, entitlements=None):
    options = ["--entitlements", entitlements] if entitlements else []
    subprocess.run(["/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none",
                    *options, path], check=True, timeout=45)
    subprocess.run(["/usr/bin/codesign", "--verify", "--strict", path], check=True, timeout=30)
    path.chmod(0o500)


def build_bridge(work, cache, env, rustc, features):
    target = "aarch64-unknown-linux-musl"
    manifest = NATIVE.parent / "graphics/wayland-lite/Cargo.toml"
    executable = work / "cocoa-way-bridge"
    linux = dict(env, CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="rust-lld",
                 CARGO_PROFILE_RELEASE_STRIP="symbols", CARGO_PROFILE_RELEASE_CODEGEN_UNITS="1")
    linux.pop("MACOSX_DEPLOYMENT_TARGET", None)
    if rustc is not None:
        if not rustc.is_absolute() or not rustc.is_file():
            raise ValueError("expected absolute guest Rust compiler path")
        linux["RUSTC"] = str(rustc)
    subprocess.run(["cargo", "build", "--locked", "--release", "--manifest-path", manifest,
                    "--bin", executable.name, "--features", features,
                    "--target-dir", cache, "--target", target, "-j", "3"],
                   cwd=work, env=linux, timeout=1800, check=True)
    shutil.copyfile(cache / target / "release" / executable.name, executable)
    check_guest(executable)
    return executable


def check_guest(executable):
    with executable.open("rb") as f:
        head = f.read(20)
    if not head.startswith(b"\x7fELF\x02\x01") or head[18:] != b"\xb7\0":
        raise ValueError("expected a little-endian AArch64 Linux executable")
    executable.chmod(0o400)


def build_pad(work, env, compiler, rustc):
    # Feed the identical CWP1 decoder to the host and the guest. Neither
    # a pre-installed guest SDK nor a macOS archive belongs in this ELF.
    def run(*args):
        subprocess.run(args, cwd=work, env=env, check=True, timeout=120)

    if compiler:
        shutil.copyfile(GRAPHICS / "core/gamepad.aeth", work / "gamepad.aeth")
        local = dict(env, PATH=str(compiler / "llvm/bin") + ":/usr/bin:/bin", LC_ALL="C", HOME=str(work))
        subprocess.run([compiler / "aethc-core", "--target", "aarch64-unknown-linux-gnu",
                        "--backend", "llvm", "--emit-obj", "-O3", "gamepad.aeth", "-o", "control.o"],
                       cwd=work, env=local, check=True, timeout=120)
    else:
        run("/usr/bin/xcrun", "clang", "-target", "aarch64-unknown-linux-gnu",
            "-std=c17", "-ffreestanding", "-O3", "-c", GRAPHICS / "input/codec.c", "-o", "control.o")
    rustc = rustc or Path(shutil.which("rustc") or "rustc")
    shutil.copyfile(GRAPHICS / "input/gamepad.rs", work / "gamepad.rs")
    run(rustc, "--edition=2024", "--target", "aarch64-unknown-linux-musl", "-Dwarnings",
        "-Clinker=rust-lld", "-Clinker-flavor=ld.lld", "-Copt-level=s", "-Cstrip=symbols",
        "-Cpanic=abort", "-Clink-arg=control.o",
        "--remap-path-prefix", str(rustc.parent.parent) + "=/rust", "gamepad.rs", "-o", "cw-pad")
    pad = work / "cw-pad"
    check_guest(pad)
    return pad


def build(work, cache, headers, compiler, components, rustc, *, shared_frames=False):
    """Never run the built host or viewer. The launcher binds both final hashes."""
    for name, expected in HEADERS.items():
        source = headers / name
        st = source.lstat()
        if not stat.S_ISREG(st.st_mode) or not 0 < st.st_size <= 1 << 20:
            raise ValueError("invalid renderer header: " + name)
        data = source.read_bytes()
        if hashlib.sha256(data).hexdigest() != expected:
            raise ValueError("wrong renderer header: " + name)
        (work / name).write_bytes(data)

    env = os.environ.copy()
    env.update(TMPDIR=str(work), MACOSX_DEPLOYMENT_TARGET="27.0")
    env.pop("COCOA_WAY_AETHC_CORE", None)
    if compiler:
        for name, expected in AETHER.items():
            if digest(compiler / name) != expected:
                raise ValueError("expected AetherLang 0.4.1: " + name)
        env["COCOA_WAY_AETHC_CORE"] = str(compiler / "aethc-core")

    def run(*cmd, timeout=240):
        subprocess.run(cmd, cwd=work, env=env, timeout=timeout, check=True)

    lib = work / "libvirglrenderer.1.dylib"
    pins = components.pins["assets"]
    components.stage(lib, pins["runtime/" + lib.name], 0o500)
    provider = pins["runtime/provider/libvulkan.dylib"][1]
    cc = ["/usr/bin/xcrun", "clang", "-target", TRIPLE, "-Wall", "-Wextra", "-Werror",
          "-std=c17", "-D_DARWIN_C_SOURCE", "-I", work]
    features = "game-slot" if shared_frames else "game-session"
    run(*cc, "-pedantic", "-O1", "-Dg2_renderer_open=g2_vee_renderer_open",
        *(["-DCW_GAME_SLOT=1"] if shared_frames else []),
        "-c", HOST / "Shim24.c", "-o", "shim.o")
    for name in ("parent", "VeeMoltenVK"):
        run(*cc, "-O2", "-Wno-deprecated-declarations", f'-DG2_VEE_MVK_SHA256="{provider}"',
            "-c", HOST / (name + ".c"), "-o", name + ".o")
    for name in ("stream", "output"):
        run(*cc, "-O2", f"-DCW_PCM_AETHER={int(bool(compiler))}", "-c",
            GRAPHICS / "audio" / (name + ".c"), "-o", name + ".o")
    objects = ["shim.o", "parent.o", "VeeMoltenVK.o", "stream.o", "output.o", "dispatch.o"]
    if not compiler:
        run(*cc, "-O3", "-c", VENUS / "dispatch.c", "-o", "dispatch.o")
    else:
        objects.append("pcm.o")
        for src in (VENUS / "dispatch.aeth", GRAPHICS / "core/pcm.aeth"):
            ir = work / (src.stem + ".ll")
            # Bind the versionless 0.4.1 IR to this deployment target, then
            # optimise only once. The regular viewer uses Cargo's kernel build.
            run(compiler / "aethc-core", "--backend", "llvm", "--emit-llvm", "-O0",
                src, "-o", ir)
            if [s for s in ir.read_bytes().splitlines() if s.startswith(b"target triple")] != [
                b'target triple = "arm64-apple-macosx"'
            ]:
                raise ValueError("unexpected Aether IR target")
            run(compiler / "llvm/bin/opt", "-mtriple=arm64-apple-macosx27.0.0", "-passes=verify",
                "-S", ir, "-o", "darwin.ll")
            run(compiler / "llvm/bin/clang", "--no-default-config", "-mmacosx-version-min=27.0",
                "-Werror=override-module", "-O3", "-x", "ir", "darwin.ll", "-c",
                "-o", src.stem + ".o")

    viewer = work / "cocoa-way-viewer"
    manifest = NATIVE.parent / "graphics/surface-metal/Cargo.toml"
    run("cargo", "build", "--manifest-path", manifest, "--bin", viewer.name,
        "--release", "--locked", "--features", features, "--target-dir", cache,
        "--target", "aarch64-apple-darwin", "-j", "3", timeout=1800)
    # Cargo's executable may be hardlinked to a cache entry. Never sign it in place.
    shutil.copyfile(cache / "aarch64-apple-darwin/release" / viewer.name, viewer)
    viewer.chmod(0o700)
    run("/usr/bin/xcrun", "strip", "-S", viewer)
    signed(viewer)
    if viewer.stat().st_size > 32 << 20:
        raise ValueError("oversized viewer")
    pin = work / "AppWindowPin.swift"
    pin.write_text("enum AppWindowPin { static let viewer: [UInt8] = "
                   + str(list(bytes.fromhex(digest(viewer)))) + " }\n", encoding="ascii")
    host = work / "g2-host"
    surface = [NATIVE / "guest" / (name + ".swift") for name in
               ("GuestChannel", "SurfaceHost", "SurfacePorts", "SurfaceOffer")]
    swift = sorted(HOST.glob("*.swift")) + sorted(VENUS.glob("*.swift"))
    run("/usr/bin/xcrun", "swiftc", "-whole-module-optimization", "-num-threads", "1",
        "-O", "-warnings-as-errors", "-swift-version", "5", "-target", TRIPLE,
        "-module-cache-path", cache / "swift", "-D", "CW_GAME_SESSION", "-D", "SURFACE_KIT",
        *(["-D", "CW_AETHER"] if compiler else []),
        *(["-D", "CW_GAME_SLOT", "-Xcc", "-DCW_GAME_SLOT=1"] if shared_frames else []),
        "-import-objc-header", HOST / "Host.h", "-Xcc", "-I" + str(GRAPHICS),
        "-Xcc", "-I" + str(VENUS), "-framework", "AudioToolbox",
        *swift, *surface, pin, *objects, lib,
        "-Xlinker", "-rpath", "-Xlinker", "@executable_path", "-o", host)
    run("/usr/bin/xcrun", "strip", "-S", host)
    signed(host, NATIVE / "machines/entitlements.plist")
    bridge = build_bridge(work, cache, env, rustc, features)
    pad = build_pad(work, env, compiler, rustc)
    return {p.name: [p.stat().st_size, digest(p)] for p in (host, viewer, bridge, pad)}
