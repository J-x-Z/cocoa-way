"""Verify a translated x86-64 buffer probe or a Coast trial, not WSI readiness."""
import argparse
import hashlib
import json
from pathlib import Path
import re

from Games.coast import PIXELS, US, parse
from Games.fex.kit import COAST, files, PROFILES, ROUTES, SCENES, SOLID
from Paths import apple_gpu, worktree_root
from VenusGraphicsCheck import host_events
from VenusGraphicsReceipt import verify_run
from VenusSessionCheck import lifecycle, require, verify_job

# Unconditional features in DXVK v2.6 D3D11DeviceFeatures. These are necessary
# but not sufficient: report only known exclusions, never promise FL support.
D3D_BASE = (
    "depthBiasClamp depthClamp dualSrcBlend fillModeNonSolid fullDrawIndexUint32 geometryShader "
    "imageCubeArray independentBlend multiViewport occlusionQueryPrecise sampleRateShading "
    "shaderClipDistance shaderCullDistance shaderImageGatherExtended textureCompressionBC "
    "samplerMirrorClampToEdge shaderDemoteToHelperInvocation transformFeedback geometryStreams"
).split()

# Guest-side loader/ICD of the original KK veneer trial (237), not proof of KK.
SOLID_GUEST = (
    "1750a1025414936d30b9a10e6d243e2d12fe125c87f90ab1231dd6fc5593cfaa  /usr/share/vulkan/icd.d/virtio_icd.json",
    "bb66ec897125e9b07734bdc42e98732a0a4d329b389f9ab78a838bd76ecfcf32  /usr/lib/libvulkan.so.1",
    "5d8bc95a37949dfe35b731b1aa4ccb72ee16dd15409ae7234e9612b5a760921f  /usr/lib/libvulkan_virtio.so",
)
OBSERVED = ("CW_COAST_SOLID_OBSERVED profile=restricted feature_level=none wine=11.0 "
            "draws=121 samples=3 present=0 mode=thunk")


def _solid_trace(raw, prefix):
    expected = [f"{digest}  {prefix}/app/{name}" for (_, digest), name in
                zip(SOLID, ("cw-scene.exe", "d3d11.dll", "dxgi.dll"), strict=True)]
    # Both the ICD launcher and the PE preflight hash the driver and manifest.
    require(re.findall(r"CW_SOLID_FILE ([^\r\n]+)", raw) == expected, "SOLID binary mismatch")
    for row in SOLID_GUEST:
        digest, path = row.split("  ")
        observed = re.findall(r"(?m)(?<!\S)(\S+)  " + re.escape(path) + r"\r?$", raw)
        require(observed == [digest] or (path != "/usr/lib/libvulkan.so.1" and observed == [digest, digest]),
                "SOLID ICD mismatch")
    trace = re.findall(r"CW_SOLID_LOG ([^\r\n]+)", raw)
    device = [s for s in trace if s.startswith("[CW-solid] device=")]
    require(len(device) >= 2 and len(set(device)) == 1, "missing or changed SOLID device checks")
    match = re.fullmatch(
        rf"\[CW-solid\] device=Virtio-GPU Venus \({re.escape(apple_gpu())}\) driver=venus api=([1-9]\d{{0,9}}) "
        r"api_ok=(?:1|true) graphics=(?:1|true) push_ok=(?:1|true) push_bytes=([1-9]\d{0,9}) "
        r"guest_match=(?:1|true) missing_all=fillModeNonSolid fillModeNonSolid=0 geometryShader=1 "
        r"shaderCullDistance=1 transformFeedback=0 geometryStreams=0 depthClipEnable=1 "
        r"feature_level=none decision=solid-only", device[0])
    require(match and (1 << 22) <= int(match[1]) < (2 << 22) and int(match[2]) >= 128,
            "wrong SOLID Venus fingerprint")
    # The DLL can initialize options more than once; never allow mixed versions,
    # async ON, device rejection, unexpected guards, or a second draw counter.
    version = "DXVK: v3.1.1-veneer-3dbfdaa7-cw-coast-solid-v1"
    off = "[CW-ref] async OFF"
    private = "[CW-solid] research only: SOLID triangle VS/PS; feature_level=none; no stream output"
    other = [s for s in trace if s not in (device[0], version, off)]
    require(version in trace and off in trace and len(other) == 2 and other[0] == private and
            re.fullmatch(r"\[CW-solid\] vk_recorded=121 expected=121 fault=(?:0|false)", other[1]) and
            trace[-1] == other[1] and not re.search(r"\[CW-ref\] async ON|\[CW-solid\] (?:unsupported|refus)"
                                                  r"|decision=reject|DelayLoadFailureHook", raw),
            "incomplete or contradictory SOLID trace")
    return dict(api=int(match[1]), push_bytes=int(match[2]), checks=len(device),
                vk_recorded=121, async_pipelines=False)


