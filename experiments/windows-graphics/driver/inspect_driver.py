"""Offline evidence only for two unmodified UTM v0.6 release assets."""

import hashlib
import io
import json
from pathlib import Path
import stat
import struct
import sys
from typing import NamedTuple
import zipfile


class _Asset(NamedTuple):
    name: str
    size: int
    sha256: str
    stem: str


_3D = _Asset("viogpu3d-arm64x-signed.zip", 2784710,
             "723131a1d0a8b7f01037b7efe3b6ac7b90f034734460885fba0edd7d8c75425f",
             "viogpu3d")
_DOD = _Asset("viogpudo-arm64-signed.zip", 267581,
              "1b7fe46d26810eefee6ae95117d5971e9e442975839e044874a44db913fea08d",
              "viogpudo")
_PINS = (_3D, _DOD)
_RELEASE = "https://github.com/utmapp/viogpu-wddm/releases/download/v0.6/"
_KMD = "d25bb08c4a9cfb034f4db9ea9e2982a8be02e86b"
_MESA = "68b837cda82b83e4778f60dc40b471b0545ea9c3"
_PCI = r"PCI\VEN_1AF4&DEV_1050"
_VERSION = "11/17/2026,100.6.101.58000"


def _require(condition, reason):
    if not condition:
        raise ValueError(reason)


def _inf(data, stem):
    # Only the syntax used in these two stamped INFs, not a general INF parser.
    sections = {}
    rows = []
    for raw in data.decode("ascii").splitlines():
        line = raw.partition(";")[0].strip()
        if line.startswith("[") and line.endswith("]"):
            key = line[1:-1]
            _require(key not in sections, "inf_section")
            rows = sections[key] = []
        elif line:
            rows.append(line)

    def value(section, key):
        values = [v.strip() for k, sep, v in (r.partition("=") for r in sections[section])
                  if sep and k.strip() == key]
        _require(len(values) == 1, "inf_key")
        return values[0]

    def fields(row):
        return [f.strip() for f in row.split(",")]

    version = value("Version", "DriverVer")
    catalog = value("Version", "CatalogFile")
    provider = value("Version", "Provider")
    _require(value("Version", "Signature") == '"$Windows NT$"'
             and value("Version", "Class") == "Display"
             and value("Version", "ClassGUID") == "{4d36e968-e325-11ce-bfc1-08002be10318}"
             and version == _VERSION and catalog == stem + ".cat", "inf_version")
    is_3d = stem == "viogpu3d"
    name = "VioGpu3D" if is_3d else "VioGpuDod"
    group, target = fields(value("Manufacturer", provider))
    model = fields(value(group + "." + target, "%" + name + ".DeviceDesc%"))
    install = name + "_Inst"
    _require(target == ("NTARM64.10.0...16299" if is_3d else "NTARM64.10.0")
             and model == [install, _PCI + "&SUBSYS_11001AF4&REV_01", _PCI], "target")
    service = name + "_Service_Inst"
    _require(any(fields(row.partition("=")[2])[:3] == [name, "0x00000002", service]
                 for row in sections[install + ".Services"] if row.startswith("AddService "))
             and value(service, "ServiceType") == "%SERVICE_KERNEL_DRIVER%"
             and value(service, "ServiceBinary") == ("%13%\\" if is_3d else "%12%\\") + stem + ".sys",
             "kernel_service")
    files = [row.partition("=")[0].strip() for row in sections["SourceDisksFiles"]]
    copied = [fields(row)[0] for key in fields(value(install, "CopyFiles")) for row in sections[key]]
    _require(sorted(files) == sorted(copied) and len(files) == len(set(files)), "copy_files")

    reg = sections[value(install, "AddReg")]
    keys = ("UserModeDriverName", "UserModeDriverNameWow", "VulkanDriverName")
    bindings = [cols for cols in map(fields, reg) if cols[2] in keys]
    expected = []
    if is_3d:
        for key, dll in zip(keys, ("neptune_umd.dll", "neptune_umd_x86.dll")):
            expected.append(["HKR", "", key, "%REG_MULTI_SZ%", '"<>"'] + ["%13%\\" + dll] * 3)
        expected.append(["HKR", "", keys[2], "%REG_SZ%", r"%13%\virtio_icd.json"])
        _require(b";   viogpu-wddm     " + _KMD[:10].encode() + b"\r\n" in data
                 and b";   mesa            " + _MESA[:10].encode() + b"\r\n" in data, "source_stamp")
    _require(bindings == expected, "graphics_registration")
    return files, {"catalog": catalog, "driver_ver": version, "target": target,
                   "hardware_ids": model[1:], "provider": value("Strings", provider.strip("%")).strip('"'),
                   "d3d_umd": "neptune_umd.dll" if is_3d else None,
                   "vulkan_icd": "virtio_icd.json" if is_3d else None}


