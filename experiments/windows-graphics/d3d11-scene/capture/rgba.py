"""Read-only Coast v1 / RGBA8 evidence. Run with python3 -IBS rgba.py:

  verify DIR STDOUT
  compare REF_DIR REF_STDOUT CAND_DIR CAND_STDOUT

JSON stdout. 0 = verified (and identical for compare), 1 = different, 2 = invalid.
A matching readback binds bytes to logged samples, not to a particular GPU or binary.
"""
import argparse
from hashlib import sha256
from itertools import permutations
import json
from math import ceil, floor, sqrt
from operator import sub
import os
from pathlib import Path
import re
import stat
import sys


WIDTH, HEIGHT = 960, 540
SIZE = WIDTH * HEIGHT * 4
FRAMES = (0, 60, 120)
RGBA = "RGBA"
CSV = "frame,frame_us,draw_us,readback_us,present_us,present_hr,rgba8_fnv1a64,different_from_first_pixel"
US = r"[0-9]{1,19}\.[0-9]{3}"
SAMPLE = r"([0-9a-f]{16})"
COUNT = r"([1-9][0-9]{0,5})"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def parse_log(data, directory=None):
    """Consume exactly one successful scene.c stdout or native Neptune coast.m stdout."""
    text = data.decode("utf-16" if data.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig")
    lines = text.splitlines()
    pos = 0

    def take(pattern):
        nonlocal pos
        line = lines[pos] if pos < len(lines) else ""
        pos += 1
        match = re.fullmatch(pattern, line)
        require(match, f"invalid or missing stdout record at line {pos}: expected {pattern[:28]}")
        return match.groups()

    arch, request = take(r"scene=coast-v1 arch=(arm64|x86_64) size=960x540 period=960 frames=121 "
                         r"sync=0 sample_every=60 request=(warp|hardware|auto)")
    info = dict(arch=arch, request=request, shaders={})
    if pos < len(lines) and lines[pos].startswith("input="):
        require((arch, request) == ("arm64", "hardware"), "wrong native Coast header")
        for stage in ("vs_4_0", "ps_4_0"):
            n, digest = take(rf"input={stage} bytecode=([1-9][0-9]*) sha256=([0-9a-f]{{64}})")
            require(32 <= int(n) <= 65536, "invalid DXBC length")
            info["shaders"][stage] = dict(bytes=int(n), sha256=digest)
        mode, abi, output = take(r"target=offscreen backend=dxmt mode=(control|npt2) abi=([0-9]+) output=(.+)")
        require(directory is not None and Path(output).resolve() == Path(directory).resolve(),
                "native output path mismatch")
        target = "offscreen"
        info.update(source="coast.m", mode=mode, abi=int(abi))
    else:
        process, native = take(r"wow64_process_machine=(0x[0-9a-f]{4}|unknown) native_machine=(0x[0-9a-f]{4}|unknown)")
        require((process == "unknown") == (native == "unknown"), "incomplete machine record")
        target, = take(r"target=(offscreen|swapchain)")
        driver = "warp" if request == "warp" else "hardware"
        take(f"create={driver} hr=0x00000000")
        name, vendor, product, flags = take(
            r'adapter="([^"]+)" vendor=([0-9a-f]{4,8}) device=([0-9a-f]{4,8}) luid=[0-9a-f]{16} '
            r'flags=(0x[0-9a-f]{1,8}) feature_level=0x(?:b000|a100|a000)')
        require(name.strip(), "empty adapter name")
        software = bool(int(flags, 16) & 2)
        basic = (int(vendor, 16), int(product, 16)) == (0x1414, 0x8c)
        if driver == "warp":
            require(basic and software, "expected Microsoft WARP")
            fields = "dxgi_software=1 software_hint=1 software=yes"
        else:
            require(not (software or basic or re.search(
                r"llvmpipe|lavapipe|softpipe|SwiftShader|Basic Render|Basic Display|Software Rasterizer|WARP",
                name, re.I)), "unexpected software adapter")
            fields = "dxgi_software=0 software_hint=0 software=not_reported"
        take(f"driver={driver} warp_fallback=0 {fields} "
             r"dxgi_driver_version=(?:[0-9]+(?:\.[0-9]+){3}|unknown version_hr=0x[0-9a-f]{8})")
        info.update(source="scene.c", driver=driver, adapter=name, vendor=vendor, device=product,
                    process_machine=process, native_machine=native)
        for stage in ("vs_4_0", "ps_4_0"):
            take(f"compile={stage} hr=0x00000000 us=" + US)
            if pos < len(lines) and lines[pos].startswith(f"compiler={stage} "):
                pos += 1
                while pos < len(lines) and (not lines[pos].strip() or lines[pos].startswith(("scene.hlsl(", "warning "))):
                    pos += 1
            n, = take(rf"shader={stage} bytecode=([1-9][0-9]*) create_hr=0x00000000")
            info["shaders"][stage] = dict(bytes=int(n))
        take(rf"qpc_hz=[1-9][0-9]* readback_bytes_per_sample={SIZE}")

    checks = []
    totals = f"samples=3 readback_bytes={3 * SIZE}"
    if target == "offscreen":
        for frame in FRAMES:
            checks.append(take(f"pixel={frame} hash={SAMPLE} nonuniform={COUNT}"))
        take(f"reason=complete draws=121 {totals} present_calls=0")
    else:
        take(CSV)
        def ns(value):
            return int(value.replace(".", ""))

        times = []
        for frame in range(121):
            suffix = f"{SAMPLE},{COUNT}" if frame in FRAMES else ","
            duration, draw, readback, present, *sample = take(f"{frame}," + f"({US})," * 4 + "0x00000000," + suffix)
            times.append(ns(duration))
            require(times[-1] > 0 and ns(draw) + ns(readback) + ns(present) <= times[-1] + 2,
                    f"invalid frame timing: {frame}")
            if sample:
                checks.append(sample)
            else:
                require(not ns(readback), f"unexpected readback: {frame}")
        elapsed, = take(f"reason=complete attempted_present=121 present_ok=121 {totals} elapsed_us=({US})")
        require(2 * abs(sum(times) - ns(elapsed)) <= 122, "duration mismatch")
        pct = take(f"frame_us_p50=({US}) p95=({US}) p99=({US}) mode=validation")
        times.sort()
        require(list(map(ns, pct)) == [times[(121 * q - 1) // 100] for q in (50, 95, 99)], "percentile mismatch")
    take("exit=0")
    require(pos == len(lines), "trailing or mixed stdout")
    require(len({h for h, _ in checks}) == 3 and all(int(n) < WIDTH * HEIGHT for _, n in checks),
            "repeated or invalid samples")
    return dict(info, target=target, log_sha256=sha256(data).hexdigest(),
                samples=[dict(frame=i, fnv1a64=h, nonuniform=int(n)) for i, (h, n) in zip(FRAMES, checks)])


def read_file(path, seen, size=None):
    flags = os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW
    with os.fdopen(os.open(path, flags), "rb") as f:
        st = os.fstat(f.fileno())
        identity = st.st_dev, st.st_ino
        require(stat.S_ISREG(st.st_mode) and identity not in seen, f"non-regular or reused input: {path}")
        seen.add(identity)
        if size is None:
            require(0 < st.st_size <= 1 << 20, f"invalid log length: {path}")
        else:
            require(st.st_size == size, f"{path}: expected {size} bytes, got {st.st_size}")
        data = f.read(st.st_size + 1)
        end = os.fstat(f.fileno())
        require(len(data) == st.st_size == end.st_size and st.st_mtime_ns == end.st_mtime_ns
                and st.st_ctime_ns == end.st_ctime_ns, f"file changed during read: {path}")
        return data


def fingerprint(data):
    require(len(data) == SIZE, f"expected {SIZE} packed RGBA bytes")
    h = 14695981039346656037
    for b in data:
        h = ((h ^ b) * 1099511628211) & 0xffffffffffffffff
    pixels = memoryview(data).cast("I")
    first = pixels[0]
    return dict(sha256=sha256(data).hexdigest(), fnv1a64=f"{h:016x}",
                nonuniform=sum(p != first for p in pixels))


def load_group(directory, log, seen):
    directory, log = Path(directory), Path(log)
    require(directory.is_dir() and not directory.is_symlink(), f"expected a directory: {directory}")
    info = parse_log(read_file(log, seen), directory)
    files = [p for p in directory.iterdir() if p.suffix.lower() == ".rgba"]
    names = {p.name.lower(): p for p in files}
    require(len(files) == 3 and set(names) == {f"{f}.rgba" for f in FRAMES},
            f"{directory}: expected only 0.rgba, 60.rgba, 120.rgba")
    frames = []
    group_hash = sha256()
    for record in info["samples"]:
        file = names[f"{record['frame']}.rgba"]
        data = read_file(file, seen, SIZE)
        actual = fingerprint(data)
        for key in ("fnv1a64", "nonuniform"):
            require(actual[key] == record[key], f"{file}: {key} {actual[key]} != logged {record[key]}")
        record.update(actual, file=file.name, bytes=len(data))
        group_hash.update(data)
        frames.append(data)
    return dict(directory=str(directory), log=str(log), rgba_sha256=group_hash.hexdigest(), **info), frames


EDGE_STEP = 16
REGIONS = {"full": (0, 1, 2, 3), "edge": (1, 3), "interior": (0, 2),
           "foreground": (2, 3), "foreground_edge": (3,), "foreground_interior": (2,)}


def regions(frame, reference):
    """Bit 1: fully visible road, from scene.hlsl pixel centers. Bit 0: reference edge."""
    require(frame in FRAMES and len(reference) == SIZE, "invalid Coast frame")
    mask = bytearray(WIDTH * HEIGHT)
    sway = abs((frame * 2 / 960 % 1) * 2 - 1) - 0.5
    for row in range(HEIGHT):
        y = (row + 0.5) / HEIGHT - 0.46
        if y * 30 < 1:
            continue
        # u <= 1.02, excluding sea/road blend. Invert the two projected bounds.
        center = sway * (0.95 - 1.7 * y)
        scale = HEIGHT * (0.025 + y)
        left = max(0, ceil(WIDTH / 2 - 0.5 + scale * (center - 1.02)))
        right = min(WIDTH, 1 + floor(WIDTH / 2 - 0.5 + scale * (center + 1.02)))
        start = row * WIDTH + left
        mask[start:start + right - left] = b"\x02" * (right - left)

    # Mark both endpoints, without treating the last/first columns as neighbours.
    for c in range(3):
        plane = reference[c::4]
        for i in range(WIDTH, len(plane)):
            if abs(plane[i] - plane[i - WIDTH]) >= EDGE_STEP:
                mask[i] |= 1
                mask[i - WIDTH] |= 1
        for start in range(0, len(plane), WIDTH):
            for i in range(start + 1, start + WIDTH):
                if abs(plane[i] - plane[i - 1]) >= EDGE_STEP:
                    mask[i] |= 1
                    mask[i - 1] |= 1
    return mask


def channel_order(pairs):
    """Score all 24 layouts using one common mapping for all three frames, never for acceptance."""
    cost = [[0] * 4 for _ in RGBA]
    for a, b in pairs:
        channels = [a[i::4] for i in range(4)]
        for i in range(4):
            candidate = b[i::4]
            for j, reference in enumerate(channels):
                if candidate != reference:
                    cost[i][j] += sum(map(abs, map(sub, candidate, reference)))
    scores = {"".join(RGBA[j] for j in order): sum(cost[i][j] for i, j in enumerate(order))
              for order in permutations(range(4))}
    best = min(scores, key=scores.get)
    return dict(best_candidate_layout=best, unique_best=list(scores.values()).count(scores[best]) == 1,
                identity_sum_abs=scores["RGBA"], bgra_sum_abs=scores["BGRA"], best_sum_abs=scores[best])


class Counts:
    def __init__(self):
        self.pixels = self.different = self.gt1 = self.gt8 = self.residual = 0
        self.changed = [0] * 4
        self.total = [0] * 4
        self.peak = [0] * 4
        self.square = [0] * 4

    def add_difference(self, a, b, offset):
        self.different += 1
        peak = 0
        for c in range(4):
            d = abs(a[offset + c] - b[offset + c])
            if d:
                self.changed[c] += 1
                self.total[c] += d
                self.square[c] += d*d
                self.peak[c] = max(self.peak[c], d)
                peak = max(peak, d)
        self.gt1 += peak > 1
        self.gt8 += peak > 8

    def merge(self, other):
        self.pixels += other.pixels
        self.different += other.different
        self.gt1 += other.gt1
        self.gt8 += other.gt8
        self.residual += other.residual
        for c in range(4):
            self.changed[c] += other.changed[c]
            self.total[c] += other.total[c]
            self.square[c] += other.square[c]
            self.peak[c] = max(self.peak[c], other.peak[c])

    def report(self):
        n = self.pixels
        channels = {name: dict(changed=self.changed[c], sum_abs=self.total[c], max_abs=self.peak[c],
                               mean_abs=self.total[c] / n if n else None,
                               rmse=sqrt(self.square[c] / n) if n else None)
                    for c, name in enumerate(RGBA)}
        return dict(pixels=n, different_pixels=self.different, gt1_pixels=self.gt1, gt8_pixels=self.gt8,
                    after_layout_different_pixels=self.residual, channels=channels)


def report_regions(buckets):
    result = {}
    for name, keys in REGIONS.items():
        merged = Counts()
        for k in keys:
            merged.merge(buckets[k])
        result[name] = merged.report()
    return result


def frame_stats(frame, a, b, layout, totals):
    mask = regions(frame, a)
    groups = [Counts() for _ in range(4)]
    for k, group in enumerate(groups):
        group.pixels = mask.count(k)
    first = None
    if a != b:
        left = memoryview(a).cast("I")
        right = memoryview(b).cast("I")
        for i, (p, q) in enumerate(zip(left, right)):
            if p != q:
                offset = i * 4
                groups[mask[i]].add_difference(a, b, offset)
                if first is None:
                    first = dict(x=i % WIDTH, y=i // WIDTH, reference=list(a[offset:offset+4]),
                                 candidate=list(b[offset:offset+4]))
    if layout == RGBA:
        for group in groups:
            group.residual = group.different
    else:
        aligned = bytearray(SIZE)
        for i, name in enumerate(layout):
            aligned[RGBA.index(name)::4] = b[i::4]
        if aligned != a:
            for i, (p, q) in enumerate(zip(memoryview(a).cast("I"), memoryview(aligned).cast("I"))):
                if p != q:
                    groups[mask[i]].residual += 1
    for total, group in zip(totals, groups):
        total.merge(group)
    return dict(frame=frame, first_difference=first, regions=report_regions(groups))


def analyze(reference, candidate):
    require(len(reference) == len(candidate) == 3 and
            all(len(a) == len(b) == SIZE for a, b in zip(reference, candidate)), "expected two packed triplets")
    order = channel_order(zip(reference, candidate))
    totals = [Counts() for _ in range(4)]
    rows = [frame_stats(i, a, b, order["best_candidate_layout"], totals)
            for i, a, b in zip(FRAMES, reference, candidate)]
    return dict(frames=rows, regions=report_regions(totals), channel_order=order,
                definitions=dict(foreground="scene.hlsl road: y*30 >= 1 and u <= 1.02 at pixel centers",
                                 edge=f"reference 4-neighbor max RGB step >= {EDGE_STEP}, both endpoints",
                                 interior="not an edge; not proof of a particular shading cause",
                                 gt="maximum absolute channel delta strictly above 1 or 8 code values",
                                 after_layout="diagnostic only: best common candidate layout by total absolute error"))


def verify(directory, log):
    info, _ = load_group(directory, log, set())
    return dict(status="verified", format="RGBA8", width=WIDTH, height=HEIGHT, input=info)


def compare(reference, reference_log, candidate, candidate_log):
    seen = set()
    left, a = load_group(reference, reference_log, seen)
    right, b = load_group(candidate, candidate_log, seen)
    return dict(status="identical" if a == b else "different", format="RGBA8", width=WIDTH, height=HEIGHT,
                reference=left, candidate=right, **analyze(a, b))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for command, names in (("verify", ["dir", "log"]), ("compare", ["ref_dir", "ref_log", "cand_dir", "cand_log"])):
        cmd = commands.add_parser(command)
        for name in names:
            cmd.add_argument(name, type=Path)
    args = parser.parse_args(argv)
    try:
        if args.command == "verify":
            result = verify(args.dir, args.log)
        else:
            result = compare(args.ref_dir, args.ref_log, args.cand_dir, args.cand_log)
    except (OSError, ValueError) as error:
        print(json.dumps(dict(status="invalid", error=str(error)), sort_keys=True))
        return 2
    print(json.dumps(result, sort_keys=True, allow_nan=False))
    return int(result["status"] == "different")


if __name__ == "__main__":
    sys.exit(main())