def _solid_report(stdout):
    # The private creation and guard lines are not a standard Coast/FL receipt.
    lines = iter(stdout)

    def take(pattern, profile=None):
        line = next(lines, "")
        # Like the stock reader, permit Wine diagnostics only at this shader.
        if profile and line.startswith(f"compiler={profile} "):
            line = next(lines, None)
            while line is not None and (not line.strip() or line.startswith(("scene.hlsl(", "warning "))):
                line = next(lines, None)
        match = re.fullmatch(pattern, line or "")
        require(match, "bad SOLID receipt: " + pattern.split("=")[0])
        return match

    take("scene=coast-solid-v1 arch=x86_64 size=960x540 period=960 frames=121 sync=0 sample_every=60 request=hardware")
    take("wow64_process_machine=0x0000 native_machine=0x8664")
    take("target=offscreen")
    take("create=coast-solid-v1 hr=0x00000000")
    for guard in ("wireframe", "stream_output", "so_stats"):
        take("coast_guard=" + guard + " hr=0x887a0004")
    take(rf'adapter="Virtio-GPU Venus \({re.escape(apple_gpu())}\)" vendor=106b device=[0-9a-f]{{4,8}} '
         r'luid=[0-9a-f]{16} flags=0x0 feature_level=none')
    take(r"driver=hardware warp_fallback=0 dxgi_software=0 software_hint=0 software=not_reported "
         r"dxgi_driver_version=(?:\d+(?:\.\d+){3}|unknown version_hr=0x[0-9a-f]{8})")
    for profile in ("vs_4_0", "ps_4_0"):
        take(f"compile={profile} hr=0x00000000 us=" + US)
        take(rf"shader={profile} bytecode=[1-9]\d* create_hr=0x00000000", profile)
    take(r"qpc_hz=[1-9]\d* readback_bytes_per_sample=2073600")
    take("coast_guard=vk_draw_count expected=121 hr=0x00000000")
    samples = []
    for i in (0, 60, 120):
        pixel = take(r"pixel=%d hash=([0-9a-f]{16}) nonuniform=([1-9]\d{0,5})" % i)
        require(int(pixel[2]) < PIXELS, "invalid SOLID nonuniform count")
        samples.append([i, pixel[1], int(pixel[2])])
    require(len({s[1] for s in samples}) >= 2, "static SOLID pixels")
    take("reason=complete draws=121 samples=3 readback_bytes=6220800 present_calls=0")
    take("exit=0")
    require(next(lines, None) is None, "trailing SOLID output")
    return dict(scene="coast-solid-v1", profile="restricted", feature_level=None, target="offscreen",
                frames=121, sample_every=60, present_calls=0, arch="x86_64",
                pixels=dict(samples=3, readback_bytes=6220800, checks=samples))


