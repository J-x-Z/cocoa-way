"""Read a closed record.py export. Success verifies WARP readbacks, not hardware or FPS."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

if __package__:
    from .Games import coast
else:
    if sys.flags.isolated or getattr(sys.flags, "safe_path", False):
        sys.path.insert(0, str(Path(__file__).resolve().parent))
    from Games import coast


# toolmedia/record.py CASES, independent of the host lab and any later performance cases.
HARDWARE = ("AHW", "XHW")
WARP = ("ASW", "XSW", "AOS", "XOS")
CASES = HARDWARE + WARP
REQUIRED = {"QA.LOG", "DISPLAY.TXT", "MEDIA.TXT", "NET.TXT"} | {
    tag + ext for tag in CASES for ext in (".LOG", ".ERR")
}
SHA = re.compile("[0-9a-f]{64}")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def unique(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, f"duplicate JSON key: {key}")
        result[key] = value
    return result


def read(path):
    require(not path.is_symlink() and path.is_file(), f"expected regular file: {path.name}")
    with path.open("rb") as stream:
        data = stream.read((1 << 20) + 1)
    require(len(data) <= 1 << 20, f"oversized record: {path.name}")
    return data


def check_qa(data, exits):
    # Localized Windows metadata is in the guest code page. Only the batch fields are ASCII.
    lines = data.splitlines()
    require(lines and lines[-1] == b"done" and lines.count(b"done") == 1, "incomplete QA.LOG")
    require([s for s in lines if s.startswith(b"arch=")] == [b"arch=ARM64"], "invalid QA arch")
    require(isinstance(exits, dict) and set(CASES) <= exits.keys(), "missing required exits")
    require(len({k.upper() for k in exits}) == len(exits), "ambiguous exit tags")
    seen = []
    for line in lines:
        name, _, value = line.partition(b"=")
        tag = name.strip().upper().decode("latin1")
        if tag in CASES:
            code = exits[tag]
            require(name == tag.encode() and type(code) is int and re.fullmatch(rb"-?[0-9]{1,10}", value)
                    and int(value) == code, f"{tag}: QA exit mismatch")
            seen.append(tag)
    require(tuple(seen) == CASES, "missing, duplicate or reordered QA cases")


def rejected(body, code):
    # scene.c rejects on either the DXGI flag or an adapter identity hint, even after S_OK.
    require(code == 1 and len(body) == 5 and body[0] == "create=hardware hr=0x00000000"
            and body[3] == "error=software_adapter_rejected"
            and re.fullmatch(r"device_removed_reason=0x[0-9a-f]{8}", body[4]),
            "invalid software rejection")
    match = re.fullmatch(
        r'adapter="([^"]*)" vendor=([0-9a-f]{4,8}) device=([0-9a-f]{4,8}) luid=([0-9a-f]{16}) '
        r'flags=(0x[0-9a-f]{1,8}) feature_level=(0xb000|0xa100|0xa000)', body[1])
    require(match, "missing rejected adapter")
    name, vendor, product, luid, flags, level = match.groups()
    flag = bool(int(flags, 16) & 2)
    hint = (int(vendor, 16), int(product, 16)) == (0x1414, 0x8c) or bool(coast.SOFTWARE.search(name))
    software = "yes" if flag else "suspected"
    prefix = (f"driver=hardware warp_fallback=0 dxgi_software={int(flag)} "
              f"software_hint={int(hint)} software={software} ")
    require((flag or hint) and re.fullmatch(prefix + r"dxgi_driver_version=(?:[0-9]+(?:\.[0-9]+){3}"
                                           r"|unknown version_hr=0x[0-9a-f]{8})", body[2]),
            "contradictory software rejection")
    return dict(reason="software_adapter_rejected", create_hr="0x00000000",
                device_removed_reason=body[4].split("=")[1],
                adapter=dict(name=name, vendor=vendor, device=product, luid=luid, flags=flags,
                             feature_level=level, software=software, software_hint=hint, dxgi_software=flag))


def failure(body, code):
    if any("software_adapter_rejected" in line for line in body):
        return rejected(body, code)
    require(body and not any(s.startswith(("scene=", "target=", "wow64_", "reason=complete"))
                             or (s.startswith("driver=") and not s.startswith("driver=hardware warp_fallback=0 "))
                             for s in body), "mixed hardware failure")
    if re.fullmatch(r"error=window win32=[0-9]+", body[0]):
        require(len(body) == 1 and code == 1, "invalid window failure")
        return dict(reason="window", error=body[0])
    creates = [s for s in body if s.startswith("create=")]
    require(len(creates) == 1 and re.fullmatch(r"create=hardware hr=0x[0-9a-f]{8}", body[0]),
            "missing hardware creation result")
    hr = body[0].split("hr=")[1]
    if int(hr, 16) & 0x80000000:
        require(len(body) == 1 and code == 1, "invalid creation failure")
        return dict(reason="create_failed", hr=hr)
    reasons = [s for s in body if s.startswith("reason=")]
    errors = [s for s in body if s.startswith("error=")]
    require(len(reasons) <= 1 and len(errors) <= 1, "ambiguous hardware failure")
    result = dict(reason="hardware_failed", create_hr=hr)
    if reasons:
        result["reason"] = reasons[0].split(" ", 1)[0][7:]
    if errors:
        result["error"] = errors[0]
        if not reasons:
            result["reason"] = errors[0][6:].split(" hr=", 1)[0]
    if re.fullmatch(r"device_removed_reason=0x[0-9a-f]{8}", body[-1]):
        result["device_removed_reason"] = body[-1].split("=")[1]
    return result


def parse_case(tag, code, data):
    arch = "arm64" if tag[0] == "A" else "x86_64"
    target = "offscreen" if tag.endswith("OS") else "swapchain"
    request = "warp" if tag in WARP else "hardware"
    raw = data.decode("utf-8-sig")
    lines = raw.splitlines()
    header = (f"scene=coast-v1 arch={arch} size=960x540 period=960 frames=121 sync=0 "
              f"sample_every=60 request={request}")
    require(len(lines) >= 5 and lines[0] == header and lines[2] == "target=" + target,
            "wrong scene, architecture, mode or target")
    machine = re.fullmatch(r"wow64_process_machine=(0x0000|0x8664) native_machine=0xaa64", lines[1])
    require(machine and (arch == "x86_64" or machine[1] == "0x0000"), "wrong machine")
    require(lines[-1] == f"exit={code}" and sum(s.startswith("exit=") for s in lines) == 1,
            "stdout exit mismatch")
    case = dict(arch=arch, request=request, target=target, native_machine="0xaa64",
                wow64_process_machine=machine[1], exit=code)
    if code:
        require(tag in HARDWARE, "WARP validation failed")
        return dict(case, status="failed", **failure(lines[3:-1], code))

    parsed = (coast.parse_warp if tag in WARP else coast.parse)(raw)
    pixels = parsed["pixels"]
    require(pixels["samples"] == pixels["distinct_hashes"] == 3
            and pixels["readback_bytes"] == 3 * coast.BYTES
            and [row[0] for row in pixels["checks"]] == [0, 60, 120], "incomplete samples")
    # Whitelist validation evidence; the shared parser also computes Present-return rates.
    return dict(case, status="passed", adapter=parsed["adapter"], pixels=pixels,
                present_calls=parsed["present_calls"])


def summarize(directory):
    directory = Path(directory)
    raw = read(directory / "results.json")
    meta = json.loads(raw, object_pairs_hook=unique)
    require(isinstance(meta, dict) and meta.get("kind") == "winarm-coast-results-v1"
            and type(meta.get("run")) is int and meta["run"] > 0, "invalid Coast manifest")
    for key in ("disk", "script"):
        require(isinstance(meta.get(key), str) and SHA.fullmatch(meta[key]), f"invalid {key} SHA-256")
    files = meta.get("files")
    require(isinstance(files, dict) and REQUIRED <= files.keys(), "missing required records")
    require(len({name.upper() for name in files}) == len(files), "ambiguous record names")
    logs = {}
    for name, pin in files.items():
        require(re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.-]*", name), "invalid record filename")
        data = read(directory / name)
        require(isinstance(pin, dict) and type(pin.get("bytes")) is int and len(data) == pin["bytes"]
                and sha256(data).hexdigest() == pin.get("sha256"), f"{name}: bytes/SHA-256 mismatch")
        if name in REQUIRED and name.endswith(".LOG"):
            logs[name] = data
    check_qa(logs["QA.LOG"], meta.get("exits"))
    cases = {}
    for tag in CASES:
        try:
            case = parse_case(tag, meta["exits"][tag], logs[tag + ".LOG"])
        except ValueError as error:
            raise ValueError(f"{tag}: {error}") from error
        stderr = files[tag + ".ERR"]
        cases[tag] = dict(case, log_sha256=files[tag + ".LOG"]["sha256"],
                          stderr=dict(bytes=stderr["bytes"], sha256=stderr["sha256"]))
    reference = cases["ASW"]["pixels"]
    for tag in WARP[1:]:
        require(cases[tag]["pixels"] == reference, f"{tag}: WARP readbacks differ from ASW")
    return dict(kind="windows-coast-run-v1", run=meta["run"], results_sha256=sha256(raw).hexdigest(),
                disk_sha256=meta["disk"], script_sha256=meta["script"], verified_files=len(files),
                cases=cases, hardware_passed=all(cases[k]["exit"] == 0 for k in HARDWARE),
                warp=dict(cases=list(WARP), readbacks_match=True, accelerated=False,
                          checks=reference["checks"], scope="RGBA8 FNV-1a64 and nonuniform counts only; "
                          "not raw pixel comparison, acceleration or frame rate"))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("results_dir", metavar="results-dir", type=Path)
    args = cli.parse_args()
    try:
        print(json.dumps(summarize(args.results_dir), sort_keys=True, allow_nan=False))
    except (OSError, ValueError) as error:
        print(json.dumps({"error": str(error)}))
        sys.exit(1)
