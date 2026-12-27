"""Shared macOS lab boundary. Installation locations never select a checkout or disk."""
import os
from pathlib import Path
import plistlib
import shutil
import stat
import subprocess
import sys


ROOT = Path(__file__).absolute().parents[3]
TARGET = ROOT / "target"
VOLUME = next((p for p in ROOT.parents if p.parent == Path("/Volumes")), None)


def owned(path, device, *, directory=True):
    st = path.lstat()
    valid = stat.S_ISDIR(st.st_mode) if directory else stat.S_ISREG(st.st_mode) and st.st_nlink == 1
    if (not valid or path.resolve(strict=True) != path or st.st_dev != device
            or st.st_uid != os.geteuid() or st.st_mode & 0o022):
        raise ValueError("unsafe lab path, owner, device, mode or link")
    return st


def external_volume():
    if (sys.platform != "darwin" or os.geteuid() == 0 or VOLUME is None
            or ROOT.parent != VOLUME / "work" or TARGET != ROOT / "target"
            or Path(__file__).resolve(strict=True) != ROOT / "tests/hvf/windows/lab_paths.py"
            or VOLUME.resolve(strict=True) != VOLUME or not VOLUME.is_mount()
            or VOLUME.stat().st_dev in (Path("/").stat().st_dev, VOLUME.parent.stat().st_dev)):
        raise ValueError("expected a checkout below an external mount's work directory")
    device = VOLUME.stat().st_dev
    owned(ROOT, device)
    owned(TARGET, device)
    for marker in ("scripts/winarm-lab.py", "native/hvf/console/WindowsConsole.swift"):
        owned(ROOT / marker, device, directory=False)
    info = plistlib.loads(subprocess.check_output(
        ["/usr/sbin/diskutil", "info", "-plist", VOLUME], timeout=15))
    if (info.get("MountPoint") != str(VOLUME) or info.get("Internal") is not False
            or info.get("FilesystemType") != "apfs" or info.get("WritableVolume") is not True):
        raise ValueError("expected writable external APFS, not an internal or fallback directory")
    return dict(mount=str(VOLUME), owners=info.get("GlobalPermissionsEnabled"),
                free_bytes=shutil.disk_usage(TARGET).free)


def target_directory(path, *, create=False):
    """Check each component before entering or creating its child."""
    if not path.is_relative_to(TARGET) or ".." in path.parts:
        raise ValueError("expected a path inside this checkout's target")
    device = ROOT.stat().st_dev
    current = TARGET
    owned(current, device)
    for part in path.relative_to(TARGET).parts:
        current /= part
        if create:
            current.mkdir(mode=0o700, exist_ok=True)
        owned(current, device)
    return path


def reference(source, revision):
    """A missing reference must not make Git walk up to the project checkout."""
    if source != TARGET / "references/bridgevm":
        raise ValueError("expected this checkout's target/references/bridgevm")
    target_directory(source / ".git")
    env = dict(PATH="/usr/bin:/bin", GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="/dev/null",
               GIT_CEILING_DIRECTORIES=str(source.parent))
    result = subprocess.check_output(
        ["/usr/bin/git", "--no-optional-locks", "--no-replace-objects", "rev-parse", "--show-toplevel", "HEAD"],
        cwd=source, text=True, timeout=15, env=env)
    if result.splitlines() != [str(source), revision]:
        raise ValueError("wrong BridgeVM checkout or revision")


def sandbox(out):
    # Keep the dynamic path out of the profile language.
    if out == TARGET:
        raise ValueError("sandbox needs a dedicated target subtree")
    target_directory(out)
    profile = ('(version 1)(allow default)(deny network*)(deny file-write*)'
               '(allow file-write* (subpath (param "OUTPUT")) (literal "/dev/null"))')
    return ["/usr/bin/sandbox-exec", "-D", f"OUTPUT={out}", "-p", profile]


def installation(variable):
    raw = os.environ.get(variable, "")
    path = Path(raw)
    if (not path.is_absolute() or path == Path("/") or any(c in raw for c in ":\r\n")
            or not path.is_dir() or path.resolve(strict=True) != path
            or path.stat().st_uid not in (0, os.geteuid()) or path.stat().st_mode & 0o002):
        raise ValueError(f"set {variable} to a trusted, absolute installation directory")
    return path


def installed(root, relative, *, executable=False):
    """Permit package-manager aliases only inside the explicitly selected installation."""
    path = root / relative
    if (not path.is_file() or not path.resolve(strict=True).is_relative_to(root)
            or path.stat().st_uid not in (0, os.geteuid()) or path.stat().st_mode & 0o002
            or (executable and not os.access(path, os.X_OK))):
        raise ValueError(f"missing or redirected installation component: {relative}")
    return path


def brew():
    prefix = installation("HOMEBREW_PREFIX")
    if not all((prefix / sub).is_dir() and (prefix / sub).resolve() == prefix / sub for sub in ("bin", "Cellar")):
        raise ValueError("expected Homebrew bin and Cellar under HOMEBREW_PREFIX")
    return prefix


def xcode():
    developer = installation("DEVELOPER_DIR")
    bin_dir = developer / "Toolchains/XcodeDefault.xctoolchain/usr/bin"
    sdk = developer / "Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk"
    if not sdk.is_dir() or not sdk.resolve().is_relative_to(developer):
        raise ValueError("missing or redirected macOS SDK under DEVELOPER_DIR")
    for name in ("clang", "clang++"):
        installed(developer, (bin_dir / name).relative_to(developer), executable=True)
    return bin_dir, sdk
