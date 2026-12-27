"""Optional, offline v0.6 evidence for record.py's disposable Coast disk.

Call prepare(work, enabled=flag) immediately after verifying the writable
copy, BEFORE adding QA.CMD. Run DRVCHK.CMD separately, not as part of QA.
Only on a closed, verified run, pass record.results' bounded read(name)
to collect(read). A capture is never permission to install or run a driver.
"""

import io
import json
from pathlib import Path
import re
import subprocess
import zipfile

from toolmedia import coast
import winarm_lab as w


HERE = Path(__file__).resolve().parent
# 24H2 returned ERROR_INVALID_PARAMETER for the old /deviceid filter. Keep
# earlier offline results readable, but never treat a failed query as absence.
LEGACY_SCRIPT = "8be40444729d5da28c40e0cef3512dc98147ea18f589149b4fd1628beaa63d09"
TARGET = coast.ROOT / "target"
VERIFY = (4070400, "4f9a60df1ea7eeda8ed3410a0301c23f9a9b7e83fbf1d162a0da1f4b15fd6855")
ARCHIVES = {
    "GPU": ("viogpu3d-arm64x-signed.zip", 2784710,
            "723131a1d0a8b7f01037b7efe3b6ac7b90f034734460885fba0edd7d8c75425f"),
    "DOD": ("viogpudo-arm64-signed.zip", 267581,
            "1b7fe46d26810eefee6ae95117d5971e9e442975839e044874a44db913fea08d"),
}
COMMON = {"vgpusrv.exe", "viogpuap.exe"}
MEMBERS = {
    "GPU": COMMON | {"viogpu3d.cat", "viogpu3d.inf", "viogpu3d.sys", "virtio_icd.json",
                     "neptune_umd.dll", "neptune_umd_arm64.dll", "neptune_umd_ec.dll",
                     "neptune_umd_x86.dll", "vulkan_virtio.dll", "vulkan_virtio_arm64.dll",
                     "vulkan_virtio_ec.dll"},
    "DOD": COMMON | {"viogpudo.cat", "viogpudo.inf", "viogpudo.sys"},
}
LOGS = ("STATE.LOG", "ENV.TXT", "DISP.TXT", "PCI.TXT", "GPU.JSN", "GPU.ERR", "DOD.JSN", "DOD.ERR")


def _snapshot(path, size, digest):
    w.require(w.node(path).st_size == size, "unexpected size: " + path.name)
    with path.open("rb") as src:
        data = src.read(size + 1)
    w.require(len(data) == size and coast.sha(data) == digest, "wrong SHA-256: " + path.name)
    return data


def _script():
    return coast.crlf((HERE / "DRVCHK.CMD").read_text(encoding="ascii"))


def _payload():
    files = {"DRVCHK.CMD": _script(),
             "DRV06/VERIFY.EXE": _snapshot(TARGET / "driver-verify/driver-verify-arm64.exe", *VERIFY)}
    for tag, (name, size, digest) in ARCHIVES.items():
        raw = _snapshot(TARGET / "triton-driver" / name, size, digest)
        prefix = "drivers/" + name.split("-")[0] + "/"
        with zipfile.ZipFile(io.BytesIO(raw)) as archive:
            expected = sorted(prefix + n for n in MEMBERS[tag])
            w.require(sorted(archive.namelist()) == expected, "unexpected members: " + tag)
            for n in sorted(MEMBERS[tag]):
                files["DRV06/" + tag + "/" + n] = archive.read(prefix + n)
    return files


def _vfat(work, cmd, *args, data=b""):
    # coast.mtools disables VFAT. The verifier requires exact long AND lower-case names.
    env = dict(HOME=str(work), TMPDIR=str(work), PATH="/usr/bin:/bin", LC_ALL="en_US.UTF-8",
               TZ="UTC", SOURCE_DATE_EPOCH=coast.EPOCH)
    return subprocess.run([coast.MTOOLS, "-c", cmd, "-i",
                           f"{coast.IMAGE}@@{coast.START * coast.SECTOR}", *args],
                          cwd=work, env=env, input=data, stdout=subprocess.PIPE,
                          check=True, timeout=30).stdout


