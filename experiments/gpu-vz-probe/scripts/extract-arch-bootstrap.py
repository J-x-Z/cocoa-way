#!/usr/bin/env python3
"""Extract only guest bsdtar and top-level shared libraries for first boot."""
from pathlib import Path
import tarfile

root = Path(__file__).resolve().parent.parent
out = root / ".build/arch/bootstrap"
out.mkdir(parents=True, exist_ok=True)
count = 0
with tarfile.open(root / ".build/arch/rootfs.tar.gz", "r|gz") as archive:
    for member in archive:
        path = Path(member.name)
        if not (str(path) == "usr/bin/bsdtar" or
                (len(path.parts) == 3 and path.parts[:2] == ("usr", "lib") and ".so" in path.name)):
            continue
        if member.issym() and member.linkname.startswith("/"):
            continue
        archive.extract(member, out, filter="data")
        count += 1
print("ARCH_BOOTSTRAP_FILES", count)
