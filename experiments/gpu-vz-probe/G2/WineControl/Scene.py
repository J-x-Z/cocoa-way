"""Coast D3D11: run only the verified x64 probe in an offline QA prefix."""
import argparse
import fcntl
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
from contextlib import chdir

sys.path.insert(0, str(Path(__file__).resolve().parent))
from Build import OUT, MVK, require, sha
from Run import BIN, VINTNER, private, wine

PE = "e2e8099d66b07087dda30c9ac6c5652b296eea202b643576c7ee6982ea8ceb2b"
DXMT = "476e59eccd974c3dc74510ea8a9d8d923684414ff1a67c3c76d919cc05eccbe3"
# Wine 11.23 + DXMT 0.81, git8e/vintner release SHA256 1878454926ff2c1a146e987cf31b2f1bdb6558d8253b99362f204d73e0512bf3.
PATCHED = {
    "wine/bin/wine": "be23a8f83a7730bcaf7e574b9140a3b2ee9dc4317321a31dbc839eadd9917d16",
    "wine/bin/wineserver": "386a5dfe3fa497233a013ab14c82c3a46a57b56f0492cbadc97404c4b86690b3",
    "wine/lib/wine/x86_64-unix/wine": "89deec0bb44cbd92d0231915d0948cd52a7f8112d993d27abd9d182f1b4086b1",
    "wine/lib/wine/x86_64-unix/winemac.so": "d20d81370b0479bc247531af3aec328f895784f8bbecf81dd8baca8d94186b7a",
    "wine/lib/wine/x86_64-unix/winemetal.so": "9a51301e798f7c62c3c9096858172709f5d838f7e4ad585f3a947e977395ba18",
    "wine/lib/wine/x86_64-unix/ntdll.so": "45c2f535a715201d41c7c75570b1be974bc6da46d26493dd06e49e668851836f",
    "wine/lib/wine/x86_64-windows/d3d11.dll": "f7a88e0c970063bc5919966e6831ae24a000242c0e4591a2770a07c69ae72dbe",
    "wine/lib/wine/x86_64-windows/dxgi.dll": "92ed6ac27f7c8de575aae0f947df63c7b006b8530ea6cec325f31711af5c21a2",
    "wine/lib/wine/x86_64-windows/winemetal.dll": "41b5e68aaed2b8625e096faefa6e10aa8a9461b31747232be9cfe968442dbb77",
}