def capabilities(raw):
    rows = re.findall(r"CW_VK_D3D_BASE\b([^\n\r]*)", raw)
    require(len(rows) == 1, "expected a single capability sample")
    fields = rows[0].split()
    require(len(fields) == len(D3D_BASE) + 1 and re.fullmatch(r"api=\d+\.\d+\.\d+", fields[0]),
            "invalid feature list")
    missing = []
    for name, field in zip(D3D_BASE, fields[1:]):
        require(field in (name + "=1", name + "=0"), "unexpected feature or value: " + field)
        if field.endswith("=0"):
            missing.append(name)
    return dict(api=fields[0][4:], dxvk_2_6_missing=missing)


def _only(raw, marker):
    # Ignore the serial console's journal prefix, not a conflicting result or suffix.
    return re.findall(r"\b" + marker.split()[0] + r"[^\n\r]*", raw) == [marker]


def validate(raw, route):
    require(route in ROUTES, "unrecognized FEX input")
    mode = "x86_mesa" if route == "mesa" else "thunk"
    device = f"Virtio-GPU Venus ({apple_gpu()})"
    markers = [f"G2_FEX_VK route={route} kernel=", "CW_VK_ENTRY arch=x86_64 library=",
               f"CW_VK_GPU id=22 vendor=4203 type=1 name={device} driver=venus info=Mesa ",
               "CW_VK_SUBMITTED", "CW_VK_READBACK submit=1 fence=1 words=4096 guard=32 fnv=9187d5c5",
               "CW_VK_FD ", f"CW_FEX_VK_PASS mode={mode} driver=22 queue_submit=1 fence=1 bytes=16384 fnv=9187d5c5",
               f"G2_FEX_DONE route={route} uid=61191", "G2_ICD_GUEST_RESULT exit=0"]
    require(not re.search(r"CW_(FEX_)?VK_FAIL|CW_SCENE_INPUT|CW_COAST_SOLID_OBSERVED|CW_PE_SCENE_PASS", raw)
            and raw.count("G2_FEX_VK route=") == 1 and all(_only(raw, markers[i]) for i in (3, 4, 6, 7, 8)),
            "failed guest probe")
    require(all(raw.count(s) == 1 for s in markers) and
            [raw.index(s) for s in markers] == sorted(raw.index(s) for s in markers), "bad readback evidence")
    require(re.search(r"CW_VK_FD /proc/\d+/fd/\d+ -> /dev/dri/renderD128(?=[\r\n]|$)", raw), "missing GPU FD")
    entry, = re.findall(r"CW_VK_ENTRY arch=x86_64 library=(\S+)", raw)
    mesa = route == "mesa"
    kit = "fex-vk-mesa-26.2.8" if mesa else "fex-vk"
    base = r"(/run/g2-x64\.[a-zA-Z0-9]{8})/(" + re.escape(kit) + r")/x64/libvulkan\.so\.1"
    match = re.fullmatch(base, entry)
    require(match, "unexpected loader")
    prefix, test = match.groups()
    folder = prefix + "/" + test
    maps = set(re.findall(r"CW_VK_MAP (\S+)", raw))
    require({prefix + "/fex-play/bin/FEX", folder + "/probe-x86_64", entry} <= maps, "missing ELF mapping")
    if mesa:
        require(folder + "/x64/libvulkan_virtio.so" in maps and
                not any(x.startswith("/usr/lib/libvulkan") or x.endswith("libvulkan-host.so") for x in maps),
                "mixed Mesa route")
    else:
        require({folder + "/host/libvulkan-host.so", "/usr/lib/libvulkan_virtio.so"} <= maps and
                any(x.startswith("/usr/lib/libvulkan.so.1") for x in maps), "missing Vulkan thunk/loader")
    version, = re.findall(re.escape(markers[2]) + r"(\S+)", raw)
    return dict(mode=mode, mesa=version, device=device, readback_bytes=16384,
                fnv="9187d5c5", presentation=None, caps=None if mesa else capabilities(raw))


