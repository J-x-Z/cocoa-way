"""Validate one Coast v1 stdout. DXGI return times are not GPU or display times."""
import argparse
from itertools import accumulate
import json
from pathlib import Path
import re

if __package__:
    from .frames import quantiles, rates, sections
else:
    from frames import quantiles, rates, sections


PIXELS = 960 * 540
BYTES = PIXELS * 4
WARMUP = 60
US = r"([0-9]{1,19}\.[0-9]{3})"
CSV = "frame,frame_us,draw_us,readback_us,present_us,present_hr,rgba8_fnv1a64,different_from_first_pixel"
ROW = re.compile(r"([0-9]+)," + (US + ",") * 4 + r"0x00000000,([0-9a-f]{16})?,([0-9]+)?")
SOFTWARE = re.compile(r"llvmpipe|lavapipe|softpipe|SwiftShader|Basic Render|Basic Display|"
                      r"Software Rasterizer|WARP", re.I)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def ns(us):
    # %.3f microseconds already encode whole nanoseconds.
    return int(us.replace(".", ""))


def device(take, *, warp):
    driver = "warp" if warp else "hardware"
    take(f"create={driver} hr=0x00000000")
    name, vendor, product, luid, flags, level = take(
        r'adapter="([^"]+)" vendor=([0-9a-f]{4,8}) device=([0-9a-f]{4,8}) luid=([0-9a-f]{16}) '
        r'flags=(0x[0-9a-f]{1,8}) feature_level=(0xb000|0xa100|0xa000)')
    software = bool(int(flags, 16) & 2)
    known = (int(vendor, 16), int(product, 16)) == (0x1414, 0x8c)
    if warp:
        require(name.strip() and known and software, "expected the Microsoft software adapter")
        prefix = "driver=warp warp_fallback=0 dxgi_software=1 software_hint=1 software=yes "
    else:
        require(name.strip() and not software and not SOFTWARE.search(name) and not known,
                "software or empty adapter")
        prefix = "driver=hardware warp_fallback=0 dxgi_software=0 software_hint=0 software=not_reported "
    version, hr = take(
        prefix + r"dxgi_driver_version=(?:([0-9]+(?:\.[0-9]+){3})|unknown version_hr=(0x[0-9a-f]{8}))")
    if version:
        require(0 < max(map(int, version.split("."))) <= 65535, "invalid driver version")
    return dict(name=name, vendor=vendor, device=product, luid=luid, flags=flags, feature_level=level,
                driver=driver, software="yes" if warp else "not_reported", dxgi_driver_version=version, version_hr=hr)


def timings(frame_ns, calls):
    # Row 0 starts before the first message pump; it is not a return-to-return gap.
    points = list(accumulate(frame_ns))
    first = points[:WARMUP]
    if len(points) >= WARMUP + 2:
        gaps = sections(points, warmup=WARMUP)
    else:
        gaps = dict(all=rates(points) if len(points) > 1 else None,
                    warmup_frames=len(first), steady=None)
    gaps["warmup"] = rates(first) if len(first) > 1 else None
    return dict(start_to_first_return_ns=points[0], dxgi_return=gaps,
                present_call_ns=dict(all=quantiles(calls), warmup=quantiles(calls[:WARMUP]),
                                     steady=quantiles(calls[WARMUP:]) if len(calls) > WARMUP else None))


def parse(raw: str) -> dict:
    """The hardware-only gate, including when the guest requested auto."""
    return _parse(raw, warp=False)


def parse_warp(raw: str) -> dict:
    """Software-only compatibility control. Never used for hardware acceptance."""
    return _parse(raw, warp=True)


