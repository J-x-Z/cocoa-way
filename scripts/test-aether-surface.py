"""Test an external, content-pinned APR1 kit, without enabling a default SDK dependency."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"
PIN = "d17b944e22deaf92d28493f3eb048f43a20130fdae27246c9710badbdec86987"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def verify(src, kit):
    manifest = (src / "SHA256SUMS").read_bytes()
    if sha(manifest) != PIN:
        raise ValueError("unrecognized kit")
    for row in manifest.decode("ascii").splitlines():
        digest, rel = row.split("  ")
        if not (rel in ("bindings/protocol.rs", "libaether_protocol.a") or
                re.fullmatch(r"vectors/[\w.-]+\.(?:bin|apr|json)", rel)):
            continue
        data = (src / rel).read_bytes()
        if sha(data) != digest:
            raise ValueError(f"digest mismatch {rel}")
        dst = kit / rel
        dst.parent.mkdir(exist_ok=True)
        dst.write_bytes(data)
    cases = json.loads((kit / "vectors/cases.json").read_bytes())["cases"]
    if {row["file"] for row in cases} != {p.name for p in (kit / "vectors").glob("*.bin")}:
        raise ValueError("vector inventory mismatch")
    for case in cases:
        raw = (kit / "vectors" / case["file"]).read_bytes()
        if (case["valid"] != case["file"].startswith("valid-") or
                case["bytes"] != len(raw) or case["sha256"] != sha(raw)):
            raise ValueError(f"vector metadata mismatch {case['file']}")
    return {"positive": sum(c["valid"] for c in cases), "total": len(cases)}


def test(src):
    TARGET.mkdir(exist_ok=True)
    if TARGET.resolve() != TARGET or TARGET.stat().st_dev == Path("/").stat().st_dev:
        raise ValueError("use the external build tree")
    result = Path(tempfile.mkdtemp(dir=TARGET, prefix="surface-v1-"))
    with tempfile.TemporaryDirectory(dir=TARGET) as folder:
        tmp = Path(folder)
        counts = verify(src, tmp)

        def run(*args):
            return subprocess.run(args, cwd=tmp, env=dict(os.environ, TMPDIR=folder),
                                  stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                  check=True, timeout=100).stdout.decode()

        run("rustc", "-O", "--edition=2024", "--crate-name=cocoa_way_core", "--crate-type=rlib",
            ROOT / "graphics/core/src/lib.rs")
        run("rustc", "-O", "--edition=2021", "--crate-name=ap_surface", "--crate-type=rlib",
            "bindings/protocol.rs", "-Lnative=.")
        run("rustc", "-O", "--edition=2021", ROOT / "tests/surface/apr.rs", "-Lnative=.",
            "--extern=cocoa_way_core=libcocoa_way_core.rlib", "--extern=ap_surface=libap_surface.rlib",
            "-o", "interop")
        records = run("./interop", tmp / "vectors", result)
        rows = {}
        for line in records.splitlines():
            key, fixed, wrapped, timings = line.split(" ", 3)
            series = json.loads("[" + timings.replace("] [", "], [") + "]")
            rows[key] = dict(payload_bytes=int(fixed), apr_bytes=int(wrapped),
                             payload_validated=series[0], envelope_only=series[1], combined=series[2])
        if len(rows) != counts["positive"] + 4:
            raise ValueError("missing benchmark records")
        report = dict(manifest_sha256=PIN, source=counts, reverse=4,
                      units="ns/decode, P50/95/99 of 201 x 2048 warm batches",
                      scope="codec only; envelope does not validate commit semantics",
                      not_measured=["VM exits", "power", "wakeups", "presentation", "dropped frames"],
                      cases=rows)
        (result / "report.json").write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
        sums = "".join(f"{sha(p.read_bytes())}  {p.name}\n" for p in sorted(result.iterdir()))
        (result / "SHA256SUMS").write_text(sums)
        print(result, sha(sums.encode()))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sdk", type=Path, required=True)
    args = parser.parse_args()
    os.umask(0o077)
    test(args.sdk)
