"""Synthetic FEX receipts only. No VM, executable, workspace or evidence writes."""
from pathlib import Path
import unittest
from unittest.mock import patch

import FexCheck as check


ROOT = "/run/g2-x64.AbcD1234"
PREFIX = "/tmp/cwpe.12345aBcDe"
MODEL = "Apple M99 Pro"
GPU = f"Virtio-GPU Venus ({MODEL})"
FD = "/proc/377/fd/16 -> /dev/dri/renderD128"
END = "G2_ICD_GUEST_RESULT exit=0"


def buffer_trial(route):
    mesa = route == "mesa"
    mode = "x86_mesa" if mesa else "thunk"
    folder = ROOT + ("/fex-vk-mesa-26.2.8" if mesa else "/fex-vk")
    loader = folder + "/x64/libvulkan.so.1"
    maps = [ROOT + "/fex-play/bin/FEX", loader, folder + "/probe-x86_64"]
    caps = []
    if mesa:
        maps.append(folder + "/x64/libvulkan_virtio.so")
    else:
        maps.extend([folder + "/host/libvulkan-host.so", "/usr/lib/libvulkan.so.1.4.363",
                     "/usr/lib/libvulkan_virtio.so"])
        missing = {"fillModeNonSolid", "geometryStreams", "transformFeedback"}
        caps.append("CW_VK_D3D_BASE api=1.4.343 " +
                    " ".join(f"{key}={int(key not in missing)}" for key in check.D3D_BASE))
    return "\n".join([
        f"G2_FEX_VK route={route} kernel=arch", f"CW_VK_ENTRY arch=x86_64 library={loader}",
        f"CW_VK_GPU id=22 vendor=4203 type=1 name={GPU} driver=venus info=Mesa 26.2.8",
        *caps, "CW_VK_SUBMITTED", "CW_VK_READBACK submit=1 fence=1 words=4096 guard=32 fnv=9187d5c5",
        *("CW_VK_MAP " + m for m in maps), "CW_VK_FD " + FD,
        f"CW_FEX_VK_PASS mode={mode} driver=22 queue_submit=1 fence=1 bytes=16384 fnv=9187d5c5",
        f"G2_FEX_DONE route={route} uid=61191", END,
    ])


DEVICE = (f"[CW-solid] device={GPU} driver=venus api=4211031 api_ok=1 graphics=1 push_ok=1 "
          "push_bytes=256 guest_match=1 missing_all=fillModeNonSolid fillModeNonSolid=0 geometryShader=1 "
          "shaderCullDistance=1 transformFeedback=0 geometryStreams=0 depthClipEnable=1 "
          "feature_level=none decision=solid-only")
TRACE = [
    "DXVK: v3.1.1-veneer-3dbfdaa7-cw-coast-solid-v1", DEVICE, DEVICE, "[CW-ref] async OFF",
    "[CW-solid] research only: SOLID triangle VS/PS; feature_level=none; no stream output",
    "[CW-solid] vk_recorded=121 expected=121 fault=0",
]


def receipt(solid):
    scene = "coast-solid-v1" if solid else "coast-v1"
    yield f"scene={scene} arch=x86_64 size=960x540 period=960 frames=121 sync=0 sample_every=60 request=hardware"
    yield "wow64_process_machine=0x0000 native_machine=0x8664"
    yield "target=offscreen"
    yield "create=" + (scene if solid else "hardware") + " hr=0x00000000"
    if solid:
        for guard in ("wireframe", "stream_output", "so_stats"):
            yield f"coast_guard={guard} hr=0x887a0004"
    yield (f'adapter="{GPU}" vendor=106b device=0001 luid=000000001234abcd flags=0x0 '
           "feature_level=" + ("none" if solid else "0xa000"))
    yield ("driver=hardware warp_fallback=0 dxgi_software=0 software_hint=0 software=not_reported "
           "dxgi_driver_version=unknown version_hr=0x80004005")
    for profile in ("vs_4_0", "ps_4_0"):
        yield f"compile={profile} hr=0x00000000 us=31.125"
        yield f"shader={profile} bytecode=240 create_hr=0x00000000"
    yield "qpc_hz=10000000 readback_bytes_per_sample=2073600"
    if solid:
        yield "coast_guard=vk_draw_count expected=121 hr=0x00000000"
    for i in (0, 60, 120):
        yield f"pixel={i} hash={i + 1:016x} nonuniform=512345"
    yield "reason=complete draws=121 samples=3 readback_bytes=6220800 present_calls=0"
    yield "exit=0"