def scene(raw, route):
    require(route in SCENES, "unknown scene")
    solid = route == "solid"
    exe, digest = SOLID[0] if solid else COAST[-1]
    require(raw.count("CW_SCENE_INPUT ") == 1 and "CW_SCENE_INPUT " + digest + " " in raw,
            "wrong Coast PE")
    require(raw.count("G2_ICD_GUEST_RESULT ") == raw.count("G2_FEX_VK route=") ==
            raw.count("G2_FEX_VK route=" + route + " ") == 1
            and re.findall(r"CW_SCENE_BACKEND (\S+)", raw) == [route],
            "mixed or truncated boot")
    if solid:
        require(_only(raw, f"CW_SCENE_INPUT {digest}  /host/.build/play/{exe}") and
                not re.search(r"CW_PE_(?:SCENE|DXVK)_PASS|CW_FEX_VK_PASS", raw), "mixed SOLID scene")
    else:
        require("CW_COAST_SOLID_OBSERVED" not in raw and "CW_SOLID_" not in raw, "mixed standard scene")
    stdout = re.findall(r"CW_CST ([^\n\r]*)", raw)
    if "CW_PE_FAIL " in raw:
        require("G2_FEX_DONE " not in raw and "CW_PE_SCENE_PASS" not in raw and "CW_COAST_SOLID_OBSERVED" not in raw and
                re.search(r"G2_ICD_GUEST_RESULT exit=[1-9]\d*\b", raw), "contradictory failure")
        reason, = re.findall(r"CW_PE_FAIL ([^\r\n]+)", raw)
        create = "create=coast-solid-v1 hr=" if solid else "create=hardware hr="
        hresult = next((s[len(create):] for s in stdout if s.startswith(create)), None)
        dxvk = "D3D11InternalCreateDevice: Minimum required feature level D3D_FEATURE_LEVEL_10_0 not supported"
        return dict(passed=False, failure=reason, creation_hresult=hresult,
                    dxvk_min_feature_rejected=dxvk in raw, presentation=None, metrics=None)

    success = OBSERVED if solid else f"CW_PE_SCENE_PASS backend={route} wine=11.0 draws=121 samples=3 present=0 mode=thunk"
    done = f"G2_FEX_DONE route={route} uid=65534"
    exit_ok = "G2_ICD_GUEST_RESULT exit=0"
    require(all(_only(raw, m) for m in (success, done, exit_ok)) and
            raw.index(success) < raw.index(done) < raw.index(exit_ok), "incomplete scene markers")
    require(re.search(r"CW_SCENE_FD /proc/\d+/fd/\d+ -> /dev/dri/renderD128(?=[\r\n]|$)", raw), "no live GPU FD")
    prefix, = re.findall(r"CW_PE_MAP (/tmp/cwpe\.\w+)/wine/bin/wineserver\b", raw)
    kit, = re.findall(r"CW_PE_MAP (/run/g2-x64\.\w+)/fex-play/bin/FEX\b", raw)
    maps = set(re.findall(r"CW_SCENE_MAP (\S+)", raw))
    dll = "/wine/lib/wine/x86_64-windows" if route == "wine" else "/app"
    expected = {prefix + suffix for suffix in ("/app/cw-scene.exe", dll + "/d3d11.dll", dll + "/dxgi.dll",
                                               "/wine/lib/wine/x86_64-unix/winevulkan.so",
                                               "/root/lib/x86_64-linux-gnu/libvulkan.so.1")}
    require(expected | {"/usr/lib/libvulkan_virtio.so", kit + "/fex-pe-dxvk/host/libvulkan-host.so"} <= maps
            and any(m.startswith("/usr/lib/libvulkan.so.1") for m in maps), "unconfirmed Wine/Venus path")
    if solid:
        # The pinned Wine 11 d3dcompiler_47 imports wined3d even with native
        # D3D11/DXGI overrides. Only allow that library inside the same prefix.
        compiler_dependency = prefix + "/wine/lib/wine/x86_64-windows/wined3d.dll"
        modules = {m for m in maps if m.lower().endswith(
            ("/dxgi.dll", "/d3d11.dll", "/cw-scene.exe", "/wined3d.dll"))}
        require(raw.count("CW_SCENE_FD ") == 1 and raw.index("CW_SOLID_LOG ") < raw.index(success) and
                re.findall(r"CW_PE_LAUNCH loader=(\S+)", raw) == [prefix + "/wine/lib/wine/x86_64-unix/wine"] and
                modules - {compiler_dependency}
                == {prefix + "/app/" + f for f in ("dxgi.dll", "d3d11.dll", "cw-scene.exe")},
                "mixed SOLID runtime")
        report = _solid_report(stdout)
        report["venus"] = _solid_trace(raw, prefix)
        report["wine_compiler_dependency_mapped"] = compiler_dependency in modules
        return dict(passed=True, report=report, presentation=None, metrics=None)
    report = parse("\n".join(stdout))
    require(report["arch"] == "x86_64" and report["frames"] == 121 and report["sample_every"] == 60
            and report["target"] == "offscreen" and report["request"] == "hardware", "wrong scene settings")
    return dict(passed=True, report=report, presentation=None)


