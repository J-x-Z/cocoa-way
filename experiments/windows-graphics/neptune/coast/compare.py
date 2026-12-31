"""Read-only Coast-v1 RGBA8 comparison. No renderer or VM is invoked.

    python3 -I -B -S compare.py [reference_dir candidate_dir] [--json]
    python3 -I -B -S compare.py a/60.rgba other.rgba
    python3 -I -B -S compare.py A B --logs control.log npt2.log

Exit 0: valid, byte-identical samples. 1: different pixels. 2: invalid evidence.
Raw pixels alone identify neither the renderer nor the input shaders.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import sys


BUILD = Path(__file__).resolve().parents[4] / "target/neptune-coast-build"
WIDTH, HEIGHT = 960, 540
PIXELS = WIDTH * HEIGHT
SIZE = PIXELS * 4
FRAMES = (0, 60, 120)
CHANNELS = "RGBA"


def default_pair(build):
    def only(mode):
        found = [p for p in build.glob(mode + "-*") if p.is_dir()]
        if len(found) != 1:
            raise ValueError(f"expected one {mode}-* directory in {build}; pass two paths")
        return found[0]
    return only("control"), only("npt2")


def read_file(path, size=None):
    """Bound reads even for a growing file; return the opened file's identity."""
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW), "rb") as f:
        before = os.fstat(f.fileno())
        if not stat.S_ISREG(before.st_mode):
            raise ValueError(f"not a regular file: {path}")
        if size is not None and before.st_size != size:
            raise ValueError(f"{path}: expected {size} bytes, got {before.st_size}")
        if size is None and before.st_size > 1 << 20:
            raise ValueError(f"log exceeds 1 MiB: {path}")
        data = f.read(before.st_size + 1)
        after = os.fstat(f.fileno())
        if (len(data) != before.st_size or before.st_size != after.st_size
                or before.st_mtime_ns != after.st_mtime_ns or before.st_ctime_ns != after.st_ctime_ns):
            raise ValueError(f"file changed while reading: {path}")
    return data, (before.st_dev, before.st_ino)


def fnv1a64(data):
    h = 14695981039346656037
    for byte in data:
        h = ((h ^ byte) * 1099511628211) & 0xffffffffffffffff
    return f"{h:016x}"


def fingerprint(data):
    # Native word equality compares four bytes at a time; hashes stay in file order.
    pixels = memoryview(data).cast("I")
    first = pixels[0]
    return {
        "sha256": hashlib.sha256(data).hexdigest(),
        "fnv1a64": fnv1a64(data),
        "nonuniform": sum(pixel != first for pixel in pixels),
    }


def pixel_line(frame, sample):
    return f"pixel={frame} hash={sample['fnv1a64']} nonuniform={sample['nonuniform']}"


