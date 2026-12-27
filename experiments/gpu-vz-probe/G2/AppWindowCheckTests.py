import unittest

from AppWindowCheck import CUBE, guest_clock, key_responses, profile, viewer
from Renderer.AppWindow import matched

BRIDGE = "c" * 64
LOG = f"""G2_ICD_FORCED driver=/usr/share/vulkan/icd.d/virtio_icd.json
G2_APP_PORTS 4
{BRIDGE}  bridge
{CUBE}  /usr/bin/vkcube
G2_APP_UID 61191
Local US keymap and four VirtIO port permissions OK.
CW_VIEWER_DEMAND 1
CW_PANEL_MODE 1920 1080 1 74973
CW_PANEL_PACING 74973
Selected GPU 0: Virtio-GPU Venus (Apple M99 Pro)
CW_VIEWER_CURSOR 1 2
CW_VKCUBE 5 5 96 89 88 86 13128 56500000 13338 13338 40015
G2_ICD_GUEST_RESULT exit=0
"""
EVENTS = [dict(event="g2_app_accepted", ports=4), dict(event="g2_app_exit", status=0),
          dict(event="g2_app_released"), dict(event="g2_guest_stopped")]


class Check(unittest.TestCase):
    def test_reuse_does_not_mean_newly_displayed_content(self):
        self.assertEqual(viewer(LOG, EVENTS, BRIDGE)["retained"], 0)
        self.assertEqual(viewer(LOG + "CW_CUBE_RETAINED 9\n", EVENTS, BRIDGE)["retained"], 9)
        with self.assertRaises(ValueError):
            viewer(LOG + "CW_CUBE_RETAINED 11\n", EVENTS, BRIDGE)

    def test_correlate_the_guest_by_ordinal_not_by_the_host_clock(self):
        raw = ("a" * 64 + "  g2-pacing.so\nG2_PACE_END frames=3 paced=1\n"
               "G2_PCS 1:1:2:3:70 2:71:73:74:98 3:102:105:109:130\n"
               "CW_GUEST_IMAGE 3:20 4:89 5:120\nCW_GUEST_INPUT" +
               "".join(f" {i}:{i+36}" for i in range(1, 46)) + "\n")
        response = [dict(base=3, first=5, visible=5, sent=1234567)]
        times = guest_clock(raw, True, response, 3)
        self.assertEqual(times["samples"], [dict(dispatch_to_image=42, acquire_to_image=18, lead=1)])
        self.assertFalse(guest_clock(raw.replace("paced=1", "paced=0").replace(":3:70 ", ":3:0 ")
                                    .replace(":98 ", ":0 ").replace(":130\n", ":0\n"), False, response, 3)["paced"])
        for bad in (raw.replace("4:89", "4:99"), raw.replace("42:78", "41:78"),
                    raw.replace("3:20", "3:90"), raw.replace("3:102", "3:97"),
                    raw.replace("5:120", "5:90"), raw.replace("paced=1", "paced=0")):
            with self.assertRaises(ValueError):
                guest_clock(bad, True, response, 3)

    def test_input_probe_requires_matching_edges_contours_and_presented_order(self):
        raw = "".join(f"CW_CUBE_KEY {i} {5*i+1} {5*i+2} {5*i+3} "
                      f"{5*i+1} {5*i+2} {5*i+3} {5*i+4} 540 5 8\n" for i in range(48))
        out = key_responses(raw, 233)
        self.assertEqual(out["first_not_shown"], 48)
        self.assertEqual(out["sent_to_shown"]["p95"], 2)
        for bad in (raw[:-24], raw + raw, raw.replace("540 5 8", "540 5 0"),
                    raw.replace("540 5 8", "540 1 8"), raw.replace("1 2 3 4 ", "1 2 3 3 "),
                    raw.replace("0 1 2 3 ", "0 1 3 2 ")):
            with self.assertRaises(ValueError):
                key_responses(bad, 233)
        with self.assertRaises(ValueError):
            key_responses(raw, 232)

    def test_hd_is_rendered_at_explicit_fitted_window_extent(self):
        raw = LOG + "CW_CUBE_TARGET 1100 619\nCW_CUBE_EXTENT 1920 1080\n"
        self.assertEqual(viewer(raw, EVENTS, BRIDGE, hd=True)["window_pixels"], [1100, 619])
        for bad in (LOG, raw.replace("1100 619", "800 600"), raw.replace("1920 1080", "640 360")):
            with self.assertRaises(ValueError):
                viewer(bad, EVENTS, BRIDGE, hd=True)
        with self.assertRaises(ValueError):
            viewer(raw, EVENTS, BRIDGE)

    def test_first_present_budget_counts_both_startup_paths(self):
        shell = LOG + "CW_CUBE_SHELL 1 20\nCW_CUBE_OPEN 1 15 50 10 70\n"
        self.assertEqual(viewer(shell, EVENTS, BRIDGE)["opening_us"]["shell"], 20)
        with self.assertRaises(ValueError):
            viewer(shell.replace("SHELL 1", "SHELL 0"), EVENTS, BRIDGE)
        for mode in [0, 1]:
            for first, valid in [(130, True), (100, mode == 1), (50, False)]:
                log = LOG + f"CW_CUBE_OPEN {mode} 30 70 20 {first}\n"
                if valid:
                    self.assertEqual(viewer(log, EVENTS, BRIDGE)["opening_us"]["first"], first)
                else:
                    with self.assertRaises(ValueError):
                        viewer(log, EVENTS, BRIDGE)

    def test_transfer_series_is_complete_and_matches_the_summary(self):
        s = "CW_SHM_PAYLOAD 56542720\n"
        for stage in ["read", "queue", "compare", "pack", "transfer"]:
            n = 95 if stage in ("compare", "pack") else 96
            s += f"CW_SHM_STAGE {stage} {n} {n*100} 100 100 100 100\n"
        for b in range(6):
            s += f"CW_SHM_TRANSFER_NS {b}" + " 100"*16 + "\n"
        self.assertEqual(profile(s, 96, 5376, True)["transfer_ns"], [100] * 96)
        for bad in (s.replace("transfer 96", "transfer 95"), s.replace("NS 1", "NS 0"),
                    s.replace("NS 1 100", "NS 1 101"), s.replace("56542720", "1")):
            with self.assertRaises(ValueError):
                profile(bad, 96, 5376, True)

    def test_exact_kit_without_extra_lanes(self):
        app = dict(requires_approval=True, clipboard=False, command="cocoa-way-bridge app /absolute/program",
                   pacing_option="--paced")
        kit = dict(version=1, protocol="CWT1", guest="linux-aarch64", host="macos-arm64",
                   guest_mode="run-virtio", gtk_fixture=False, app=app)
        self.assertTrue(matched(kit))
        for change in (dict(version=True), dict(guest="linux-x64"), dict(gtk_fixture=0), dict(app=None),
                       dict(app=dict(app, requires_approval=False)), dict(app=dict(app, clipboard=True)),
                       dict(app=dict(app, command="other")), dict(app=dict(app, pacing_option=None))):
            self.assertFalse(matched(kit | change))

    def test_frame_and_input_evidence(self):
        self.assertEqual(viewer(LOG, EVENTS, BRIDGE)["shown"], 88)
        for source, bad in (("61191", "0"), ("Apple M99 Pro", "llvmpipe"), ("74973", "0"), ("5 5", "5 4"),
                            ("PACING 74973", "PACING 60000"), (" 88 86 ", " 6 6 "), (" 86 ", " 89 "), ("56500000", "0"),
                            ("40015", "200"), (CUBE, BRIDGE), ("exit=0", "exit=1")):
            with self.subTest(source=source), self.assertRaises(ValueError):
                viewer(LOG.replace(source, bad), EVENTS, BRIDGE)
        for suffix in ("VK_ERROR_DEVICE_LOST", "CW_VKCUBE 5", "CW_PANEL_MODE 1"):
            with self.assertRaises(ValueError):
                viewer(LOG + suffix, EVENTS, BRIDGE)

    def test_release_before_stop_and_successful_wait(self):
        accept, done, release, stop = EVENTS
        for events in ([accept, done, stop], [accept, done, stop, release], [accept, done, release],
                       [dict(accept, ports=5), done, release, stop],
                       [accept, dict(done, status=False), release, stop],
                       [accept, dict(done, status=256), release, stop]):
            with self.assertRaises(ValueError):
                viewer(LOG, events, BRIDGE)

    def test_slot_must_be_the_only_live_map_and_match_its_guest_notice(self):
        log = LOG.replace("56500000", "5376") + "G2_APP_SLOT resource=2 bytes=1048576\n"
        alloc = dict(event="g2_venus_map_callback", bytes=1<<20, serial=1, success=True)
        bind = dict(event="g2_app_slot_bound", bytes=1<<20, resource=2, type=3)
        unmap = dict(event="g2_venus_unmap_callback", serial=1)
        def run(middle, raw=log):
            return viewer(raw, EVENTS[:1]+middle+EVENTS[1:], BRIDGE, slot=True)

        good = [alloc, bind, unmap]
        self.assertEqual(run(good)["slot"]["resource"], 2)
        for middle in ([bind, alloc, unmap], [alloc, alloc, bind, unmap], [alloc, bind],
                       [alloc, dict(bind, type=1), unmap], [alloc, dict(bind, resource=1), unmap],
                       [alloc, dict(bind, bytes=1), unmap], [alloc, bind, dict(unmap, serial=2)]):
            with self.assertRaises(ValueError):
                run(middle)
        for raw in (LOG, log.replace("5376", "5375"), log.replace("1048576", "1"),
                    log.replace("resource=2", "resource=0"), log+"G2_APP_SLOT"):
            with self.assertRaises(ValueError):
                run(good, raw)
        with self.assertRaises(ValueError):
            viewer(log, EVENTS, BRIDGE)
