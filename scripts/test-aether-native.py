"""Run the optional Surface SDK against local native controls on Apple silicon."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import stat
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
QA = ROOT / "target/asc-qa"
SOURCE = ROOT / "tests/surface/sdk"
WAYLAND_SOURCE = ROOT / "tests/aether/wayland.c"
SURFACE = json.loads((ROOT / "native/aether-pins.json").read_bytes())["surface"]
WAYLAND_PINS = (SURFACE["wayland-motion"], *SURFACE["motion-comparisons"])
EXTENDED = ("e1c54d6", *WAYLAND_PINS)  # ABI 1 alone does not imply ASCReceipt or ADELTA_BATCH.
SAMPLE_PIN = "0353894e74e06978505ff09983e77caddea03622192a61e8f1ae1ca6dfbd57bc"
MODULES = ("commit", "transport", "surface", "delta")
CASES = ("initial", "edge", "stripe", "unmap")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def bounded(path):
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or info.st_size > 8 * 1024 * 1024:
        raise ValueError(f"not a bounded regular file: {path}")
    return path.read_bytes()


def checked(path, digest):
    data = bounded(path)
    if sha(data) != digest:
        raise ValueError(f"SHA-256 mismatch: {path}")
    return data


def snapshot(sdk, samples, tmp):
    """Only the verified bytes, never the source include/library paths, reach clang."""
    manifest = bounded(sdk / "sdk.json")
    digest = sha(manifest)
    pins = [key for key, value in SURFACE["manifests"].items() if value == digest]
    if len(pins) != 1:
        raise ValueError(f"SHA-256 mismatch: {sdk / 'sdk.json'}")
    pin = pins[0]
    meta = json.loads(manifest)
    build = {f"include/a{m}.h" for m in MODULES} | {f"lib/libaether_{m}.a" for m in MODULES}
    if pin in WAYLAND_PINS:
        # Full SDKs identify the host by system/arch, not by platform or a git revision.
        build.update({"include/awayland.h", "protocols/wayland/protocol.h",
                      "lib/libaether_wayland.a", "lib/libaether_wayland_protocol.a"})
        compatible = (meta["schema"] == "aether.surface.sdk.v1"
                      and (meta["system"], meta["arch"]) == ("Darwin", "aarch64")
                      and (set(MODULES) | {"wayland", "wayland_protocol"}) <= set(meta["archives"])
                      and build <= set(meta["files"]))
        expected = set()
        for path in sdk.rglob("*"):
            if path.is_symlink():
                raise ValueError(f"unexpected SDK symlink: {path}")
            if not path.is_dir() and path != sdk / "sdk.json":
                expected.add(path.relative_to(sdk).as_posix())
    else:
        expected = build | {"LICENSE", "examples/commit.ap"}
        expected.update(f"examples/{m}.c" for m in MODULES if m != "commit")
        compatible = (meta["schema"] == "aether.surface.pin.v1"
                      and meta["commit"].startswith(pin) and meta["platform"] == SURFACE["platform"]
                      and set(meta["runtime"]) == set(MODULES))
    if not compatible or meta["abi"] != SURFACE["abi"] or set(meta["files"]) != expected:
        raise ValueError("unsupported SDK inventory or ABI")
    for rel, digest in meta["files"].items():
        data = checked(sdk / rel, digest)
        if rel in build:
            dst = tmp / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            dst.write_bytes(data)

    lines = checked(samples / "SHA256SUMS", SAMPLE_PIN).decode("ascii").splitlines()
    files = {name: digest for digest, name in (line.split("  ") for line in lines)}
    if len(files) != len(lines) or set(files) != {"report.json"} | {
            f"{case}.{ext}" for case in CASES for ext in ("bin", "apr")}:
        raise ValueError("unexpected reverse sample inventory")
    payloads = {name: checked(samples / name, digest) for name, digest in files.items()}
    for case in CASES:
        body = payloads[case + ".bin"]
        if not 72 <= len(body) <= 1096 or payloads[case + ".apr"][56:] != body:
            raise ValueError(f"wrong compact payload for {case}")
        (tmp / (case + ".bin")).write_bytes(body)
    return dict(pin=pin, sdk_sha256=sha(manifest), commit=meta.get("commit"), sdk_files=len(expected),
                schema=meta["schema"], compiler_sha256=meta.get("compiler_sha256", meta["compiler"]),
                samples_sha256=SAMPLE_PIN, sample_files=len(files))


def measure(sdk, samples, modes, allowed_pins=None):
    with tempfile.TemporaryDirectory(dir=QA) as folder:
        tmp = Path(folder)
        pins = snapshot(sdk, samples, tmp)
        if allowed_pins is not None and pins["pin"] not in allowed_pins:
            raise ValueError(f"expected one of {allowed_pins}, got {pins['pin']} from {sdk}")
        env = dict(PATH="/usr/bin:/bin:/usr/sbin:/sbin", HOME=folder, TMPDIR=folder,
                   CLANG_MODULE_CACHE_PATH=str(tmp / "modules"), LC_ALL="C")

        def command(*args):
            return subprocess.run(args, cwd=tmp, env=env, check=True, timeout=300,
                                  stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                  text=True).stdout.strip()

        cc = "/usr/bin/clang"
        flags = ["-std=c11", "-O3", "-arch", "arm64", "-fno-modules",
                 "-Wall", "-Wextra", "-Werror", "-Iinclude"]
        if pins["pin"] in EXTENDED:
            flags.append("-DCW_SDK_EXTENSIONS=1")
        sources = [SOURCE / f for f in ("main.c", "receiver.c", "delta.c")]
        hashes = {p.name: sha(p.read_bytes()) for p in [Path(__file__), SOURCE / "qa.h", *sources]}
        modules = MODULES
        wayland = pins["pin"] in WAYLAND_PINS and any(modes)
        if wayland:
            # Reuse the existing paired timer and keep the original Surface tests intact.
            wayland_hash = sha(WAYLAND_SOURCE.read_bytes())
            command(cc, *flags, "-Dmain=surface_main", "-c", sources[0], "-o", "surface.o")
            sources = ["surface.o", *sources[1:], WAYLAND_SOURCE]
            flags.append("-Iprotocols/wayland")
            modules += ("wayland_protocol", "wayland")
        command(cc, *flags, *sources, *(f"lib/libaether_{m}.a" for m in modules), "-o", "qa")
        common = dict(
            pins=pins, sources=hashes, chip=command("/usr/sbin/sysctl", "-n", "machdep.cpu.brand_string"),
            macos=command("/usr/sbin/sysctl", "-n", "kern.osproductversion"),
            compiler=command(cc, "--version").splitlines()[0], flags=flags,
            binary_sha256=sha((tmp / "qa").read_bytes()),
            scope="One process, one benchmark thread, native C vs static SDK. No affinity claim.",
            timing="Uptime raw ns/op; nearest-rank P50/P95/P99 of paired alternating warm batches.",
            bytes="Packet lengths in memory. Native counters cover explicit pixel copies only; "
                  "SDK uses ATR stats and post-ACK TX + RX ADelta stats. No hidden copy estimates.",
            not_measured=["IPC", "VM", "wakeups", "frame drops", "presentation", "GPU",
                          "power", "kernel copies", "metadata copies", "memory bandwidth"])
        if wayland:
            common["wayland_source_sha256"] = wayland_hash
        reports = []
        for opt_in in modes:
            output = command("./qa", *(case + ".bin" for case in CASES),
                             *(["--opt-in"] if opt_in else []))
            rows = [json.loads(line) for line in output.splitlines()]
            results = {r.pop("case"): r for r in rows}
            expected = {"receiver", "asc", "asurf", "atr", "full", "dirty", "repeat", "negotiation"}
            if wayland and opt_in:
                expected.add("wayland")
                expected.update(f"wayland_{n}" for n in (1, 8, 32, 64))
            if len(rows) != len(expected) or set(results) != expected:
                raise ValueError("incomplete conformance or timing output")
            features = results.pop("negotiation")
            features.update(opt_in=opt_in, prepared=results["receiver"]["prepared"])
            reports.append(dict(common, features=features, results=results))
        return reports


def run(sdk, samples, compare_sdk=None, opt_in=False):
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        raise ValueError("requires native macOS arm64")
    if (QA.resolve() != QA or not QA.parent.is_dir() or
            QA.parent.stat().st_dev == Path("/").stat().st_dev):
        raise ValueError("requires an external, non-symlinked target directory")
    QA.mkdir(mode=0o700, exist_ok=True)
    if QA.stat().st_uid != os.getuid() or QA.stat().st_mode & 0o077:
        raise ValueError("asc-qa must be private to the current owner")
    if compare_sdk:
        reports = measure(sdk, samples, [False], [SURFACE["default"]])
        remaining = set(EXTENDED)
        for candidate in compare_sdk:
            pair = measure(candidate, samples, [False, True], remaining)
            remaining.remove(pair[0]["pins"]["pin"])
            if reports[0]["sources"] != pair[0]["sources"]:
                raise ValueError("benchmark sources changed between builds")
            reports.extend(pair)
    else:
        reports = measure(sdk, samples, [opt_in])
    folder = Path(tempfile.mkdtemp(dir=QA, prefix="run-"))
    for report in reports:
        name = report["pins"]["pin"] + ("-opt-in" if report["features"]["opt_in"] else "")
        result = folder / (name + ".json" if compare_sdk else "report.json")
        data = (json.dumps(report, indent=2, sort_keys=True) + "\n").encode()
        result.write_bytes(data)
        print(result, sha(data))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sdk", type=Path, required=True)
    parser.add_argument("--samples", type=Path, required=True)
    options = parser.add_mutually_exclusive_group()
    options.add_argument("--compare-sdk", type=Path, action="append",
                         help="compare default --sdk with an extended SDK, off then on; "
                              "repeat for extended pinned SDKs")
    options.add_argument("--opt-in", action="store_true",
                         help="request prepared ASC and negotiated ADL1 batch when available, "
                              "plus motion comparisons on Wayland-enabled builds")
    args = parser.parse_args()
    os.umask(0o077)
    run(args.sdk, args.samples, args.compare_sdk, args.opt_in)
