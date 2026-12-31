"""Offline arm64 host-only BridgeVM link experiment.

python3 -I -B -S prepare.py --build
python3 -I -B -S prepare.py --check /absolute/path/bridge.json --sha256 DIGEST

The second command never builds or runs binaries. Pass its cargo_args and
build_env only to an opt-in build with a separate target-dir. renderer_env
is for a later launcher, not the build; it does not enable or launch a VM.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import runpy
import shlex
import shutil
import signal
import subprocess as sp
import sys
import tarfile
import tempfile
import time
import tomllib

HERE = Path(__file__).resolve().parent

sys.path.insert(0, str(HERE.parents[2] / "tests/hvf/windows"))
import lab_paths
from lab_paths import ROOT, TARGET

REFERENCE = TARGET / "references/bridgevm"
REV = "e505c35acb14c782d678617199ea2156289d93dd"
LAB = TARGET / "neptune-lab"
INDEX = "index.crates.io-1949cf8c6b5b557f"
DXMT = LAB / "dxmt-build/src/dxmt-native/libdxmt-native.dylib"
ICD = Path("share/vulkan/icd.d/MoltenVK_icd.json")


def inputs():
    MVK = lab_paths.brew() / "Cellar/molten-vk/1.4.2"
    return {
        LAB / "virgl.tar.gz": "9019a8461f12c0e2c6d33d83e16cc47da759ea66175bb1e01232e84044b42231",
        LAB / "dxn.tar.gz": "628bc8bf1a3d6ccf50c629788ecc9c64ff1e77271f54e285f5fd3c47f81369e4",
        DXMT: "1bb7c279a8017bf760e31d7a926b8f9de84ea166daccaae11dd3e033fabbce38",
        MVK / "lib/libMoltenVK.dylib": "e21bceade8d0638bb2bc041f3166fbd54da19fa0958d8bbaff584afd7958d542",
        MVK / "etc/vulkan/icd.d/MoltenVK_icd.json": "b514f51690582fb783383154b7a33c7816cc47e98ee1a1f652dccd3e996f0bf1",
    }


def registry():
    home = lab_paths.installation("CARGO_HOME")
    path = home / "registry"
    if not path.is_dir() or path.resolve() != path:
        raise ValueError("missing local registry under CARGO_HOME")
    return path


OPTIONS = ["-Dplatforms=", "-Dvtest=false", "-Dvenus=true", "-Dneptune=true",
           "-Dcheck-gl-errors=false", "-Drender-server-mode=process",
           "-Drender-server-worker=process", "-Dvulkan-dload=true"]
LIMIT = 3 * 1024**3
HELPER = "hvf_gic_boot_probe"
PROBE = "cw_host_probe"
RUNTIME = ("lib/libvirglrenderer.1.dylib", "libexec/virgl_render_server",
           "lib/libdxmt-native.dylib", "lib/libMoltenVK.dylib", str(ICD))


def digest(file):
    with file.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def check(file, expected):
    if digest(file) != expected:
        raise ValueError(f"SHA256 mismatch: {file}")


def unpack(archive, dst):
    with tarfile.open(archive) as tar:
        files = []
        for member in tar:
            if not member.isfile():
                continue
            parts = Path(member.name).parts
            if len(parts) < 2 or ".." in parts or member.name.startswith("/"):
                raise ValueError("bad source archive path")
            member.name = "/".join(parts[1:])
            member.mode = 0o644
            files.append(member)
        if sum(f.size for f in files) > 64 * 1024**2:
            raise ValueError("source budget exceeded")
        tar.extractall(dst, members=files, filter="data")


def new_root():
    lab_paths.external_volume()
    if (os.uname().machine != "arm64" or HERE != ROOT / "experiments/windows-graphics/bridge"
            or TARGET != lab_paths.TARGET or shutil.disk_usage(TARGET).free < LIMIT):
        raise SystemExit("Requires the external macOS arm64 workspace and 3 GiB free")
    lab_paths.reference(REFERENCE, REV)
    lab_paths.xcode()
    registry()
    for file, pin in inputs().items():
        if file.is_relative_to(TARGET):
            lab_paths.owned(file, TARGET.stat().st_dev, directory=False)
        check(file, pin)
    os.umask(0o077)
    out = Path(tempfile.mkdtemp(dir=TARGET, prefix="venus-local-"))
    print(out, flush=True)
    for sub in ("home", "tmp", "modules", "cache", "cargo", "prefix", "logs"):
        (out / sub).mkdir()
    return out


def size(out):
    return int(sp.check_output(["/usr/bin/du", "-sk", out]).split()[0]) * 1024


def run(out, label, *args, cwd=None, seconds=300, **env):
    # Do not inherit DYLD_*, renderer overrides, Cargo config or build caches.
    BIN, SDK = lab_paths.xcode()
    child = dict(PATH=f"{BIN}:{Path(sys.executable).parent}:{lab_paths.brew()}/bin:/usr/bin:/bin:/usr/sbin:/sbin",
                 HOME=out/"home", CFFIXED_USER_HOME=out/"home", TMPDIR=f"{out}/tmp/",
                 XDG_CACHE_HOME=out/"cache", CLANG_MODULE_CACHE_PATH=out/"modules",
                 PYTHONNOUSERSITE="1", PYTHONDONTWRITEBYTECODE="1",
                 CC=BIN/"clang", CXX=BIN/"clang++", OBJC=BIN/"clang",
                 SDKROOT=SDK, MACOSX_DEPLOYMENT_TARGET="15.0", XCRUN_NO_CACHE="1",
                 MAKEFLAGS="-j2", CMAKE_BUILD_PARALLEL_LEVEL="2", CARGO_BUILD_JOBS="2",
                 CARGO_HOME=out/"cargo", CARGO_NET_OFFLINE="true", CARGO_INCREMENTAL="0",
                 GIT_CONFIG_NOSYSTEM="1", GIT_OPTIONAL_LOCKS="0", GIT_CEILING_DIRECTORIES=out,
                 CCACHE_DISABLE="1", SCCACHE_DISABLE="1", **env)
    log = out / "logs" / (label + ".log")
    print(label, flush=True)
    deadline = time.monotonic() + seconds
    with log.open("wb") as f, sp.Popen(
        [*lab_paths.sandbox(out), *args], cwd=cwd or out, env=child,
        stdin=sp.DEVNULL, stdout=f, stderr=sp.STDOUT, start_new_session=True
    ) as proc:
        try:
            while proc.poll() is None:
                try:
                    proc.wait(timeout=5)
                except sp.TimeoutExpired:
                    if time.monotonic() > deadline or size(out) > LIMIT - 256 * 1024**2:
                        raise RuntimeError(f"time or storage guard: {label}")
        finally:
            if proc.poll() is None:
                os.killpg(proc.pid, signal.SIGKILL)
    if proc.returncode:
        raise RuntimeError(f"{label} failed ({proc.returncode}): {log}")
    return log


def pin_mvk(src):
    # This pin tries bare libvulkan names before bare libMoltenVK. An ICD
    # manifest alone does not load a dylib. Resolve ONLY the prefix copy, from
    # libexec/virgl_render_server or lib/libvirglrenderer.1.dylib.
    loader = src / "src/venus/vkr_library.c"
    text = loader.read_text()
    start = text.index('   lib->handle = dlopen("libvulkan.dylib"')
    end = text.index("#else", start)
    if text[start:end].count("dlopen(") != 3:
        raise ValueError("unexpected Darwin Vulkan loader")
    loader.write_text(text[:start] + '   lib->handle = dlopen("@loader_path/../lib/libMoltenVK.dylib", RTLD_NOW | RTLD_LOCAL);\n' + text[end:])


def renderer(out):
    prefix_dir = lab_paths.brew()
    _, SDK = lab_paths.xcode()
    src, build, prefix = out / "virgl", out / "build", out / "prefix"
    unpack(LAB / "virgl.tar.gz", src)
    unpack(LAB / "dxn.tar.gz", src / "subprojects/directx-native")
    pin_mvk(src)
    yaml = lab_paths.installation("CW_PYYAML_DIR")
    lab_paths.installed(yaml, "__init__.py")
    if any(item.is_symlink() for item in yaml.rglob("*")):
        raise ValueError("unexpected link in PyYAML package")
    shutil.copytree(yaml, out / "python/yaml", ignore=shutil.ignore_patterns("__pycache__"))
    mode = "libepoxy"
    if not (prefix_dir / "lib/pkgconfig/epoxy.pc").exists():
        GL_XML = registry() / "src" / INDEX / "khronos_api-3.1.0/api/xml/gl.xml"
        check(GL_XML, "7dae830ddacefd2af92aef2b438ff89f90fb5496f596dec8282b212eb4fc51e3")
        runpy.run_path(str(HERE / "apple_gl.py"))["configure"](src, GL_XML, SDK)
        mode = "apple-gl-local"
    inc = "-I" + shlex.quote(str(prefix_dir / "opt/vulkan-headers/include"))
    run(out, "setup", "meson", "setup", build, src, "--prefix", prefix, "--buildtype=release",
        "--wrap-mode=nodownload", *OPTIONS, CPPFLAGS=inc, OBJCFLAGS=inc,
        LDFLAGS="-Wl,-headerpad_max_install_names", PYTHONPATH=out/"python")
    run(out, "renderer", "ninja", "-C", build, "-j2", PYTHONPATH=out/"python")
    install(out)
    return mode


def sign(out, binary):
    if not binary.resolve().is_relative_to(out) or binary.is_symlink():
        raise ValueError("refusing to sign a non-local file")
    run(out, "sign-" + binary.name, "codesign", "-f", "-s", "-", "--timestamp=none", binary)
    run(out, "verify-" + binary.name, "codesign", "--verify", "--strict", binary)


def install(out):
    MVK = lab_paths.brew() / "Cellar/molten-vk/1.4.2"
    prefix = out / "prefix"
    run(out, "install", "meson", "install", "--no-rebuild", "-C", out / "build")
    for file in (DXMT, MVK / "lib/libMoltenVK.dylib"):
        shutil.copyfile(file, prefix / "lib" / file.name)
    (prefix / ICD).parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(MVK / "etc/vulkan/icd.d/MoltenVK_icd.json", prefix / ICD)
    mvk = prefix / "lib/libMoltenVK.dylib"
    run(out, "mvk-id", "install_name_tool", "-id", "@rpath/libMoltenVK.dylib", mvk)
    lib = prefix / "lib/libvirglrenderer.1.dylib"
    run(out, "renderer-id", "install_name_tool", "-id", "@rpath/" + lib.name, lib)
    for exe in [lib, prefix / "libexec/virgl_render_server",
                prefix / "lib" / DXMT.name, mvk]:
        sign(out, exe)


def cargo_cache(out, lock):
    # Copy just the sparse records and compressed crates, not the global registry.
    REG = registry()
    dst = out / "cargo/registry"
    index = Path("index") / INDEX
    (dst / index).mkdir(parents=True)
    shutil.copyfile(REG/index/"config.json", dst/index/"config.json")
    cache = Path("cache") / INDEX
    (dst / cache).mkdir(parents=True)
    for pkg in tomllib.loads(lock.read_text())["package"]:
        if "source" not in pkg:
            continue
        name = pkg["name"]
        shard = (str(len(name)) if len(name) < 3 else
                 f"3/{name[0]}" if len(name) == 3 else f"{name[:2]}/{name[2:4]}")
        item = index / ".cache" / shard / name
        (dst/item).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(REG/item, dst/item)
        archive = cache / f"{name}-{pkg['version']}.crate"
        if (REG/archive).is_file():  # CLI-only crates need not be installed.
            check(REG/archive, pkg["checksum"])
            shutil.copyfile(REG/archive, dst/archive)


def cargo_args():
    return ["--features", "venus"]


def source(out):
    archive = out / "bridgevm.tar"
    run(out, "archive", "git", "archive", "-o", archive, REV, cwd=REFERENCE)
    src = out / "bridgevm"
    src.mkdir()
    run(out, "extract", "tar", "-xf", archive, "-C", src)
    archive.unlink()
    cargo_cache(out, src / "Cargo.lock")


def build(out, example):
    src = out / "bridgevm"
    run(out, "build-" + example, "cargo", "build", "--locked", "--offline", "--release",
        "-j2", "-p", "bridgevm-hvf", *cargo_args(), "--example", example,
        "--target-dir", out/"rust", cwd=src, seconds=900, BRIDGEVM_VENUS_PREFIX=out/"prefix",
        RUSTFLAGS=f"--remap-path-prefix={src}=/cocoa-way/bridgevm")
    exe = out / "rust/release/examples" / example
    sign(out, exe)
    linked = run(out, "link-" + example, "otool", "-L", exe).read_text()
    paths = run(out, "paths-" + example, "otool", "-l", exe).read_text()
    if "@rpath/libvirglrenderer.1.dylib " not in linked or f"path {out}/prefix/lib " not in paths:
        raise ValueError("unexpected renderer link or rpath")
    return exe


def runtime_env(prefix):
    dxmt = str(prefix / "lib" / DXMT.name)
    return {
        "RENDER_SERVER_EXEC_PATH": str(prefix / "libexec/virgl_render_server"),
        "VK_ICD_FILENAMES": str(prefix / ICD),
        "NPT_BACKEND": "dxmt", "NPT_D3D11_LIBRARY_PATH": dxmt,
        "NPT_DXGI_LIBRARY_PATH": dxmt, "DXMT_LOG_PATH": "none", "DXMT_SHADER_CACHE": "0",
    }


def libraries(out):
    BIN, _ = lab_paths.xcode()
    # Match the headers/config of this exact Meson archive, without inheriting
    # its output paths, dependency files or any command strings.
    build, prefix = out / "build", out / "prefix"
    db = json.loads((build / "compile_commands.json").read_text())
    command = next(row["command"] for row in db if row["file"].endswith("/npt_library.c"))
    cflags = [arg for arg in shlex.split(command) if arg.startswith(("-I", "-D"))]
    exe = prefix / "libexec/cw_library_probe"
    run(out, "link-libraries", BIN/"clang", *cflags, "-imacros", build/"config.h",
        "-std=gnu11", HERE/"libraries.m", "src/libvirgl.a", "src/gallium/libgallium.a",
        "src/mesa/libmesa.a", "-framework", "Foundation", "-framework", "Metal",
        "-framework", "OpenGL", "-o", exe, cwd=build)
    sign(out, exe)
    env = runtime_env(prefix)
    run(out, "dxmt", exe, seconds=20, **env)
    run(out, "mvk", exe, prefix/"lib/libMoltenVK.dylib", seconds=15, **env)


def evidence(out):
    log = (out/"logs/host.log").read_text()
    dxmt = (out/"logs/dxmt.log").read_text()
    mvk = (out/"logs/mvk.log").read_text()
    path = out / "prefix/lib" / DXMT.name
    required = (f"loaded D3D11 library: {path}", f"loaded DXGI library: {path}",
                "backend library: directx-native ABI 1", "created Neptune context 7 (cw-local-npt)")
    # The threaded backend can retire a refused fence as a recovery mechanism.
    if (not all(token in log for token in required) or
            any(token in log for token in ("rejecting unbound fence", "context_create_fence ctx=",
                                           "submit_fence(", "retrying without Neptune"))):
        raise ValueError("missing process worker or rejected CPU fence")
    if ("dxmt abi=1 hr=0x00000000 level=0xb000 device=1 immediate=1" not in dxmt or
            "mvk private=1 instance_proc=1" not in mvk):
        raise ValueError("missing D3D11 or private MoltenVK probe")
    row, = (line[10:] for line in log.splitlines() if line.startswith("CW_BRIDGE "))
    return json.loads(row)


def artifacts(prefix):
    link = prefix / "lib/libvirglrenderer.dylib"
    if not link.is_symlink() or str(link.readlink()) != "libvirglrenderer.1.dylib":
        raise ValueError("unexpected linker alias")
    files = {}
    for name in RUNTIME:
        path = prefix / name
        if path.resolve() != path or not path.is_file():
            raise ValueError(f"missing or redirected runtime artifact: {name}")
        files[name] = digest(path)
    return files


def interface(prefix):
    return {"cargo_args": cargo_args(), "build_env": {"BRIDGEVM_VENUS_PREFIX": str(prefix)},
            "renderer_env": runtime_env(prefix)}


def checked_interface(receipt, sha256):
    receipt = Path(receipt).absolute()
    out = receipt.parent
    if (receipt.name != "bridge.json" or receipt.resolve() != receipt or out.parent != TARGET
            or not out.name.startswith("venus-local-")):
        raise ValueError("not an isolated external receipt")
    raw = receipt.read_bytes()
    if hashlib.sha256(raw).hexdigest() != sha256:
        raise ValueError("receipt pin mismatch")
    record = json.loads(raw)
    prefix = out / "prefix"
    if (record["schema"] != "cw-venus-host-v1" or record["revision"] != REV or
            record["interface"] != interface(prefix) or record["runtime_sha256"] != artifacts(prefix)):
        raise ValueError("runtime does not match pinned interface")
    return interface(prefix)


def finish(out, mode):
    prefix = out / "prefix"
    libraries(out)
    source(out)
    helper = build(out, HELPER)  # Link and inspect only. Never execute this example.
    shutil.copyfile(HERE/"host_probe.rs", out/f"bridgevm/crates/bridgevm-hvf/examples/{PROBE}.rs")
    probe = build(out, PROBE)
    run(out, "host", probe, seconds=20, **runtime_env(prefix))
    record = {
        "schema": "cw-venus-host-v1", "revision": REV, "gl": mode, "meson": OPTIONS,
        "virgl_revision": "dd0652b13e589c4c124ea79123a3adcd85173f4f",
        "mvk": "local 1.4.2, @loader_path/../lib, no Vulkan instance",
        "dxmt": "directx-native ABI 1, hardware D3D11 feature level 11_0",
        "host_probe": evidence(out), "interface": interface(prefix),
        "inputs": {str(k): v for k, v in inputs().items()},
        "runtime_sha256": artifacts(prefix),
        "experiment_sha256": {p.name: digest(p) for p in
                              (helper, probe, prefix/"libexec/cw_library_probe", HERE/"prepare.py",
                               HERE/"apple_gl.py", HERE/"host_probe.rs", HERE/"libraries.m")},
        "not_tested": ["VM", "guest driver", "BAR2", "GPU event fences", "present", "performance"],
    }
    if size(out) > LIMIT - 65536:
        raise ValueError("budget exceeded")
    receipt = out / "bridge.json"
    with receipt.open("x") as f:
        json.dump(record, f, sort_keys=True, indent=2)
        f.write("\n")
    pin = digest(receipt)
    checked_interface(receipt, pin)
    print(receipt, pin)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_mutually_exclusive_group(required=True)
    actions.add_argument("--build", action="store_true")
    actions.add_argument("--check", type=Path, metavar="RECEIPT")
    parser.add_argument("--sha256")
    args = parser.parse_args()
    if bool(args.check) != bool(args.sha256):
        parser.error("--sha256 is required only with --check")
    if args.check:
        lab_paths.external_volume()
        lab_paths.owned(args.check.absolute(), TARGET.stat().st_dev, directory=False)
        print(json.dumps(checked_interface(args.check, args.sha256), sort_keys=True))
    else:
        out = new_root()
        finish(out, renderer(out))


if __name__ == "__main__":
    main()