def check(root, trial, route):
    require(re.fullmatch(r"[0-9]{3}", trial), "expected three-digit trial")
    ns = f"metal-vz-graphics-fex-{route}-{trial}"
    names = files(root, route)
    log, job_file, manifest, attempt, job = verify_run(
        root, ns, "run" + trial, "venus-graphics",
        {"G2/Renderer/GuestBoundary.swift", "G2/Renderer/Shim.c", *("G2/" + n for n in names)},
        allow_rejection=route in SCENES)
    failure = job["renderer"] is None
    requested = job.get("requested_renderer", job["renderer"])
    require(requested in ("MoltenVK", "KosmicKrisp", "VeeMoltenVK"), "unknown host renderer")
    if route == "solid":
        require(requested == "KosmicKrisp" and (failure or job["renderer"] == requested),
                "SOLID requires the KosmicKrisp host receipt")
    verify_job(job, job["renderer"])
    raw = log.read_text(errors="replace")
    require(all(raw.count(n + ": OK") == 1 for n in names), "guest input hashes not verified")
    probe = scene(raw, route) if route in SCENES else validate(raw, route)
    require(failure == (probe.get("passed") is False), "inconsistent scene failure")
    events = host_events(raw)
    if probe.get("passed") is False:
        # A normal VM exit with no draws is not a graphics pass.
        host, = (e for e in events if e["event"] == "g2_venus_summary")
        require(host["renderer_closed"] and host["native_closes"] == host["native_opens"]
                and all(not host[k] for k in ("maps", "pins", "resources", "aliases")), "failed teardown")
    else:
        host = lifecycle(events, fex=True, pe_scene=route in SCENES)
    result = dict(namespace=ns, renderer=job["renderer"], requested_renderer=job.get("requested_renderer"),
                  probe=probe, host=host,
                  hashes={f.name: hashlib.sha256(f.read_bytes()).hexdigest()
                          for f in (log, job_file, manifest, attempt, Path(__file__), root / "VenusSessionCheck.py",
                                    root / "Games/coast.py", root / "VenusGraphicsReceipt.py")})
    output = root / "evidence" / ns / ("fex-rejected.json" if failure else "fex.json")
    with output.open("x") as file:
        json.dump(result, file, indent=2)
    print(output)
    if probe.get("passed") is False:
        raise SystemExit("Guest scene did not complete: " + probe["failure"])


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("trial")
    cli.add_argument("route", choices=PROFILES)
    args = cli.parse_args()
    check(worktree_root(str(Path(__file__).resolve().parent)), args.trial, args.route)
