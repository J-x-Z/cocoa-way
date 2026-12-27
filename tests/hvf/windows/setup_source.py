"""Prepare stock ARM64 WinPE / split Windows setup from a verified Microsoft consumer ESD."""
import argparse
from hashlib import sha1, sha256
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tempfile
from xml.etree import ElementTree as ET

from setup_disk import LAB, TARGET, VOLUME, directory, external_volume, inside, inventory, publish

TOOL = LAB / "wimlib-1.14.5" / "wimlib-imagex"


def identify(esd, catalog, expected):
    if (esd.parent != LAB or not re.fullmatch(r"[0-9a-f]{64}", expected)
            or not re.fullmatch(r"[\w.-]+\.esd", esd.name, re.ASCII)):
        raise ValueError("expected an ESD in the external lab and a pinned catalog SHA-256")
    if catalog.lstat().st_size > 16 << 20 or not stat.S_ISREG(catalog.lstat().st_mode):
        raise ValueError("invalid Microsoft catalog")
    xml = catalog.read_bytes()
    if sha256(xml).hexdigest() != expected:
        raise ValueError("wrong products.xml digest")
    # The HTTPS distribution catalog records SHA-1 and file size, not SHA-256.
    matches = {(int(f.findtext("Size")), f.findtext("Sha1").lower())
               for f in ET.fromstring(xml).iter("File")
               if f.findtext("Architecture") == "ARM64" and f.findtext("FileName") == esd.name}
    if len(matches) != 1 or os.path.lexists(str(esd) + ".aria2"):
        raise ValueError("incomplete ESD or missing unique ARM64 catalog record")
    size, expected_hash = matches.pop()
    before = esd.lstat()
    if not stat.S_ISREG(before.st_mode) or before.st_size != size or before.st_nlink != 1:
        raise ValueError("wrong ESD type, length or links")
    legacy, strong = sha1(), sha256()
    with esd.open("rb") as f:
        while chunk := f.read(4 << 20):
            legacy.update(chunk)
            strong.update(chunk)
    if legacy.hexdigest() != expected_hash or before.st_ctime_ns != esd.lstat().st_ctime_ns:
        raise ValueError("ESD does not match the Microsoft catalog")
    return dict(file=esd.name, size=size, sha1=expected_hash, sha256=strong.hexdigest(),
                catalog_sha256=expected)


def images(xml, edition):
    root = ET.fromstring(xml)
    records = root.findall("IMAGE")
    index = {int(row.attrib["INDEX"]): row for row in records}
    if (len(index) != len(records) or sorted(index) != list(range(1, len(index) + 1))
            or len(index) < 4):
        raise ValueError("not a consumer setup ESD")
    for n in (2, 3):
        row = index[n]
        if (row.findtext("WINDOWS/ARCH") != "12" or
                not any(row.findtext(key, "").casefold() in {"winpe", "windowspe"}
                        for key in ("FLAGS", "WINDOWS/EDITIONID", "WINDOWS/INSTALLATIONTYPE"))):
            raise ValueError(f"image {n} is not ARM64 WinPE")
    candidates = [i for i, row in index.items() if i > 3 and row.findtext("WINDOWS/ARCH") == "12"
                  and row.findtext("WINDOWS/EDITIONID") == edition]
    if len(candidates) != 1:
        raise ValueError(f"expected one ARM64 {edition} image")
    return candidates[0]


def prepare(esd, output, expected, edition, pe_only):
    external_volume()
    if (not VOLUME.is_mount() or not output.is_relative_to(TARGET)
            or ".." in output.parts or inside(output, LAB)
            or not VOLUME.stat().st_dev == TARGET.lstat().st_dev != Path("/").stat().st_dev):
        raise ValueError("use the external target directory outside the tool cache")
    destination = directory(output.parent)
    try:
        if os.fstat(destination).st_dev != VOLUME.stat().st_dev or os.path.lexists(output):
            raise ValueError("output must be new on the external volume")
        if shutil.disk_usage(TARGET).free < (4 if pe_only else 24) << 30:
            raise ValueError("insufficient space on the project volume")
        identity = esd.lstat()
        report = identify(esd, LAB / "products.xml", expected)
        print(json.dumps(report), flush=True)
        with tempfile.TemporaryDirectory(dir=TARGET, prefix="setup-source-") as work:
            tmp = Path(work)

            def wim(*args):
                return subprocess.run([TOOL, *args], check=True, timeout=2400, cwd=tmp,
                                      stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                      env=dict(PATH="/usr/bin:/bin", LC_ALL="en_US.UTF-8",
                                               HOME=work, TMPDIR=work)).stdout

            idx = images(wim("info", esd, "--xml"), edition)
            tree = tmp / "setup"
            tree.mkdir()
            wim("apply", esd, "1", tree, "--no-acls", "--quiet")
            sources = tree / "sources"
            if not sources.is_dir() or sources.is_symlink():
                raise ValueError("cannot locate stock setup files")
            boot = sources / "boot.wim"
            if any(os.path.lexists(sources / name) for name in ("boot.wim", "install.esd", "install.wim")):
                raise ValueError("expected a setup metadata image, not an existing WIM")
            for n in ("2", "3"):
                wim("export", esd, n, boot, "--compress=LZX", "--chunk-size=32768",
                    "--threads=2", "--quiet", *(["--boot"] if n == "3" else []))
            if not re.search(rb"(?m)^Boot Index:\s+2\s*$", wim("info", boot)):
                raise ValueError("Windows Setup must be boot.wim index 2")
            report.update(boot_index=2, boot_bytes=boot.stat().st_size, edition=None)
            # Reject incomplete UEFI media before exporting the multi-GiB edition.
            inventory(tree)
            if not pe_only:
                print(f"Exporting Windows ARM64 {edition} from image {idx}", flush=True)
                install = tmp / "install.wim"
                wim("export", esd, str(idx), install, "--compress=LZX", "--chunk-size=32768",
                    "--threads=2", "--quiet")
                if install.stat().st_size >= 1 << 32:
                    wim("split", install, sources / "install.swm", "3700", "--quiet")
                else:
                    install.rename(sources / install.name)
                report.update(edition=edition, install_index=idx)
            if esd.lstat().st_ctime_ns != identity.st_ctime_ns:
                raise ValueError("ESD changed during extraction")
            _, files = inventory(tree)
            report.update(count=len(files), bytes=sum(f.st_size for f in files.values()))
            publish(tree, output, destination)
            return report
    finally:
        os.close(destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--esd", type=Path, required=True)
    parser.add_argument("--catalog-sha256", required=True, help="SHA-256 of authentic products.xml")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--edition", default="Professional")
    parser.add_argument("--pe-only", action="store_true", help="prepare the installer environment only")
    args = parser.parse_args()
    os.umask(0o077)
    print(json.dumps(prepare(args.esd.absolute(), args.output.absolute(), args.catalog_sha256,
                             args.edition, args.pe_only)))