def scene_trial(route):
    solid = route == "solid"
    exe, digest = check.SOLID[0] if solid else check.COAST[-1]
    dll = "/wine/lib/wine/x86_64-windows/" if route == "wine" else "/app/"
    unix = PREFIX + "/wine/lib/wine/x86_64-unix/"
    maps = [PREFIX + "/app/cw-scene.exe", PREFIX + dll + "dxgi.dll", PREFIX + dll + "d3d11.dll",
            unix + "winevulkan.so", PREFIX + "/root/lib/x86_64-linux-gnu/libvulkan.so.1",
            ROOT + "/fex-pe-dxvk/host/libvulkan-host.so", "/usr/lib/libvulkan.so.1.4.363",
            "/usr/lib/libvulkan_virtio.so"]
    rows = [f"G2_FEX_VK route={route} kernel=arch", f"CW_SCENE_INPUT {digest}  /host/.build/play/{exe}",
            *check.SOLID_GUEST, "CW_SCENE_BACKEND " + route]
    if solid:
        for (_, sha), name in zip(check.SOLID, ("cw-scene.exe", "d3d11.dll", "dxgi.dll"), strict=True):
            rows.append(f"CW_SOLID_FILE {sha}  {PREFIX}/app/{name}")
    rows.extend(["CW_PE_MAP " + PREFIX + "/wine/bin/wineserver", "CW_PE_MAP " + ROOT + "/fex-play/bin/FEX",
                 "CW_PE_LAUNCH loader=" + unix + "wine", "CW_SCENE_FD " + FD])
    rows.extend("CW_SCENE_MAP " + m for m in maps)
    rows.extend("CW_CST " + line for line in receipt(solid))
    if solid:
        rows.extend("CW_SOLID_LOG " + line for line in TRACE)
        rows.append("CW_COAST_SOLID_OBSERVED profile=restricted feature_level=none wine=11.0 "
                    "draws=121 samples=3 present=0 mode=thunk")
    else:
        rows.append(f"CW_PE_SCENE_PASS backend={route} wine=11.0 draws=121 samples=3 present=0 mode=thunk")
    rows.extend([f"G2_FEX_DONE route={route} uid=65534", END])
    return "\n".join("[  11.012340] bash[335]: " + line for line in rows)