def prepare(work, *, enabled=False):
    """Return receipt or None. Discard the private work copy on any exception."""
    if enabled is False:
        return None
    w.require(enabled is True, "drivercheck requires an explicit boolean")
    from toolmedia.record import MTOOLS_SHA

    disk = work / coast.IMAGE
    size = w.node(disk, 0o600).st_size
    w.require(size in (16 << 20, 32 << 20), "not a Coast test disk")
    w.pinned(disk, "Coast copy", size, expected=w.COAST_PINS[f"coast{size >> 20}"])
    w.pinned(coast.MTOOLS, "mtools", expected=MTOOLS_SHA)
    files = _payload()
    dirs = ["::/DRV06", "::/DRV06/GPU", "::/DRV06/DOD"]
    for folder in dirs:
        _vfat(work, "mmd", folder)
    for name, data in files.items():
        _vfat(work, "mcopy", "-D", "s", "-", "::/" + name, data=data)
    paths = ["::/" + name for name in files] + dirs
    _vfat(work, "mattrib", "+r", *paths)
    attrs = _vfat(work, "mattrib", *paths).decode("ascii").splitlines()
    readonly = [line.split()[-1] for line in attrs if "R" in line.split()[:-1]]
    w.require(sorted(readonly) == sorted(paths), "missing FAT read-only attribute")
    for tag, names in MEMBERS.items():
        prefix = "::/DRV06/" + tag + "/"
        listing = _vfat(work, "mdir", "-b", prefix).decode("ascii").splitlines()
        w.require(sorted(listing) == sorted(prefix + n for n in names), "lost FAT names: " + tag)
    for name, data in files.items():
        w.require(_vfat(work, "mcopy", "::/" + name, "-") == data, "bad FAT copy: " + name)
    return dict(kind="winarm-drivercheck-v1", files={k: coast.pin(v) for k, v in files.items()})


def verify_payload(work, metadata):
    """Use VFAT for long names; the Coast log reader intentionally disables it."""
    payload = _payload()
    if metadata["files"]["DRVCHK.CMD"]["sha256"] == LEGACY_SCRIPT:
        payload["DRVCHK.CMD"] = _vfat(work, "mcopy", "::/DRVCHK.CMD", "-")
    w.require(metadata == dict(kind="winarm-drivercheck-v1",
                               files={path: coast.pin(data) for path, data in payload.items()}),
              "unexpected driver payload")
    for path, data in payload.items():
        w.require(_vfat(work, "mcopy", "::/" + path, "-") == data, "changed drivercheck file: " + path)


def _unique(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("duplicate report field")
    return obj


def _reported(tag, code, data):
    # Status alone classifies bytes, and DOD exit 1 alone could be a launch error.
    gpu = tag == "GPU"
    if code != (0 if gpu else 1) or len(data) > 16384:
        return False
    try:
        report = json.loads(data.decode("utf-8"), object_pairs_hook=_unique)
    except (ValueError, RecursionError):
        return False
    zero = dict(authenticode="0x00000000", driver="0x00000000")
    return report == dict(
        schema="triton.driver.verify.v1", process_arch="arm64", release="v0.6",
        status="3d_candidate" if gpu else "display_only",
        catalog="viogpu3d.cat" if gpu else "viogpudo.cat",
        windows_trust="verified", catalog_membership="verified", driver_action_verify="verified",
        kernel_policy="not_checked", wddm="not_tested", hardware_3d="not_tested",
        redistribution="not_cleared", checks={name: zero for name in MEMBERS[tag]})


def _pci(code, raw):
    if code or not raw.strip():
        return "unknown"
    # Match only a whole hardware/compatible ID line, not translated banners,
    # the query echoed in an error, or a similar device. Keep raw text intact.
    text = raw.decode("utf-16-le" if b"\0" in raw else "ascii", errors="replace")
    ids = {r"PCI\VEN_1AF4&DEV_1050", r"PCI\VEN_1AF4&DEV_1050&SUBSYS_11001AF4&REV_01"}
    return "observed" if ids.intersection(line.strip().upper() for line in text.splitlines()) else "not_observed"


def collect(read):
    """Return (flat files, evidence) using only named, bounded reads after shutdown."""
    script = read("DRVCHK.CMD")
    w.require(script == _script() or coast.sha(script) == LEGACY_SCRIPT, "changed drivercheck script")
    logs = {name: read("DRVLOG/" + name) for name in LOGS}
    w.require(all(len(data) <= 1 << 20 for data in logs.values()), "oversized drivercheck log")
    lines = logs["STATE.LOG"].decode("ascii").splitlines()
    fields = ("environment", "display", "pci", "gpu", "dod")
    w.require(len(lines) == len(fields) + 2 and lines[0] == "arch=ARM64" and lines[-1] == "done",
              "incomplete drivercheck")
    exits = {}
    for key, line in zip(fields, lines[1:]):
        w.require(re.fullmatch(key + r"=-?\d{1,10}", line), "missing drivercheck exit: " + key)
        exits[key] = int(line.split("=")[1])
    checks = {tag: not logs[tag + ".ERR"] and _reported(tag, exits[tag.lower()], logs[tag + ".JSN"])
              for tag in ARCHIVES}
    evidence = dict(exits=exits, reported_verified=checks, pci_id=_pci(exits["pci"], logs["PCI.TXT"]),
                    kernel_policy="not_checked", driver_load="not_tested", wddm="not_tested",
                    hardware_3d="not_tested", redistribution="not_cleared")
    return {"DRV-" + name: data for name, data in logs.items()}, evidence
