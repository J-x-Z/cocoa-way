#!/usr/bin/env python3
"""Compare archive files, except the explicitly generated package manifests."""
import hashlib
import json
from pathlib import Path
import tarfile

root = Path(__file__).resolve().parent.parent
base = root / ".build/package-work"
pins = json.loads((root / "evidence/advance-package-pins.json").read_text())
packages = [(pin["identity"], base / (pin["identity"] + ".tar.gz")) for pin in pins]
packages.append(("containerization", root / ".build/containerization-src.tar.gz"))
failures = []
checked = 0
for name, archive in packages:
    count = 0
    with tarfile.open(archive) as tar:
        for member in tar:
            relative = Path(*Path(member.name).parts[1:])
            if not member.isfile() or not relative.parts:
                continue
            if relative.parent == Path(".") and (
                (relative.name.startswith("Package") and relative.suffix == ".swift")
                or relative.name == "Package.resolved"
            ):
                continue
            expected = hashlib.sha256(tar.extractfile(member).read()).hexdigest()
            actual = base / name / relative
            if not actual.is_file() or hashlib.sha256(actual.read_bytes()).hexdigest() != expected:
                failures.append(str(actual.relative_to(root)))
            count += 1
    print(json.dumps({"package": name, "archive_files": count,
                      "archive_sha256": hashlib.sha256(archive.read_bytes()).hexdigest()}), flush=True)
    checked += count
print(json.dumps({"archive_files_checked": checked, "mismatches": failures,
                  "scope": "regular archive files except root Package*.swift/Package.resolved; added G0Probe excluded"}))
raise SystemExit(bool(failures))