@patch.dict("os.environ", G2_APPLE_GPU=MODEL)
class FexTests(unittest.TestCase):
    def invalid(self, route, raw, changes):
        parser = check.scene if route in check.SCENES else check.validate
        for old, new in changes:
            with self.subTest(route=route, old=old, new=new):
                self.assertIn(old, raw)
                with self.assertRaises(ValueError):
                    parser(raw.replace(old, new, 1), route)

    def test_thunk(self):
        raw = buffer_trial("thunk")
        result = check.validate(raw, "thunk")
        self.assertEqual(result["mode"], "thunk")
        self.assertEqual(result["caps"]["dxvk_2_6_missing"],
                         ["fillModeNonSolid", "transformFeedback", "geometryStreams"])
        self.invalid("thunk", raw, [("depthClamp=1 ", ""), ("CW_VK_D3D_BASE", "missing"),
                                   ("libvulkan-host.so", "other"), ("CW_VK_SUBMITTED", ""),
                                   ("fence=1", "fence=0"), (END, END + "\nCW_VK_FAIL"), (END, END + "1")])

    def test_mesa(self):
        raw = buffer_trial("mesa")
        result = check.validate(raw, "mesa")
        self.assertIsNone(result["caps"])
        self.assertEqual(result["mode"], "x86_mesa")
        self.invalid("mesa", raw, [("CW_VK_FD ", ""), ("libvulkan_virtio.so", "other"),
                                  ("words=4096", "words=0"), (END, END + "\nCW_VK_MAP /usr/lib/libvulkan.so.1"),
                                  (END, END + "\n" + END), (END, END + "\n" + check.OBSERVED)])

    def test_standard_scene(self):
        for route in ("coast", "wine", "veneer"):
            raw = scene_trial(route)
            self.assertTrue(check.scene(raw, route)["passed"])
            self.invalid(route, raw, [("CW_SCENE_FD ", ""), ("CW_CST pixel=60", "missing"),
                                      ("CW_SCENE_MAP " + PREFIX + "/app/cw-scene.exe", ""),
                                      ("present_calls=0", "present_calls=1"), ("exit=0", "exit=1"),
                                      ("warp_fallback=0", "warp_fallback=1"),
                                      (END, END + "\n" + check.OBSERVED)])

    def test_rejection_is_not_success(self):
        for route in ("veneer", "solid"):
            raw = scene_trial(route).split("CW_CST create=")[0]
            create = "hardware" if route == "veneer" else "coast-solid-v1"
            raw += (f"CW_CST create={create} hr=0x80004005\nCW_CST exit=1\n"
                    "CW_PE_FAIL scene status=1 live_vulkan_path=0 renderfd=0\nG2_ICD_GUEST_RESULT exit=1")
            result = check.scene(raw, route)
            self.assertFalse(result["passed"])
            self.assertEqual(result["creation_hresult"], "0x80004005")
            self.invalid(route, raw, [("RESULT exit=1", "RESULT exit=0"),
                                      ("CW_PE_FAIL", check.OBSERVED + "\nCW_PE_FAIL")])

    def test_solid(self):
        raw = scene_trial("solid")
        result = check.scene(raw, "solid")
        self.assertTrue(result["passed"])
        self.assertIsNone(result["report"]["feature_level"])
        self.assertIsNone(result["presentation"])
        self.assertEqual(result["report"]["venus"]["vk_recorded"], 121)
        warned = raw.replace("CW_CST shader=ps_4_0", "CW_CST compiler=ps_4_0 warning\nCW_CST shader=ps_4_0")
        self.assertEqual(check.scene(warned, "solid"), result)
        self.assertEqual([p[0] for p in result["report"]["pixels"]["checks"]], [0, 60, 120])
        self.invalid("solid", raw, [
            (check.SOLID[0][1], check.COAST[-1][1]), (check.SOLID[1][1], "0" * 64),
            (check.SOLID_GUEST[0], ""), ("CW_SCENE_FD ", ""), ("/app/dxgi.dll", "/other/dxgi.dll"),
            ("CW_PE_MAP " + ROOT, "CW_PE_MAP /run/g2-x64.different"), (DEVICE, ""),
            ("guest_match=1", "guest_match=0"), ("push_bytes=256", "push_bytes=128"),
            ("fillModeNonSolid=0", "fillModeNonSolid=1"), ("async OFF", "async ON"),
            ("cw-coast-solid-v1", "cw-ref"), ("feature_level=none", "feature_level=0xa000"),
            ("hr=0x887a0004", "hr=0x00000000"), ("coast_guard=so_stats", "missing"),
            ("vk_recorded=121", "vk_recorded=120"), ("fault=0", "fault=1"),
            ("pixel=60", "pixel=0"), ("nonuniform=512345", "nonuniform=518400"),
            ("readback_bytes=6220800", "readback_bytes=0"), ("present_calls=0", "present_calls=1"),
            ("CW_COAST_SOLID_OBSERVED", "CW_PE_SCENE_PASS"), (END, END + "\nCW_PE_DXVK_PASS"),
            ("mode=thunk", "mode=thunk-fake"), (FD, FD + ".other"),
            (END, END + "\nCW_SOLID_LOG [CW-solid] unsupported: wireframe"),
        ])
        with self.assertRaisesRegex(ValueError, "static"):
            check.scene(raw.replace("000000000000003d", "0000000000000001")
                        .replace("0000000000000079", "0000000000000001"), "solid")

    def test_solid_compiler_import_is_not_an_alternate_renderer(self):
        base = scene_trial("solid")
        before = check.SOLID_GUEST[0] + "\n" + check.SOLID_GUEST[2] + "\n"
        self.assertTrue(check.scene(before + base, "solid")["passed"])
        with self.assertRaisesRegex(ValueError, "ICD"):
            check.scene("0" * 64 + before[64:] + base, "solid")
        lib = PREFIX + "/wine/lib/wine/x86_64-windows/"
        raw = base + "\nCW_SCENE_MAP " + lib + "wined3d.dll\n"
        self.assertTrue(check.scene(raw, "solid")["report"]["wine_compiler_dependency_mapped"])
        for extra in ["/tmp/wined3d.dll", lib + "D3D11.DLL", lib + "dxgi.dll",
                      PREFIX + "/app/wined3d.dll", lib.replace(PREFIX, "/tmp/cwpe.other") + "wined3d.dll"]:
            with self.subTest(extra), self.assertRaisesRegex(ValueError, "mixed SOLID"):
                check.scene(raw + "CW_SCENE_MAP " + extra + "\n", "solid")
        with self.assertRaises(ValueError):
            check.scene(raw.replace("vk_recorded=121", "vk_recorded=0"), "solid")

    def test_solid_needs_kk_even_with_good_guest(self):
        for job in (dict(renderer="MoltenVK"), dict(renderer="VeeMoltenVK"),
                    dict(renderer=None, requested_renderer="VeeMoltenVK")):
            with self.subTest(job=job), patch.object(check, "files", return_value=[]), \
                 patch.object(check, "verify_run", return_value=(None, None, None, None, job)), \
                 self.assertRaisesRegex(ValueError, "KosmicKrisp"):
                check.check(Path("."), "123", "solid")


if __name__ == "__main__":
    unittest.main()