def difference(a, b):
    """Absolute differences in original byte order. No swizzles or tolerances."""
    if len(a) != len(b) or not a or len(a) % 4:
        raise ValueError("expected equal-sized nonempty RGBA buffers")
    changed = [0] * 4
    total = [0] * 4
    peak = [0] * 4
    different = 0
    first = None
    if a != b:
        pairs = zip(memoryview(a).cast("I"), memoryview(b).cast("I"))
        for index, (left, right) in enumerate(pairs):
            if left == right:
                continue
            different += 1
            offset = index * 4
            if first is None:
                first = {"x": index % WIDTH, "y": index // WIDTH,
                         "reference": list(a[offset:offset + 4]),
                         "candidate": list(b[offset:offset + 4])}
            for c in range(4):
                delta = abs(a[offset + c] - b[offset + c])
                changed[c] += delta != 0
                total[c] += delta
                peak[c] = max(peak[c], delta)
    return {
        "different_pixels": different,
        "first_difference": first,
        "channels": {
            name: {"changed": changed[i], "max_abs": peak[i], "sum_abs": total[i],
                   "mean_abs": total[i] / (len(a) // 4)}
            for i, name in enumerate(CHANNELS)
        },
    }


def check_log(path, directory, mode, samples):
    """Check a single coast.m stdout capture, not merely a list of hash strings."""
    lines = read_file(path)[0].decode("utf-8").splitlines()

    def one(prefix):
        matches = [line for line in lines if line.startswith(prefix)]
        if len(matches) != 1:
            raise ValueError(f"{path}: expected one {prefix} record")
        return matches[0]

    if (one("scene=") != "scene=coast-v1 arch=arm64 size=960x540 period=960 frames=121 "
            "sync=0 sample_every=60 request=hardware"
            or one("reason=") != "reason=complete draws=121 samples=3 readback_bytes=6220800 present_calls=0"
            or one("exit=") != "exit=0"):
        raise ValueError(f"{path}: incompatible or incomplete Coast run")
    target = re.fullmatch(r"target=offscreen backend=dxmt mode=(control|npt2) abi=(\d+) output=(.+)",
                          one("target="))
    if not target or target[1] != mode or Path(target[3]).resolve() != directory.resolve():
        raise ValueError(f"{path}: wrong mode or output directory")
    if [line for line in lines if line.startswith("pixel=")] != [
            pixel_line(frame, sample) for frame, sample in zip(FRAMES, samples)]:
        raise ValueError(f"{path}: pixel records do not match the files")
    shaders = {}
    for stage in ("vs_4_0", "ps_4_0"):
        match = re.fullmatch(r"input=(\w+) bytecode=(\d+) sha256=([0-9a-f]{64})",
                             one("input=" + stage + " "))
        if not match or not 0 < int(match[2]) <= 65536:
            raise ValueError(f"{path}: invalid {stage} record")
        shaders[stage] = {"bytes": int(match[2]), "sha256": match[3]}
    return {"abi": int(target[2]), "shaders": shaders}


def compare(reference, candidate, logs=None):
    paths = (Path(reference), Path(candidate))
    if any(path.is_symlink() for path in paths):
        raise ValueError("expected two independent inputs, not symlinks")
    directories = all(path.is_dir() for path in paths)
    if directories:
        pairs = [(i, paths[0] / f"{i}.rgba", paths[1] / f"{i}.rgba") for i in FRAMES]
    elif all(path.suffix == ".rgba" and not path.is_dir() for path in paths):
        if logs:
            raise ValueError("--logs requires two sample directories")
        pairs = [(None, *paths)]
    else:
        raise ValueError("pass two sample directories or two .rgba files")

    rows = []
    seen = set()
    issues = []
    for frame, left, right in pairs:
        a, aid = read_file(left, SIZE)
        b, bid = read_file(right, SIZE)
        if aid == bid or aid in seen or bid in seen:
            raise ValueError(f"same file reused: {left} or {right}")
        seen.update((aid, bid))
        rows.append({"frame": frame, "reference": fingerprint(a), "candidate": fingerprint(b),
                     "difference": difference(a, b)})
        for side in ("reference", "candidate"):
            if not rows[-1][side]["nonuniform"]:
                issues.append(f"{side}: uniform pixels in {frame if directories else 'raw file'}")

    if directories:
        for side in ("reference", "candidate"):
            for key in ("sha256", "fnv1a64"):
                if len({row[side][key] for row in rows}) != len(FRAMES):
                    issues.append(f"{side}: repeated frame {key}")

    logged = None
    if logs:
        ref = check_log(logs[0], paths[0], "control", [r["reference"] for r in rows])
        other = check_log(logs[1], paths[1], "npt2", [r["candidate"] for r in rows])
        if ref != other:
            raise ValueError("logged shader inputs or ABI differ")
        logged = {"reference_mode": "control", "candidate_mode": "npt2", **ref}

    count = sum(r["difference"]["different_pixels"] for r in rows)
    return {
        "scope": "coast-v1-samples" if directories else "raw-file-pair",
        "reference": str(paths[0].resolve()), "candidate": str(paths[1].resolve()),
        "format": "RGBA8", "width": WIDTH, "height": HEIGHT, "bytes_per_frame": SIZE,
        "verified_log_inputs": logged, "frames": rows, "issues": issues,
        "different_pixels": count, "pixels_identical": count == 0,
        "status": "invalid" if issues else "different" if count else "identical",
    }


def show(report):
    for side in ("reference", "candidate"):
        print(f"{side}={report[side]}")
        for row in report["frames"]:
            sample = row[side]
            tag = row["frame"] if row["frame"] is not None else "raw"
            print(pixel_line(tag, sample), f"sha256={sample['sha256']}", sep="\n")
    for row in report["frames"]:
        diff = row["difference"]
        channels = " ".join(f"{c}={d['changed']}/{d['max_abs']}/{d['mean_abs']:.9f}"
                            for c, d in diff["channels"].items())
        tag = row["frame"] if row["frame"] is not None else "raw"
        print(f"frame={tag} different_pixels={diff['different_pixels']} changed/max/mean {channels}")
        if diff["first_difference"]:
            print("first_difference=" + json.dumps(diff["first_difference"], sort_keys=True))
    for issue in report["issues"]:
        print(f"invalid={issue}")
    sources = "matching-logged-dxbc" if report["verified_log_inputs"] else "unverified"
    print(f"scope={report['scope']} inputs={sources} pixels={report['status']} "
          f"different_pixels={report['different_pixels']}")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("paths", nargs="*", type=Path, metavar="PATH")
    parser.add_argument("--logs", nargs=2, type=Path, metavar=("CONTROL_LOG", "NPT2_LOG"))
    parser.add_argument("--json", action="store_true", help="emit a deterministic JSON report")
    args = parser.parse_args(argv)
    try:
        paths = args.paths or default_pair(BUILD)
        if len(paths) != 2:
            raise ValueError("expected exactly two paths")
        report = compare(*paths, logs=args.logs)
    except (OSError, ValueError) as error:
        if args.json:
            print(json.dumps({"status": "invalid", "error": str(error)}, sort_keys=True))
        else:
            print(f"invalid: {error}", file=sys.stderr)
        return 2
    if args.json:
        print(json.dumps(report, sort_keys=True, indent=2))
    else:
        show(report)
    return {"identical": 0, "different": 1, "invalid": 2}[report["status"]]


if __name__ == "__main__":
    sys.exit(main())
