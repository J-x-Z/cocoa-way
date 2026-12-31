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
HOST_TARGET = "aarch64-apple-darwin"
GUEST_TARGET = "aarch64-unknown-linux-musl"
VIEWER = NATIVE.parent / "graphics/surface-metal/Cargo.toml"
BRIDGE = NATIVE.parent / "graphics/wayland-lite/Cargo.toml"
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


def cargo_environment(offline=False):
    env = os.environ.copy()
    if offline or env.get("CARGO_NET_OFFLINE", "").lower() == "true":
        env.update(CARGO_NET_OFFLINE="true", RUSTUP_AUTO_INSTALL="0")
    return env


def check_target(work, env, target):
    # rustc can print a target directory even when rust-std is absent.
    try:
        directory = subprocess.check_output(
            [env.get("RUSTC", "rustc"), "--print", "target-libdir", "--target", target],
            cwd=work, env=env, text=True, timeout=30).strip()
        if directory and any(Path(directory).glob("libstd-*.rlib")):
            return
    except (OSError, subprocess.SubprocessError):
        pass
    option = " (or select it with --guest-rustc)" if target == GUEST_TARGET else ""
    raise ValueError(f"offline build needs a local Rust toolchain with rust-std for {target}{option}")


def check_sources(cwd, env, manifest, *selection):
    # Check only the selected build graph, not test or unrelated target dependencies.
    probe = dict(env, CARGO_TARGET_DIR=str(Path(env["TMPDIR"]) / "cargo-probe"))
    try:
        subprocess.run(["cargo", "tree", "--locked", "--offline", "--edges", "normal,build",
                        "--manifest-path", manifest, *selection], cwd=cwd, env=probe,
                       stdout=subprocess.DEVNULL, check=True, timeout=120)
    except (OSError, subprocess.SubprocessError) as exc:
        raise ValueError(f"offline dependency check failed for {manifest.relative_to(NATIVE.parent)}; "
                         "check Cargo, Cargo.lock and cached or vendored sources (not --engine-cache)") from exc


def guest_environment(env, rustc):
    linux = dict(env, CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="rust-lld",
                 CARGO_PROFILE_RELEASE_STRIP="symbols", CARGO_PROFILE_RELEASE_CODEGEN_UNITS="1")
    linux.pop("MACOSX_DEPLOYMENT_TARGET", None)
    if rustc is not None:
        if not rustc.is_absolute() or not rustc.is_file():
            raise ValueError("expected absolute guest Rust compiler path")
        linux["RUSTC"] = str(rustc)
    return linux


def cargo_build(work, cache, env, manifest, name, selection):
    offline = ["--offline"] if env.get("CARGO_NET_OFFLINE") == "true" else []
    subprocess.run(["cargo", "build", "--locked", *offline, "--release", "--manifest-path", manifest,
                    "--bin", name, *selection, "--target-dir", cache, "-j", "3"],
                   cwd=work, env=env, timeout=1800, check=True)


def build_bridge(work, cache, linux, selection):
    executable = work / "cocoa-way-bridge"
    cargo_build(work, cache, linux, BRIDGE, executable.name, selection)
    shutil.copyfile(cache / GUEST_TARGET / "release" / executable.name, executable)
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
    command = env.get("RUSTC", "rustc") if env.get("CARGO_NET_OFFLINE") == "true" else "rustc"
    rustc = rustc or Path(shutil.which(command) or command)
    shutil.copyfile(GRAPHICS / "input/gamepad.rs", work / "gamepad.rs")
    run(rustc, "--edition=2024", "--target", GUEST_TARGET, "-Dwarnings",
        "-Clinker=rust-lld", "-Clinker-flavor=ld.lld", "-Copt-level=s", "-Cstrip=symbols",
        "-Cpanic=abort", "-Clink-arg=control.o",
        "--remap-path-prefix", str(rustc.parent.parent) + "=/rust", "gamepad.rs", "-o", "cw-pad")
    pad = work / "cw-pad"
    check_guest(pad)
    return pad


def build(work, cache, headers, compiler, components, rustc, *, shared_frames=False,
          linear_frames=False, offline=False, preview=False, fence_wake=False,
          lease_layers=False):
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

    env = cargo_environment(offline)
    env.update(TMPDIR=str(work), MACOSX_DEPLOYMENT_TARGET="27.0")
    env.pop("COCOA_WAY_AETHC_CORE", None)
    if compiler:
        for name, expected in AETHER.items():
            if digest(compiler / name) != expected:
                raise ValueError("expected AetherLang 0.4.1: " + name)
        if lease_layers and digest(compiler / "llvm/bin/llvm-ar") != (
                "10b3d606d68cbc7295da509eaad2bf3f5c07200d8fef1d87720e1ceb3ef8d508"):
            raise ValueError("expected the AetherLang 0.4.1 guest archiver")
        env["COCOA_WAY_AETHC_CORE"] = str(compiler / "aethc-core")

    def run(*cmd, timeout=240):
        subprocess.run(cmd, cwd=work, env=env, timeout=timeout, check=True)

    features = "game-slot" if shared_frames else "game-session"
    if linear_frames and not shared_frames:
        raise ValueError("linear frames need the shared-frame transport")
    host_args = ["--features", "linear-game" if linear_frames else features, "--target", HOST_TARGET]
    if lease_layers and not shared_frames:
        raise ValueError("layer leases need the shared-frame transport")
    guest_args = ["--features", "layer-lease" if lease_layers else features, "--target", GUEST_TARGET]
    linux = guest_environment(env, rustc)
    if env.get("CARGO_NET_OFFLINE") == "true":
        check_target(work, linux, GUEST_TARGET)
        check_target(work, env, HOST_TARGET)
        check_sources(work, linux, BRIDGE, *guest_args)
        check_sources(work, env, VIEWER, *host_args)
        if preview:
            root = NATIVE.parent
            check_sources(root, dict(cargo_environment(offline), TMPDIR=str(work)), root / "Cargo.toml")

    lib = work / "libvirglrenderer.1.dylib"
    pins = components.pins["assets"]
    if fence_wake:
        # Opt-in only: pin the implementation as well as the public headers.
        # This same assets map seals both the linker input and the runtime.
        from renderer.build import WAKE_RENDERER
        pins["runtime/" + lib.name] = WAKE_RENDERER
    components.stage(lib, pins["runtime/" + lib.name], 0o500)
    provider = pins["runtime/provider/libvulkan.dylib"][1]
    cc = ["/usr/bin/xcrun", "clang", "-target", TRIPLE, "-Wall", "-Wextra", "-Werror",
          "-std=c17", "-D_DARWIN_C_SOURCE", "-I", work]
    run(*cc, "-pedantic", "-O1", "-Dg2_renderer_open=g2_vee_renderer_open",
        *(["-DCW_GAME_SLOT=1"] if shared_frames else []),
        *(["-DCW_VENUS_WAKE=1"] if fence_wake else []),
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
    cargo_build(work, cache, env, VIEWER, viewer.name, host_args)
    # Cargo's executable may be hardlinked to a cache entry. Never sign it in place.
    shutil.copyfile(cache / HOST_TARGET / "release" / viewer.name, viewer)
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
    bridge = build_bridge(work, cache, linux, guest_args)
    pad = build_pad(work, env, compiler, rustc)
    return {p.name: [p.stat().st_size, digest(p)] for p in (host, viewer, bridge, pad)}
