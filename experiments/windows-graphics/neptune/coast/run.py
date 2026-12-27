"""Offline macOS arm64 build. Rendering always requires an explicit mode and two CSOs."""
import os
from pathlib import Path
import subprocess
import sys


HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[3] / "tests/hvf/windows"))
import lab_paths
from lab_paths import ROOT
BUILD = ROOT / "target/neptune-coast-build"
LAB = ROOT / "target/neptune-lab"


def main(args):
    build = args == ["--build"]
    if not build and (len(args) != 3 or args[0] not in ("--control", "--npt2")):
        raise SystemExit("usage: run.py --build | (--control | --npt2) vs.cso ps.cso")
    lab_paths.external_volume()
    if (os.uname().machine != "arm64" or HERE != ROOT / "experiments/windows-graphics/neptune/coast"
            or BUILD != lab_paths.TARGET / "neptune-coast-build" or LAB != lab_paths.TARGET / "neptune-lab"):
        raise SystemExit("Requires the external lab on arm64 macOS")
    lab_paths.target_directory(LAB)
    lab_paths.owned(LAB / "dxmt-build/src/dxmt-native/libdxmt-native.dylib", ROOT.stat().st_dev,
                    directory=False)
    BIN, SDK = lab_paths.xcode()
    prefix = lab_paths.brew()
    if build:
        cmake = lab_paths.installed(prefix, "bin/cmake", executable=True)
        ninja = lab_paths.installed(prefix, "bin/ninja", executable=True)
    else:
        lab_paths.owned(BUILD / "coast", ROOT.stat().st_dev, directory=False)
    for name in ("home", "tmp", "cache", "modules"):
        lab_paths.target_directory(BUILD / name, create=True)
    env = dict(PATH=f"{BIN}:/usr/bin:/bin:/usr/sbin:/sbin:{prefix}/bin",
               HOME=BUILD / "home", CFFIXED_USER_HOME=BUILD / "home", TMPDIR=f"{BUILD}/tmp/",
               CLANG_MODULE_CACHE_PATH=BUILD / "modules", XDG_CACHE_HOME=BUILD / "cache",
               CC=BIN / "clang", OBJC=BIN / "clang", SDKROOT=SDK,
               MACOSX_DEPLOYMENT_TARGET="13.0", XCRUN_NO_CACHE="1", PYTHONDONTWRITEBYTECODE="1",
               DXMT_LOG_PATH="none", DXMT_SHADER_CACHE="0")

    def launch(*cmd):
        result = subprocess.run([*lab_paths.sandbox(BUILD), *cmd],
                                env=env, cwd=BUILD, timeout=240 if build else 60)
        if result.returncode:
            raise SystemExit(result.returncode)

    if build:
        launch(cmake, "-S", HERE, "-B", BUILD, "-G", "Ninja",
               "-DCMAKE_BUILD_TYPE=MinSizeRel", f"-DCMAKE_OBJC_COMPILER={BIN}/clang")
        launch(ninja, "-C", BUILD, "-j2", "coast")
    else:
        launch(BUILD / "coast", args[0], *(Path(x).absolute() for x in args[1:]))


if __name__ == "__main__":
    main(sys.argv[1:])