def _pe(data, filename):
    def word(pos):
        return struct.unpack_from("<H", data, pos)[0]

    def dword(pos):
        return struct.unpack_from("<I", data, pos)[0]

    def qword(pos):
        return struct.unpack_from("<Q", data, pos)[0]

    pe = dword(60)
    _require(data[:2] == b"MZ" and data[pe:pe + 4] == b"PE\0\0", "pe_header")
    machine = word(pe + 4)
    opt = pe + 24
    x86 = machine == 0x14C
    dll = filename.endswith(".dll")
    subsystem = 2 if dll else 1 if filename.endswith(".sys") else 3
    _require(machine in (0x14C, 0xAA64, 0x8664)
             and word(opt) == (0x10B if x86 else 0x20B)
             and word(opt + 68) == subsystem
             and bool(word(pe + 22) & 0x2000) == dll, "pe_target")
    table = opt + word(pe + 20)
    sections = [table + i * 40 for i in range(word(pe + 6))]

    def offset(rva, size):
        for s in sections:
            delta = rva - dword(s + 12)
            pos = dword(s + 20) + delta
            if 0 <= delta and delta + size <= dword(s + 16) and pos + size <= len(data):
                return pos
        raise ValueError("pe_rva")

    directories = opt + (96 if x86 else 112)
    if dll:
        export = offset(dword(directories), 40)
        count = dword(export + 24)
        expected = ([b"OpenAdapter10_2", b"OpenAdapter12"] if filename.startswith("neptune_") else
                    [b"vk_icdGetInstanceProcAddr", b"vk_icdGetPhysicalDeviceProcAddr",
                     b"vk_icdNegotiateLoaderICDInterfaceVersion"])
        _require(count == len(expected), "pe_exports")
        names = offset(dword(export + 32), 4 * count)
        for i, symbol in enumerate(expected):
            start = offset(dword(names + 4 * i), len(symbol) + 1)
            _require(data.startswith(symbol + b"\0", start), "pe_exports")

    if x86:
        return "x86"
    # PE32+ load-config CHPEMetadataPointer is a VA, not a file offset.
    config = offset(dword(directories + 80), 232)
    _require(dword(directories + 84) >= 232 and dword(config) >= 232, "load_config")
    chpe = qword(config + 200)
    if not chpe:
        _require(machine == 0xAA64, "not_arm64ec")
        return "arm64"
    _require(dword(offset(chpe - qword(opt + 24), 4)) == 2, "chpe")
    if machine == 0x8664:
        return "arm64ec"
    # These ARM64X front DLLs carry one v1 dynamic relocation record (symbol 6).
    index = word(config + 228)
    _require(0 < index <= len(sections), "arm64x_section")
    section = sections[index - 1]
    delta = dword(config + 224)
    dvrt = dword(section + 20) + delta
    size = dword(dvrt + 4)
    _require(dword(dvrt) == 1 and size > 12 and delta + 8 + size <= dword(section + 16)
             and dvrt + 8 + size <= len(data) and qword(dvrt + 8) == 6
             and dword(dvrt + 16) == size - 12, "arm64x_relocations")
    return "arm64x"


def _payload(archive, asset):
    stem = asset.stem
    prefix = "drivers/" + stem + "/"
    architectures = {stem + ".sys": "arm64", "vgpusrv.exe": "arm64", "viogpuap.exe": "arm64"}
    required = set(architectures)
    if asset == _3D:
        for base in ("neptune_umd", "vulkan_virtio"):
            architectures[base + ".dll"] = "arm64x"
            architectures[base + "_arm64.dll"] = "arm64"
            architectures[base + "_ec.dll"] = "arm64ec"
        architectures["neptune_umd_x86.dll"] = "x86"
        required = set(architectures) | {"virtio_icd.json"}
    members = required | {stem + ".inf", stem + ".cat"}
    _require(sorted(archive.namelist()) == sorted(prefix + f for f in members), "zip_members")
    _require(all(0 < i.file_size <= 2_000_000 for i in archive.infolist()), "member_size")
    files, inf = _inf(archive.read(prefix + stem + ".inf"), stem)
    _require(set(files) == required, "inf_payload")
    catalog = archive.read(prefix + inf["catalog"])
    if asset == _3D:
        icd = json.loads(archive.read(prefix + inf["vulkan_icd"]))["ICD"]
        _require(icd["library_path"] == r".\vulkan_virtio.dll" and icd["library_arch"] == "64",
                 "icd_target")
    pe = {name: _pe(archive.read(prefix + name), name) for name in architectures}
    _require(pe == architectures, "pe_architecture")
    return {"inf": inf, "pe": pe, "catalog_present": bool(catalog),
            "source_stamps": {"viogpu-wddm": _KMD[:10], "mesa": _MESA[:10]} if asset == _3D else {}}


def inspect_archive(path):
    """Return JSON-compatible evidence. No caller-supplied pins or network access."""
    status = {"schema": "triton.driver.v1", "status": "unknown", "windows_trust": "not_checked",
              "catalog_membership": "not_checked", "hardware_3d": "not_tested",
              "redistribution": "not_cleared"}
    try:
        path = Path(path)
        info = path.lstat()
        if not stat.S_ISREG(info.st_mode):
            return dict(status, reason="not_regular_file")
        asset = next((pin for pin in _PINS if pin.size == info.st_size), None)
        if asset is None:
            return dict(status, reason="size_mismatch")
        with path.open("rb") as source:
            data = source.read(asset.size + 1)
    except (OSError, ValueError):
        return dict(status, reason="unreadable")
    digest = hashlib.sha256(data).hexdigest()
    if len(data) != asset.size or digest != asset.sha256:
        return dict(status, reason="digest_mismatch")
    try:
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            evidence = _payload(archive, asset)
    except (ValueError, KeyError, IndexError, TypeError, struct.error, zipfile.BadZipFile):
        return dict(status, reason="invalid_payload")
    status.update(evidence, status="3d_candidate" if asset == _3D else "display_only",
                  release="v0.6", source_url=_RELEASE + asset.name, sha256=digest, size=len(data))
    return status


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: inspect_driver.py ARCHIVE.zip")
    result = inspect_archive(sys.argv[1])
    print(json.dumps(result, sort_keys=True, separators=(",", ":")))
    sys.exit({"3d_candidate": 0, "display_only": 1, "unknown": 2}[result["status"]])