def dxmt(directory):
    # DXMT ships Wine builtins. Wine searches its own tree before WINEDLLPATH;
    # replace only in a temporary APFS clone, never the installed runtime.
    archive = OUT / "dxmt-v0.81.tar.gz"
    sha(archive, DXMT)
    clone = directory / "dxmt-runtime"
    subprocess.run(["/bin/cp", "-cR", BIN.parent, clone], check=True, timeout=45)
    with tarfile.open(archive, "r:gz") as src:
        for name in ("x86_64-windows/d3d11.dll", "x86_64-windows/dxgi.dll",
                     "x86_64-windows/winemetal.dll", "x86_64-unix/winemetal.so"):
            entry = src.getmember("v0.81/" + name)
            require(entry.isreg() and 0 < entry.size < 80 << 20, "unexpected DXMT member")
            dest = clone / "lib/wine" / name
            require(dest.parent.resolve() == dest.parent and not dest.is_symlink(), "unexpected runtime path")
            staged = directory / Path(name).name
            with src.extractfile(entry) as reader, staged.open("xb") as out:
                shutil.copyfileobj(reader, out)
            staged.chmod(0o700 if dest.suffix == ".so" else 0o600)
            staged.replace(dest)
            if name.endswith("winemetal.dll"):
                shutil.copyfile(dest, staged)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    target = cli.add_mutually_exclusive_group(required=True)
    target.add_argument("--allow-window", action="store_true")
    target.add_argument("--offscreen", action="store_true")
    cli.add_argument("--exe", type=Path, required=True)
    cli.add_argument("--performance", action="store_true")
    cli.add_argument("--renderer", choices=("gl", "vulkan", "dxmt", "vintner"), default="dxmt")
    args = cli.parse_args()
    require(not (args.offscreen and args.performance), "offscreen runs are only for pixel validation")
    source = args.exe.resolve(strict=True)
    os.umask(0o077)
    require(OUT.resolve() == OUT and OUT.stat().st_dev != Path("/").stat().st_dev, "external workspace required")
    os.chdir(OUT)
    for directory in (OUT, OUT / "home", OUT / "tmp", OUT / "cache"):
        private(directory)
    require(source.is_file() and 0 < source.stat().st_size < 1 << 20, "bad scene file")
    sha(source, PE)
    if args.renderer == "vintner":
        private(VINTNER)
        for path, digest in PATCHED.items():
            require((VINTNER / path).resolve().is_relative_to(VINTNER), "unexpected Vintner link")
            sha(VINTNER / path, digest)
    else:
        sha(BIN / "wine", "bad3b6126b6612680e26302c0e0b7e56d6c7036eac9bf6313878bdd9039b003f")
        sha(BIN / "wineserver", "6da7d389c5a35687e580c4988e03f830a73786cf13aba6761e4791ab74aeea2e")
        sha(MVK, "aef00b13bcc808adf15b85bef9ae67393d92be7ed5dfe41cad16fa809e4a4c5f")
    frames, every = (1800, 0) if args.performance else (121, 60)
    stem = "coast-" + str(time.time_ns())
    with (OUT / ".scene.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        app = OUT / ("coast-" + PE[:16] + ".exe")
        if not app.exists():
            with app.open("xb") as out, source.open("rb") as exe:
                shutil.copyfileobj(exe, out)
        require(not app.is_symlink(), "unexpected scene link")
        sha(app, PE)
        print(OUT / stem, flush=True)
        with tempfile.TemporaryDirectory(dir=OUT, prefix="scene-") as directory, chdir(directory):
            shutil.copyfile(app, app.name)
            sha(app.name, PE)
            if args.renderer == "dxmt":
                dxmt(Path(directory))
            raw = wine(app.name, str(every), stem, windowed=True, renderer=args.renderer,
                       shaders=("--frames", str(frames), "--sync", "0", "--driver", "hardware",
                                "--offscreen", "1" if args.offscreen else "0", "--sample-every"))
    endpoint = "offscreen" if args.offscreen else "swapchain"
    success = (f"reason=complete draws={frames} samples=3 readback_bytes=6220800 present_calls=0"
               if args.offscreen else f"reason=complete attempted_present={frames} present_ok={frames}")
    require("create=hardware hr=0x00000000" in raw and "software=not_reported" in raw and
            "target=" + endpoint in raw and success in raw and
            raw.rstrip().endswith("exit=0"), "unverified D3D11 run")
    samples = re.findall(r"^pixel=(\d+) hash=([0-9a-f]{16}) nonuniform=(\d+)$" if args.offscreen else
                         r"^([0-9]+),[0-9.,]+,0x00000000,([0-9a-f]{16}),([0-9]+)$", raw, re.M)
    require((not every and not samples) or (every and [int(i) for i, _, _ in samples] == [0, 60, 120] and
            len({h for _, h, n in samples if int(n) > 0}) == 3), "unexpected pixel samples")
    result = dict(exe=PE, scene="coast-v1", frames=frames, samples=samples, renderer=args.renderer,
                  stdout_sha256=sha(OUT / (stem + ".log")), stderr_sha256=sha(OUT / (stem + ".stderr")),
                  target=endpoint,
                  scope=("Wine on macOS; offscreen readback only, no swapchain" if args.offscreen else
                         "Wine on macOS; DXGI returned S_OK; not GPU completion or presentedTime"))
    with (OUT / (stem + ".json")).open("x") as output:
        json.dump(result, output, indent=2)
    print(json.dumps(result))


if __name__ == "__main__":
    main()
