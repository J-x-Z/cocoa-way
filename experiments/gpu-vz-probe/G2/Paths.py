"""Path/identity checks shared by the worktree-only G2 launch tools."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import plistlib
import re
import stat
import subprocess
from contextlib import contextmanager


def checked(value, *, directory=False):
    path = Path(value)
    if not path.is_absolute() or path.resolve() != path:
        raise ValueError("absolute, canonical, non-symlink path required: " + str(path))
    info = path.lstat()
    kind = stat.S_ISDIR if directory else stat.S_ISREG
    if (not kind(info.st_mode) or info.st_uid != os.getuid()
            or info.st_mode & 0o022 or (not directory and info.st_nlink != 1)):
        raise ValueError("unsafe owner, mode, type or links: " + str(path))
    return path


def experiment_root():
    root = Path(__file__).resolve().parent.parent
    repo = root.parents[1]
    if root != repo / "experiments/gpu-vz-probe":
        raise ValueError("unexpected experiment layout")
    for directory in (repo, root.parent, root):
        checked(directory, directory=True)
    dotgit = checked(repo / ".git")  # A linked worktree, never the primary checkout.

    def git(*args):
        return subprocess.check_output(["git", "-C", str(repo), *args], text=True, timeout=5,
                                       env={"PATH": os.defpath, "GIT_OPTIONAL_LOCKS": "0"}).strip()
    top, gitdir, common = git("rev-parse", "--show-toplevel", "--absolute-git-dir",
                              "--path-format=absolute", "--git-common-dir").splitlines()
    if (Path(top) != repo or Path(gitdir).parent != Path(common) / "worktrees"
            or not re.fullmatch(r"experiment/gpu-.+", git("branch", "--show-current"))):
        raise ValueError("isolated experiment/gpu- branch required")
    backlink = checked(Path(gitdir) / "gitdir").read_text().rstrip("\n")
    if (Path(gitdir) / backlink).resolve() != dotgit:
        raise ValueError("worktree registration does not match this checkout")
    volume(root)
    return root


def lab_root(value, *, create=False):
    """Only these source-relative labs can own build/evidence directories."""
    root = checked(value, directory=True)
    experiment = experiment_root()
    if root not in (experiment, experiment / "G1", experiment / "G2", experiment / "G2/ProviderProbe"):
        raise ValueError("not a lab in this worktree")
    device = experiment.stat().st_dev
    children = (root / ".build", root / "evidence")
    for child in (root, *children):
        if create and child != root and not child.exists() and not child.is_symlink():
            continue
        if checked(child, directory=True).stat().st_dev != device:
            raise ValueError("lab must stay on the experiment volume")
    if create:
        for child in children:
            if not child.exists():
                child.mkdir(mode=0o700)
    return root


def worktree_root(value):
    if Path(value) != Path(__file__).resolve().parent:
        raise ValueError("--root must name this script's G2 directory")
    return lab_root(value)


def identity(path):
    info = checked(path).stat()
    return {"device": info.st_dev, "inode": info.st_ino, "size": info.st_size,
            "mtime_ns": info.st_mtime_ns, "allocated_blocks_512": info.st_blocks}


def stopped(path):
    checked(path)
    result = subprocess.run(["/usr/sbin/lsof", "-t", str(path)],
                            capture_output=True, timeout=10)
    if result.returncode != 1 or result.stdout or result.stderr:
        raise ValueError("disk busy or holder check unavailable: " + str(path))


def volume(path):
    device = subprocess.check_output(["df", "-k", str(path)], text=True,
                                     timeout=2).splitlines()[-1].split()[0]
    info = plistlib.loads(subprocess.check_output(
        ["diskutil", "info", "-plist", device], timeout=5))
    if (info.get("FilesystemType") != "apfs" or info.get("Internal") is not False
            or not info.get("VolumeUUID") or info.get("DeviceNode") != device):
        raise ValueError("external APFS volume required")
    return {"uuid": info["VolumeUUID"], "device": info["DeviceNode"]}


def budget_device(root, baseline):
    current = volume(root)
    if baseline["volume_uuid"] != current["uuid"]:
        raise ValueError("storage baseline belongs to another volume")
    return current["device"]


def brew_prefix():
    value = os.environ.get("HOMEBREW_PREFIX") or subprocess.check_output(
        ["brew", "--prefix"], text=True, timeout=10).strip()
    if not Path(value).is_absolute():
        raise ValueError("absolute Homebrew prefix required")
    return Path(value)


def apple_gpu():
    # Explicitly select the capture machine when checking saved results elsewhere.
    name = os.environ.get("G2_APPLE_GPU") or subprocess.check_output(
        ["/usr/sbin/sysctl", "-n", "machdep.cpu.brand_string"], text=True, timeout=5).strip()
    if not re.fullmatch(r"Apple M[1-9][0-9]*(?: (?:Pro|Max|Ultra))?", name):
        raise ValueError("expected an Apple silicon GPU name")
    return name


def usage(path, expected_device):
    fields = subprocess.check_output(["df", "-k", str(path)], text=True,
                                     timeout=2).splitlines()[-1].split()
    if fields[0] != expected_device:
        raise ValueError("volume device changed")
    return {"used": int(fields[2]) * 1024, "available": int(fields[3]) * 1024}


@contextmanager
def operation_lock(root):
    path = root / ".build/operation.lock"
    if path.exists() or path.is_symlink():
        checked(path)
    fd = os.open(path, os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW | os.O_CLOEXEC, 0o600)
    try:
        info = os.fstat(fd)
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid()
                or info.st_nlink != 1 or info.st_mode & 0o777 != 0o600 or info.st_size):
            raise ValueError("unsafe operation lock")
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield
    finally:
        os.close(fd)


def lab_paths(root, *, metal=False, namespace=None):
    build, evidence = root / ".build", root / "evidence"
    if namespace is not None:
        if not metal or not re.fullmatch(r"metal-vz-[a-z0-9][a-z0-9-]{0,39}", namespace):
            raise ValueError("fresh metal-vz- basename requires --metal-lab")
        return build / namespace, evidence / namespace
    if metal:
        build, evidence = build / "metal-vz", evidence / "metal-vz"
    return build, evidence


def clone_record(root, *, pristine=False, metal=False, namespace=None):
    build, evidence = lab_paths(root, metal=metal, namespace=namespace)
    receipt = checked(evidence / "clone.json")
    record = json.loads(receipt.read_text())
    disk = checked(build / "root.ext4")
    source = checked(record["source"])
    if (record["root"] != str(root) or record["writable_clone"] != str(disk)
            or source.is_relative_to(root.parents[2])
            or record["clone_call"]["returncode"] != 0):
        raise ValueError("clone receipt does not belong to this worktree")
    actual = identity(disk)
    original = identity(source)
    if original != record["source_identity"]:
        raise ValueError("historical source changed since cloning")
    closeout = checked(record["source_closeout"])
    if hashlib.sha256(closeout.read_bytes()).hexdigest() != record["source_closeout_sha256"]:
        raise ValueError("historical closeout changed since cloning")
    for path, before in record["protected_images"].items():
        if identity(path) != before:
            raise ValueError("protected historical image changed: " + path)
    if (actual["device"], actual["inode"]) == (original["device"], original["inode"]):
        raise ValueError("clone aliases historical source")
    keys = actual.keys() if pristine else ("device", "inode", "size")
    if any(actual[key] != record["clone_identity"][key] for key in keys):
        raise ValueError("clone changed or was replaced")
    return record


if __name__ == "__main__":
    import sys
    if len(sys.argv) != 2:
        raise SystemExit("expected a lab root")
    print(volume(lab_root(sys.argv[1], create=True))["device"])