def _parse(raw: str, *, warp: bool) -> dict:
    lines = iter(enumerate(raw.removeprefix("\ufeff").splitlines(), 1))

    def take(pattern, profile=None):
        number, line = next(lines, (0, ""))
        # D3DCompile can return a diagnostics blob even on success.
        if profile and line.startswith(f"compiler={profile} "):
            number, line = next(lines, (0, ""))
            while number and (not line.strip() or line.startswith(("scene.hlsl(", "warning "))):
                number, line = next(lines, (0, ""))
        match = re.fullmatch(pattern, line)
        if not match:
            expected = "S_OK frame" if pattern is ROW else pattern.split("=")[0]
            raise ValueError(f"line {number or 'EOF'}: expected {expected} record")
        return match.groups()

    arch, count, sync, every, request = take(
        r"scene=coast-v1 arch=(arm64|x86_64) size=960x540 period=960 frames=([0-9]+) "
        r"sync=([01]) sample_every=([0-9]+) request=" + ("(warp)" if warp else "(hardware|auto)"))
    count, sync, every = int(count), int(sync), int(every)
    require(1 <= count <= 100000 and every <= 100000, "invalid frame count or sample stride")
    process, native = take(r"wow64_process_machine=(unknown|0x[0-9a-f]{4}) native_machine=(unknown|0x[0-9a-f]{4})")
    require((process == "unknown") == (native == "unknown"), "incomplete machine pair")
    target, = take(r"target=(offscreen|swapchain)")
    offscreen = target == "offscreen"
    require(not offscreen or (every and not sync), "invalid offscreen settings")
    adapter = device(take, warp=warp)
    shaders = {}
    for profile in ("vs_4_0", "ps_4_0"):
        duration, = take(f"compile={profile} hr=0x00000000 us=" + US)
        size, = take(rf"shader={profile} bytecode=([1-9][0-9]*) create_hr=0x00000000", profile)
        shaders[profile] = dict(compile_us=float(duration), bytecode=int(size))
    hz, = take(rf"qpc_hz=([1-9][0-9]*) readback_bytes_per_sample={BYTES}")

    mode = "validation" if every else "performance"
    out = dict(scene="coast-v1", arch=arch, wow64_process_machine=process, native_machine=native,
               target=target, mode=mode, size=[960, 540], period=960, frames=count, sync=sync,
               sample_every=every, request=request, adapter=adapter, shaders=shaders, qpc_hz=int(hz),
               present_calls=0 if offscreen else count, dxgi_return=None, present_call_ns=None,
               scope="offscreen readback only" if offscreen else
                     "DXGI Present return only; not GPU completion, display time or dropped frames")
    frames, calls, checks = [], [], []
    samples, positions = 0, {}
    if not offscreen:
        take(CSV)
    for i in range(count):
        sampled = every and (i % every == 0 or i == count - 1)
        if offscreen:
            if not sampled:
                continue
            digest, different = take(rf"pixel={i} hash=([0-9a-f]{{16}}) nonuniform=([0-9]+)")
        else:
            index, interval, draw, read, call, digest, different = take(ROW)
            require(index == str(i), f"missing or reordered frame {i}")
            frame, draw, read, call = map(ns, (interval, draw, read, call))
            # Each of the four QPC durations is rounded independently to 1 ns.
            require(frame > 0 and draw + read + call <= frame + 2, f"invalid timing at {i}")
            frames.append(frame)
            calls.append(call)
            if not sampled:
                require(not (read or digest or different), f"unexpected readback at {i}")
                continue
        require(digest and different and 0 < int(different) < PIXELS, f"invalid pixel sample at {i}")
        # scene.hlsl: ridge(phase * 2) repeats and mirrors every 480 frames.
        position = abs(i % 480 - 240)
        require(positions.setdefault(digest, position) == position, f"repeated pixels at {i}")
        samples += 1
        if samples <= 3 or i == count - 1:
            checks.append([i, digest, int(different)])

    totals = f"samples={samples} readback_bytes={samples * BYTES}"
    out["pixels"] = dict(samples=samples, readback_bytes=samples * BYTES,
                         distinct_hashes=len(positions), checks=checks)
    if offscreen:
        take(f"reason=complete draws={count} {totals} present_calls=0")
    else:
        elapsed, = take(f"reason=complete attempted_present={count} present_ok={count} {totals} elapsed_us=" + US)
        require(2 * abs(sum(frames) - ns(elapsed)) <= count + 1, "elapsed time mismatch")
        summary = take("frame_us_p50=" + US + " p95=" + US + " p99=" + US + " mode=" + mode)
        # Unlike the return series, the C summary includes loop start -> return 0.
        original = quantiles(frames)
        require(list(map(ns, summary)) == [original[q] for q in ("p50", "p95", "p99")],
                "source percentiles mismatch")
        out.update(timings(frames, calls))
    take("exit=0")
    require(next(lines, None) is None, "trailing or mixed receipts")
    return out


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("log", type=Path)
    args = cli.parse_args()
    try:
        data = args.log.read_bytes()
        raw = data.decode("utf-16" if data.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig")
        print(json.dumps(parse(raw), separators=(",", ":")))
    except (OSError, ValueError) as error:
        cli.error(str(error))
