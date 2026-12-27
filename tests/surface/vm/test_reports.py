"""Parser fixtures only; not measurement data."""
from io import StringIO
from pathlib import Path
import json
import re
import runpy
import unittest
from unittest.mock import patch


BRIDGE = runpy.run_path(str(Path(__file__).resolve().parents[3] / "scripts/test-wayland-bridge.py"))
HASHES = {"waypipe_host": "", "waypipe_guest": ""}


def fixture(i):
    cases = ["full", "dirty", "crop", "held", "merged", "waypipe"]
    rows = [f"CW_TRIAL {i}"]
    for case in cases if i in (1, 4) else reversed(cases):
        ref = case == "waypipe"
        held = case in ("held", "merged")
        crops = {"held": 121, "full": 0, "dirty": 0}.get(case, 200)
        pixels = {"full": 185241600, "held": 2150400}.get(case, 1433600)
        rows.append(f"CW_READ {case} {185241600 - 919040 * crops} {crops}")
        if ref:
            rows.append("CW_WP 204 50 100")
        else:
            rows.append(f"CW_WL {case} 204 {79 if held else 0} {int(held)} 4 3 {pixels+32} 5 {pixels}")
        for phase, count in ([("moving", 120), ("withheld", 80)] if held else [("moving", 200)]):
            for metric in (["image"] if ref else ["image", "dispatch", "client"]):
                n = 1 if phase == "withheld" and metric == "image" else count
                rows.append(f"CW_NS {case} {phase} {metric} " + json.dumps([i] * n))
    return "\n".join(rows) + "\n"


def terminal_fixture(a, b, *, usage=False, stages=()):
    rows = []
    for i, mode in enumerate((a, b, b, a), 1):
        rows.append(f"CW_TRIAL {i}")
        rows.extend(f"CW_TYPED {n} {n + i}" for n in range(1, 129))
        rows.append("CW_TERM frames=132 full=1 events=134 keys=524 focus=1 acks=525 prompt_ns=100 "
                    "response_ns=111 exit_ns=120 pixel_bytes=1024 green=20 blue=20 "
                    "prompt_pixels=24 response_pixels=24 prompt_ink=19 response_ink=23 ink_changed=1")
        if usage:
            rows.append("CW_PTY_USAGE 5 3 12 0 0 0 0")
        rows.extend(stages)
        rows.append(f"CW_PTY_MODE {mode}")
    return "\n".join(rows)


class Reports(unittest.TestCase):
    def test_live_resize_rejects_starvation_and_distinguishes_dropped_drawables(self):
        check = BRIDGE["host_sweep_report"]
        self.assertEqual(check("CW_HOST_SWEEP 8 3 2")["presented"], 2)
        for row in ("8 0 0", "8 3 0", "8 3 4", "7 2 2", "8 1 1\nCW_HOST_SWEEP 8 1 1"):
            with self.assertRaises(ValueError):
                check("CW_HOST_SWEEP " + row)

    def test_host_resize_requires_presented_extents_in_order(self):
        rows = []
        for i, n in enumerate((1, 2, 3, 4, 3, 2, 1, 0), 1):
            w, h = 780 + n * 32, 460 + n * 24
            rows.append(f"CW_HOST_RESIZE {i} {w} {h} {w*2} {h*2}")
        check = BRIDGE["host_resize_report"]
        raw = "\n".join(rows)
        self.assertEqual(check(raw)[-1], {"logical": [780, 460], "pixels": [1560, 920]})
        for bad in (raw.replace(rows[0], ""), raw.replace(rows[2], rows[3]),
                    raw.replace("908", "100"), raw.replace("1560", "0")):
            with self.assertRaises(ValueError):
                check(bad)

    def test_recovery_never_credits_the_interrupted_process(self):
        parse = BRIDGE["restarted_viewer"]
        start = "CW_REARM 1 1\nCW_REARM 2 1\n"
        end = "CW_GUEST_RECOVER 2 2"
        self.assertEqual(parse("CW_VIEWER_RETRY 1 1 1\n" + start + end), end)
        for bad in [start, end, start + start + end, end + "\n" + start,
                    "CW_GTK_WINDOWS 2 8 8\n" + start + end, "CW_REARM 1 0\n" + end]:
            with self.assertRaises(ValueError):
                parse(bad)

    def test_manual_requires_a_new_grant_and_no_skipped_viewer(self):
        parse = BRIDGE["restarted_viewer"]
        rearm = "CW_REARM 1 1\n"
        end = "CW_GUEST_MANUAL 1 1"
        self.assertEqual(parse(rearm + end, manual=True), end)
        for bad in [rearm, end, rearm * 2 + end, rearm + "CW_GUEST_RECOVER 2 2",
                    "CW_GTK_WINDOWS 2 8 8\n" + rearm + end,
                    "CW_PANEL_MODE 1920 1080 1 75000\n" + rearm + end,
                    "CW_FIREFOX_STAGE page 900 640\n" + rearm + end]:
            with self.assertRaises(ValueError):
                parse(bad, manual=True)

    def test_panel_output_is_single_and_bounded(self):
        parse = BRIDGE["panel_mode"]
        valid = "CW_PANEL_MODE 3456 2234 2 119880\n"
        self.assertEqual(parse(valid), dict(width=3456, height=2234, scale=2, nominal_millihz=119880))
        for bad in ["", valid * 2, valid.replace("3456", "3457"), valid.replace("119880", "0"),
                    valid.replace(" 2 ", " 0 "), valid.replace(" 2 ", " 8 "), valid + "CW_PANEL_MODE"]:
            with self.assertRaises(ValueError):
                parse(bad)

    def test_playback_only_needs_both_hardware_drains(self):
        check = BRIDGE["playback_report"]
        raw = "CW_AUDIO_DEVICE 1 0\nCW_AUDIO_DRAIN a 48000 2 4800\nCW_AUDIO_DRAIN b 48000 2 4800"
        self.assertEqual(check(raw)["drains"], 2)
        for before, after in [("1 0", "1 1"), ("1 0", "0 0"), (" 4800\n", " 4799\n"),
                              (" b ", " a "), (" b ", " c "), (" 2 ", " 1 ")]:
            with self.subTest(before=before, after=after), self.assertRaises(ValueError):
                check(raw.replace(before, after))

    def test_firefox_trials_reject_bad_samples_and_skip_warmups(self):
        check = BRIDGE["firefox_trials"]
        rows = []
        for n, slots in enumerate((3, 2, 2, 3), 1):
            rows.append(f"CW_TRIAL {n}")
            rows.extend(f"CW_FIREFOX_STAGE {s} 952 692" for s in ("page", "hover", "click", "key", "scroll"))
            for i in range(68):
                shown = 500 if i < 4 else 30 + i % 2
                rows.append(f"CW_FIREFOX_KEY {slots} {i} 10 20 22 {shown} 1024")
            rows.extend(["CW_FIREFOX 1 145 145 80 80 80 0", "CW_VIEWER_CURSOR 1 2"])
        raw = "\n".join(rows)
        report = check(raw, {})
        self.assertEqual((report["page_settle_ms"], report["page_ready_raf"]), (0, 2))
        result = report["pooled"]
        self.assertEqual(result["2"]["local"]["key_to_presented"]["count"], 64)
        self.assertEqual(result["3"]["large"]["key_to_presented"]["p99_ns"], 31)
        for slots in (2, 3):
            same = re.sub(r"CW_FIREFOX_KEY [23]", f"CW_FIREFOX_KEY {slots}", raw)
            with self.assertRaisesRegex(ValueError, "source"):
                check(same, {}, True, slots)
            same = re.sub(r"(CW_TRIAL [23]\n)", r"\1CW_VIEWER_DEMAND 1\n", same)
            abba = check(same, {}, True, slots)
            self.assertEqual([t["source"] for t in abba["trials"]], ["link", "worker", "worker", "link"])
            self.assertEqual(abba["pooled"]["worker"]["large"]["draw_cpu"]["p95_ns"], 2)
        traffic = ("CW_VIEWER_DEMAND 1\nCW_FIREFOX_PAGE_NS 1234\n"
                   "CW_FIREFOX_COST keys 3000000000 10 10 1 2 3 4 70 8000 100000 77 80\n"
                   "CW_FIREFOX_COST quiet 2000000000 5 5 1 2 3 4 0 0 0 77 80\n"
                   "CW_FF_GUEST_USAGE 1 1 11 12 13 14 15\n")
        paired = re.sub(r"CW_FIREFOX_KEY [23]", "CW_FIREFOX_KEY 2", raw)
        for n, option in enumerate(["rect-diff", "regions", "regions", "rect-diff"], 1):
            start = f"CW_TRIAL {n}\n"
            paired = paired.replace(start, start + traffic + f"CW_FF_DAMAGE --{option}\n")
        result = check(paired, {}, regions=True)
        self.assertEqual(set(result["pooled"]), {"regions", "rect-diff"})
        self.assertTrue(all(t["slots"] == 2 and t["source"] == "worker" for t in result["trials"]))
        for bad in ("", "CW_FF_DAMAGE --rect-diff", "CW_FF_DAMAGE --regions\nCW_FF_DAMAGE --regions"):
            with self.assertRaisesRegex(ValueError, "guest damage"):
                check(paired.replace("CW_FF_DAMAGE --regions", bad, 1), {}, regions=True)
        for old, new in (("CW_TRIAL 2", "CW_TRIAL 4"), ("3 4 10 20", "2 4 10 20"),
                         ("2 5 10", "2 4 10"), ("2 6 10", "2 6 25"), ("30 1024", "19 1024"),
                         ("scroll 952", "scroll 951"), ("145 145", "145 142"), (rows[13], "")):
            with self.subTest(change=old), self.assertRaises(ValueError):
                check(raw.replace(old, new, 1), {})

    def test_firefox_resources_keep_guest_lifetime_distinct_from_viewer_intervals(self):
        parse = BRIDGE["firefox_resources"]
        rows = [
            "CW_FIREFOX_PAGE_NS 1729",
            "CW_FIREFOX_COST keys 3100000000 30000 1000 9 7 2 11 65 8132 1234567 456 789",
            "CW_FIREFOX_COST quiet 2000000000 0 0 0 0 0 0 0 0 0 454 805",
            "CW_FF_GUEST_USAGE 500000001 66000 11460 45 4 8 6",
        ]
        raw = "\n".join(rows)
        data = parse(raw)
        self.assertEqual(data["guest_wait4"]["user_ns"], 500000001)
        self.assertEqual(data["viewer"]["keys"]["cpu_one_core_percent"], 1.0)
        self.assertEqual(data["viewer"]["keys"]["pixels_rx_bytes"], 1234567)
        self.assertEqual(data["viewer"]["quiet"]["cpu_one_core_percent"], 0.0)
        for old, new in (("quiet", "keys"), ("2000000000", "1999999999"), (" 65 ", " 63 "),
                         ("1234567", "0"), (" 8132 ", " -1 "), ("1729", "0"),
                         (" 11460 ", " 0 "), (" 45 ", " " + str(2**64) + " "),
                         (rows[2], ""), (rows[3], rows[3] + "\n" + rows[3])):
            with self.subTest(change=old), self.assertRaises(ValueError):
                parse(raw.replace(old, new))

    def test_firefox_requires_visible_page_click_key_and_scroll(self):
        check = BRIDGE["firefox_report"]
        raw = "".join(f"CW_FIREFOX_STAGE {s} 900 640\n" for s in ("page", "hover", "click", "key", "scroll"))
        raw += "CW_FIREFOX 1 9 9 13 13 9 4\n"
        self.assertEqual(check(raw, {})["stages"][-1], "scroll")
        for old, new in (("scroll", "click"), ("hover","click"), ("13 9 4", "13 3 10"), ("9 9", "9 7"), ("900", "0")):
            with self.assertRaises(ValueError):
                check(raw.replace(old, new), {})

    def test_qt_requires_requested_scale_and_visible_responses(self):
        check = BRIDGE["qt_report"]
        raw = ("CW_QT_STAGE red\nCW_QT_STAGE blue\nCW_QT_STAGE green\n"
               "CW_QT 1 2 7 7 4 4 3 1")
        self.assertEqual(check(raw, {}, 2)["pixels"], [960, 600])
        self.assertEqual(check(raw.replace("1 2 7", "1 1.5 7"), {}, 1.5)["pixels"], [720, 450])
        with self.assertRaises(ValueError):
            check(raw, {}, 1.5)
        self.assertEqual(check(raw.replace("1 2 7", "1 1 7"), {}, 1)["pixels"], [480, 300])
        for old, new in [("green", "red"), ("1 2 7", "1 1 7"), ("7 7", "7 6"), ("4 4", "4 3"),
                         ("3 1", "2 2"), ("3 1", "3 0"), ("red", "red\nCW_QT_STAGE red")]:
            with self.subTest(change=old), self.assertRaises(ValueError):
                check(raw.replace(old, new), {}, 2)

    def test_tree_requires_replacement_and_all_input_and_drawable_receipts(self):
        check = BRIDGE["gtk_tree_report"]
        sample = ("CW_TREE_STAGE blue\nCW_TREE_STAGE green\nCW_TREE_STAGE bare\n"
                  "CW_GTK_TREE 1 8 8 4 4 3 1")
        self.assertEqual(check(sample, {})["presented"], 3)
        for bad in ("green", "blue", "bare", "8 8", "4 4", "3 1"):
            with self.assertRaises(ValueError):
                check(sample.replace(bad, "0"), {})

    def test_gtk_menu_requires_a_visible_grabbed_item_and_parent_repaint(self):
        check = BRIDGE["gtk_menu_report"]
        sample = ("CW_MENU_STAGE red\nCW_MENU_STAGE edge 335 243 140 52\n"
                  "CW_MENU_STAGE blue\nCW_MENU_STAGE popup -4 15 140 52\n"
                  "CW_MENU_STAGE green\nCW_GTK_MENU 1 17 17 7 7 5 2")
        self.assertEqual(check(sample, {})["popup"], [-4, 15, 140, 52])
        for bad in (sample.replace("green", "red"), sample.replace("-4", "-91"),
                    sample.replace("17 17", "17 9"), sample.replace("5 2", "4 3"),
                    sample.replace("335 243", "10 10"), sample.replace("blue", "green"),
                    sample.replace("7 7", "7 4"), sample + "\nCW_MENU_STAGE red"):
            with self.assertRaises(ValueError):
                check(bad, {})

    def test_viewer_manual_text_is_bidirectional_and_explicit(self):
        parse = BRIDGE["viewer_text_report"]
        a, b = "CW_VIEWER_TEXT A received", "CW_VIEWER_TEXT B offered"
        self.assertEqual(parse("", False)["transactions"], 0)
        good = a + "\n" + b
        self.assertEqual(parse(good, True)["transactions"], 2)
        self.assertIs(parse(good, True)["general_pasteboard"], False)
        for raw, enabled in [(a, True), (b, True), (b + "\n" + a, True),
                             (good, False), (good + "\n" + a, True)]:
            with self.assertRaises(ValueError):
                parse(raw, enabled)

    def test_viewer_image_opt_in_never_counts_a_text_receipt(self):
        parse = BRIDGE["viewer_text_report"]
        raw = "CW_VIEWER_PNG A received\nCW_VIEWER_PNG B offered"
        self.assertEqual(parse(raw, False, True)["mode"], "private-png")
        for report, text, png in [(raw, False, False), (raw, True, False), (raw, True, True),
                                  (raw.replace("PNG", "TEXT"), False, True),
                                  (raw + "\nCW_VIEWER_TEXT B offered", False, True)]:
            with self.assertRaises(ValueError):
                parse(report, text, png)

    def test_numbered_capture_is_not_a_timing_run(self):
        parse = BRIDGE["capture_geometry"]
        receipt = "CW_PTY_CAPTURE 288 288 130 128\nCW_PTY_MODE rect\n"
        size = 288 * 288 * 4 * 130
        self.assertEqual(parse(receipt, size), (288, 288, 130))
        for raw, length in [(receipt, size - 1), (receipt.replace("130 128", "129 127"), size),
                            (receipt.replace("rect", "waypipe"), size), (receipt + "CW_TYPED 1 500\n", size),
                            (receipt.replace("288", "2048"), 2048 * 2048 * 4 * 130)]:
            with self.assertRaises(ValueError):
                parse(raw, length)

    def test_replay_requires_complete_verified_methods(self):
        header = ("REPLAY 288x288 stride=1152 frames=130 verified=true "
                  "stats=sum/p50/p95/p99 scan=both_operands_budget metadata=72+16N")
        common = "scan_budget_B scratch_copy_B payload_B metadata_B commit_B cap_fallback total_ns"
        rows = [header]
        for name in ("forward", "rows", "blocks", "regions"):
            keys = common if name == "blocks" else common + " scan_ns pack_ns"
            stats = " ".join(f"{key}=120/1/2/3" for key in keys.split())
            rows.append(f"REPLAY method={name} pairs=129 {stats}" + (" scan_pack=fused" if name == "blocks" else ""))
        raw = "\n".join(rows)
        parse = BRIDGE["replay_report"]
        replay = parse(raw, {}, 288, 288, 130)["replay"]
        self.assertEqual(replay["methods"]["blocks"]["scan_pack"], "fused")
        self.assertEqual(replay["methods"]["rows"]["pack_ns"]["p95"], 2)
        self.assertEqual(replay["methods"]["regions"]["scan_ns"]["p99"], 3)
        for old, new in [("true", "false"), ("1152", "1153"), ("pairs=129", "pairs=128"),
                         ("rows", "forward"), ("1/2/3", "1/3/2"), ("fused", "split"), (rows[-1], "")]:
            with self.assertRaises(ValueError):
                parse(raw.replace(old, new, 1), {}, 288, 288, 130)

    def test_replay_closes_anonymous_capture_on_failure(self):
        with patch("os.statvfs") as space, patch("tempfile.TemporaryFile") as temporary:
            space.return_value.f_bavail = 1 << 20
            space.return_value.f_frsize = 4096
            file = temporary.return_value

            def failed_launch(pixels):
                self.assertIs(pixels, file.__enter__.return_value)
                raise InterruptedError

            with self.assertRaises(InterruptedError):
                BRIDGE["replay_terminal"](Path("."), failed_launch, None, {})
            file.__exit__.assert_called_once()

    def test_terminal_counts_only_confirmed_round_trips(self):
        line = ("CW_TERM frames=3 full=1 events=4 keys=12 focus=1 acks=13 prompt_ns=100 "
                "response_ns=110 exit_ns=120 pixel_bytes=1024 green=20 blue=20 "
                "prompt_pixels=24 response_pixels=24 prompt_ink=19 response_ink=23 ink_changed=1")
        trial = BRIDGE["terminal_report"]
        self.assertEqual(trial(line, {})["input_events"], 13)
        for invalid in (line.replace("13", "12"), line + " focus=1", line[:-1] + "0",
                        line + "\nCW_SHM_STAGE read 1 0 0 0 0 0"):
            with self.assertRaises(ValueError):
                trial(invalid, {})

    def test_terminal_abba_matches_mode_and_numbered_replies(self):
        raw = terminal_fixture("baseline", "trim")
        parse = BRIDGE["typed_trials"]
        pooled = parse(raw, {})["pooled"]
        self.assertEqual(pooled["trim"]["count"], 256)
        self.assertEqual(pooled["baseline"]["pixel_bytes"], 2048)
        reuse = raw.replace("trim", "reuse").replace("baseline", "trim")
        reuse = reuse.replace("CW_PTY_MODE", "CW_PTY_USAGE 5 3 12 0 0 0 0\nCW_PTY_TRAFFIC 16 1000 8\nCW_PTY_MODE")
        data = parse(reuse, {}, "reuse")
        self.assertEqual(data["pooled"]["reuse"]["count"], 256)
        self.assertEqual(data["trials"][1]["guest_wait4"]["max_rss_kib"], 12)
        self.assertEqual(data["trials"][0]["terminal"]["pixel_bytes_by_stage"]["typing"], 1000)
        for old, new in (("12 0", "0 0"), ("1000 8", "1000 9")):
            with self.assertRaises(ValueError):
                parse(reuse.replace(old, new, 1), {}, "reuse")
        boots = []
        for i, boot in enumerate(reuse.split("CW_TRIAL ")[1:], 1):
            if i in (1, 4):
                boot = boot.replace("CW_TERM ", "CW_TTY_WAYPIPE ").replace("acks=525 ", "")
                boot = boot.replace("pixel_bytes=1024", "sent_bytes=99 received_bytes=101 total_bytes=200 wire_bytes=312 host_tail=0 guest_tail=12")
                boot = boot.replace("CW_PTY_TRAFFIC 16 1000 8\n", "").replace("MODE trim", "MODE waypipe")
            else:
                boot = boot.replace("CW_TERM ", "CW_PTY_WIRE 1200\nCW_TERM ")
            boots.append("CW_TRIAL " + boot)
        ref = "".join(boots)
        report = parse(ref, {}, "waypipe")["pooled"]
        self.assertNotIn("acks", report["waypipe"])
        for mode in ("rect", "regions", "fused"):
            result = parse(ref.replace("reuse", mode), {}, "waypipe-" + mode)
            self.assertEqual(result["pooled"][mode], report["reuse"])
            self.assertTrue(all("guest_stages" not in t for t in result["trials"]))
            with self.assertRaises(ValueError):
                parse(ref.replace("reuse", mode) + "\nCW_SHM_STAGE read 1 0 0 0 0 0", {}, "waypipe-" + mode)
        rect = reuse.replace("reuse", "rect").replace("trim", "reuse")
        self.assertEqual(parse(rect, {}, "rect")["pooled"]["rect"]["count"], 256)
        split = rect.replace("rect", "regions").replace("reuse", "rect")
        self.assertEqual(parse(split, {}, "regions")["pooled"]["regions"]["count"], 256)
        self.assertEqual(report["reuse"]["wire_bytes"], 2400)
        self.assertEqual(report["waypipe"]["wire_bytes"], 624)
        for old, new in (("total_bytes=200", "total_bytes=150"), ("WIRE 1200", "WIRE 500"),
                         ("host_tail=0", "host_tail=101"), ("guest_tail=12", "guest_tail=-1"),
                         ("pixels=24", "pixels=25"), ("MODE waypipe", "MODE reuse")):
            with self.assertRaises(ValueError):
                parse(ref.replace(old, new, 1), {}, "waypipe")
        for old, wrong in (("128 129", "127 129"), ("MODE trim", "MODE baseline"),
                           ("keys=524", "keys=520"), ("CW_TRIAL 4", "CW_TRIAL 5")):
            with self.assertRaises(ValueError):
                parse(raw.replace(old, wrong, 1), {})

    def test_typed_preview_joins_key_and_drawable_by_marker_not_position(self):
        proof = ["CW_PTY_GAPS " + json.dumps([47_000_000] * 127),
                 "CW_PREVIEW_SIZE 1 416 256 1", "CW_PREVIEW_SLOTS 2",
                 "CW_PREVIEW_KEY 1 5000", "CW_PREVIEW_KEY 4 1200",
                 "CW_PRESENT_NS 4 3900", "CW_PREVIEW_STAGES 4 200 700 3000",
                 "CW_PREVIEW_RECEIPTS 0 0 0 1 0", "CW_PREVIEW 2 0 1 126 192 128 0"]
        raw = terminal_fixture("baseline", "trim", stages=proof)
        parse = BRIDGE["typed_trials"]
        data = parse(raw, {}, preview_slots=2)
        self.assertEqual(data["pooled"]["trim"]["key_to_present"]["count"], 2)
        self.assertEqual(data["trials"][0]["preview"]["key_to_present_ns"][:5],
                         [None, None, None, 5100, None])
        with self.assertRaises(ValueError):
            parse(raw, {})
        for a, b in (("47000000", "0"), ("KEY 4", "KEY 1"), ("KEY 4", "KEY 2"), ("KEY 4", "KEY 129"),
                     ("KEY 4 1200", "KEY 4 0"), ("126 192", "126 188"),
                     ("416 256 1", "832 512 2"), ("SLOTS 2", "SLOTS 3")):
            with self.subTest(b=b), self.assertRaises(ValueError):
                parse(raw.replace(a, b, 1), {}, preview_slots=2)

    def test_paced_terminal_cannot_pass_as_unpaced(self):
        raw = terminal_fixture("baseline", "trim", stages=[
            "CW_PTY_GAPS " + json.dumps([(31 + i * 7 % 17) * 1_000_000 for i in range(127)])
        ])
        parse = BRIDGE["typed_trials"]
        self.assertEqual(parse(raw, {}, paced=True)["trials"][0]["key_intervals"]["count"], 127)
        with self.assertRaises(ValueError):
            parse(raw, {})
        with self.assertRaises(ValueError):
            parse(raw.replace("38000000", "37999999", 1), {}, paced=True)

    def test_vsock_needs_the_same_three_connections_at_both_ends(self):
        parse = BRIDGE["typed_trials"]
        raw = terminal_fixture("console-fused", "vsock-fused", usage=True,
                               stages=["CW_PTY_WIRE 1200", "CW_PTY_TRAFFIC 16 1000 8"])
        lines = "CW_PTY_ACCEPTED 3\nCW_PTY_CONNECTED 3\n"
        good = raw.replace("CW_PTY_MODE vsock-fused", lines + "CW_PTY_MODE vsock-fused")
        report = parse(good, {}, "vsock")
        self.assertEqual([t["vsock_connections"] for t in report["trials"]], [0, 3, 3, 0])
        for broken in (raw, good.replace("CONNECTED 3", "CONNECTED 2", 1),
                       good.replace("CW_PTY_WIRE 1200", "", 1),
                       good.replace("CW_PTY_TRAFFIC 16 1000 8", "", 1),
                       good.replace(lines, lines + lines, 1), good + "\n" + lines,
                       good.replace("CW_PTY_ACCEPTED 3\n", "", 1)):
            with self.assertRaises(ValueError):
                parse(broken, {}, "vsock")

    def test_repaint_needs_all_pixels_on_both_sides_of_the_comparison(self):
        parse = BRIDGE["typed_trials"]
        mark = "CW_PTY_REPAINT 128"
        raw = terminal_fixture("console-fused", "vsock-fused", usage=True,
                               stages=[mark, "CW_PTY_WIRE 1200", "CW_PTY_TRAFFIC 16 1000 8"])
        good = raw.replace("CW_PTY_MODE vsock-fused",
                           "CW_PTY_ACCEPTED 3\nCW_PTY_CONNECTED 3\nCW_PTY_MODE vsock-fused")
        report = parse(good, {}, "vsock-repaint")
        self.assertEqual([t["repaints"] for t in report["trials"]], [128] * 4)
        for wrong in ("", "CW_PTY_REPAINT 127", mark + "\n" + mark):
            with self.assertRaisesRegex(ValueError, "wrong repaint evidence"):
                parse(good.replace(mark, wrong, 1), {}, "vsock-repaint")
        with self.assertRaisesRegex(ValueError, "wrong repaint evidence"):
            parse(good, {}, "vsock")

    def test_fused_profile_is_per_boot_and_not_per_marker(self):
        parse = BRIDGE["typed_trials"]
        stages = ["CW_SHM_STAGE queue 1 0 0 0 0 0", "CW_SHM_STAGE transfer 12 60 1 5 5 5",
                  "CW_SHM_STAGE read 13 90 2 6 7 8", "CW_SHM_STAGE pack 11 80 1 2 3 4",
                  "CW_SHM_STAGE compare 13 70 1 3 4 6"]
        raw = terminal_fixture("regions-profile", "fused-profile", usage=True, stages=stages)
        result = parse(raw.replace("read 13 90", "read 13 91", 1), {}, "fused-profile")
        self.assertEqual(result["pooled"]["fused-profile"]["count"], 256)
        self.assertNotIn("guest_stages", result["pooled"]["regions-profile"])
        for trial in result["trials"]:
            self.assertEqual(trial["guest_stages"]["queue"]["max_ns"], 0)
            self.assertEqual(trial["guest_stages"]["read"],
                             dict(count=13, total_ns=91 if trial["boot"] == 1 else 90,
                                  p50_ns=2, p95_ns=6, p99_ns=7, max_ns=8))
        for bad in ("", stages[0], stages[2] + "\n" + stages[2], stages[2].replace("read", "other"),
                    stages[2] + " 9", "CW_SHM_STAGE read 13 90 2 6 7"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                parse(raw.replace(stages[2], bad, 1), {}, "fused-profile")
        for bad in ("0 90 2 6 7 8", "13 90 -1 6 7 8", "13 90 7 6 7 8", "13 90 2 8 7 8",
                    "13 90 2 6 9 8", "13 7 2 6 7 8", "+13 90 2 6 7 8", "13 9_0 2 6 7 8"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                parse(raw.replace("13 90 2 6 7 8", bad, 1), {}, "fused-profile")
        ordinary = terminal_fixture("regions", "fused", usage=True)
        normal = parse(ordinary, {}, "fused")
        self.assertEqual(normal["pooled"]["fused"]["count"], 256)
        self.assertTrue(all("guest_stages" not in t for t in normal["trials"]))
        for receipt, pair in [(raw.replace("-profile", ""), "fused"), (raw, "fused"),
                              (ordinary, "fused-profile"), (raw + "\nCW_PTY_CAPTURE 288 288 130 128", "fused-profile")]:
            with self.assertRaises(ValueError):
                parse(receipt, {}, pair)

    def test_guest_console_filters_unrelated_output_and_checks_profile(self):
        console = runpy.run_path(str(Path(__file__).with_name("run.py")))["guest_console"]
        rows = [f"CW_SHM_STAGE {name} 1 5 5 5 5 5" for name in ("transfer", "read", "pack", "queue", "compare")]
        log = "kernel message\n" + "\n".join(rows) + "\n"
        with patch.object(Path, "open", return_value=StringIO(log)):
            self.assertEqual(console(Path("."), "fused-profile"), rows)
        for pair, text in [("fused", log), (None, log), ("fused-profile", ""), ("fused-profile", log + rows[0])]:
            with patch.object(Path, "open", return_value=StringIO(text)), self.assertRaises(ValueError):
                console(Path("."), pair)

    def test_gtk_requires_dark_and_restored_pixels_and_ordered_exit(self):
        parse = BRIDGE["gtk_report"]
        good = "CW_GTK 7 11 13 13 1224 804 840 55 841"
        self.assertEqual(parse(good, {})["bright_permille"], [840, 55, 841])
        for old, new in [("55", "830"), ("841", "630"), ("13 13", "13 10"), ("7 11", "2 2")]:
            with self.assertRaises(ValueError):
                parse(good.replace(old, new), {})

    def test_two_toplevels_require_both_key_sequences_and_commands(self):
        parse = BRIDGE["gtk_windows_report"]
        valid = "CW_GTK_WINDOWS 1 8 8 4 4 0 3 1"
        self.assertEqual(parse(valid, {})["presented"], 0)
        both = "CW_GTK_WINDOWS 2 8 8 4 4 3 1 0\nCW_GTK_WINDOW A 2 2\nCW_GTK_WINDOW B 2 1"
        self.assertEqual(parse(both, {})["windows"]["B"], dict(submitted=2, presented=1))
        for bad in ("A 2 1", "B 1 1", "B 2 2", "B 2 3", "B 3 1", "C 2 1", "B 2 -1"):
            with self.assertRaises(ValueError):
                parse(both.replace("B 2 1", bad), {})
        for line in [valid.replace("8 8", "8 7"), valid.replace("4 4", "4 3"),
                     valid.replace("4 4", "3 3"), valid + "\n" + valid, valid + " x",
                     valid.replace("0 3 1", "2 3 1")]:
            with self.assertRaises(ValueError):
                parse(line, {})

    def test_viewer_gtk_counts_only_confirmed_presentations(self):
        parse = BRIDGE["viewer_gtk_report"]
        line = "CW_VIEWER_GTK 1 13 11 840 55 841 7 7 2 4 1 1224 804"
        report = parse(line + "\n", HASHES)
        self.assertEqual(report["sha256"], HASHES)
        self.assertEqual(report["input_acks"], 11)
        self.assertEqual(report["pixels"], [1224, 804])
        self.assertEqual(report["bright_permille"], [840, 55, 841])
        self.assertEqual([report[k] for k in ("submitted", "completed", "presented", "zero", "missing")],
                         [7, 7, 2, 4, 1])
        zeros = "CW_VIEWER_GTK 1 13 13 601 399 681 3 3 0 3 0 320 200"
        self.assertEqual(parse(zeros, {})["presented"], 0)
        missing = "CW_VIEWER_GTK 1 13 12 1000 0 920 3 3 0 0 3 8192 8192"
        self.assertEqual(parse(missing, {})["presented"], 0)

    def test_viewer_requires_the_acknowledged_resize_and_close(self):
        parse = BRIDGE["viewer_gtk_report"]
        line = "CW_VIEWER_GTK 2 11 11 840 55 841 7 7 2 4 1 1466 784 1632 887"
        self.assertEqual(parse(line, {})["resized_pixels"], [1632, 887])
        for old, new in (("GTK 2", "GTK 1"), ("11 11", "11 10"), ("11 11", "13 13"),
                         ("1632", "1619"), ("887", "874"), ("887", "4000"),
                         ("1466 784", "1632 887"), ("7 7 2 4 1", "3 3 1 1 1")):
            with self.subTest(new=new), self.assertRaises(ValueError):
                parse(line.replace(old, new), {})

    def test_viewer_gtk_rejects_invalid_records(self):
        parse = BRIDGE["viewer_gtk_report"]
        line = "CW_VIEWER_GTK 1 13 11 840 55 841 7 7 2 4 1 1224 804"
        for invalid in ("", line + "\n" + line, line + " 0", line.rsplit(" ", 1)[0],
                        "CW_GTK 7 11 13 13 1224 804 840 55 841"):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                parse(invalid, {})
        for old, new in (("GTK 1 ", "GTK 2 "), ("13 11", "12 11"), ("13 11", "13 10"),
                         ("13 11", "13 14"), ("840", "600"), ("55", "400"), ("841", "921"),
                         ("7 7 2 4 1", "2 2 2 0 0"), ("7 7", "7 6"), ("2 4 1", "2 4 0"),
                         ("2 4 1", "2 4 2"), ("2 4 1", "-1 7 1"), ("2 4 1", "2 -1 6"),
                         ("2 4 1", "2 6 -1"), ("1224", "319"), ("804", "8193"),
                         ("13 11", "+13 11"), ("1224", "1_224"), ("804", "804.0")):
            with self.subTest(new=new), self.assertRaises(ValueError):
                parse(line.replace(old, new), {})

    def test_viewer_retry_requires_unique_zero_receipt_and_identity(self):
        parse = BRIDGE["viewer_retries"]
        def count(log, zeros):
            return parse(log, zeros)["retry_requests"]
        retry = "CW_VIEWER_RETRY 17 2 3\n"
        submitted = retry.replace("_RETRY", "_RESUBMIT")
        delayed = retry.replace("_RETRY", "_DELAYED")
        sequence = retry + submitted + delayed + submitted
        self.assertEqual(parse(sequence, 2), dict(retry_requests=2, retry_immediate=1,
                                                  retry_delayed=1, retry_submitted=2))
        for log, zeros in [(sequence, 1), (retry+delayed, 2), (submitted, 1), (sequence+submitted, 3)]:
            with self.assertRaises(ValueError):
                parse(log, zeros)
        self.assertEqual(count(retry, 2), 1)
        self.assertEqual(count(retry + "CW_VIEWER_RETRY 17 3 3", 2), 2)
        for msg, zeros in [(retry, 0), (retry * 2, 2), (retry.replace("17", "0"), 2)]:
            with self.assertRaises(ValueError):
                count(msg, zeros)

    def test_viewer_cursor_lane_is_negotiated_and_active(self):
        trial = BRIDGE["viewer_cursor_report"]
        msg = "CW_VIEWER_CURSOR 1 "
        self.assertFalse(trial("CW_VIEWER_CURSOR 0 0", False, False)["negotiated"])
        self.assertEqual(trial(msg + "1", True, False)["focused_reports"], 1)
        images = "\nCW_VIEWER_ICON A 1 3\nCW_VIEWER_ICON B 5 7"
        self.assertEqual(trial(msg + "4" + images, True, True)["custom_icons"], 2)
        for bad in ("", images.replace("B 5 7", "B 7 5"), images + images):
            with self.assertRaisesRegex(ValueError, "wrong GTK cursor"):
                trial(msg + "4" + bad, True, True)
        with self.assertRaises(ValueError):
            trial("CW_VIEWER_CURSOR 0 0" + images, False, True)
        for bad in (msg + "1", msg + "0", msg + "-1", msg + "2\n" + msg + "3",
                    msg + "2.0", "", "CW_VIEWER_CURSOR 0 2"):
            with self.assertRaises(ValueError):
                trial(bad, True, True)

    def test_preview_never_counts_missing_drawable_times(self):
        sizes = "CW_PREVIEW_SIZE 1 500 500 2\nCW_PREVIEW_SIZE 65 800 480 2\n"
        trial = BRIDGE["preview_report"]
        diagnostics = "CW_PREVIEW_RECEIPTS 1 0 2 123 0\n"
        summary = "CW_PREVIEW 126 1 125 2 10 0 0"
        report = trial(sizes + diagnostics + summary, 128)
        self.assertEqual(report["receipts"]["command_failed"], 2)
        self.assertEqual(report["receipts"]["zero_time"], 123)
        for invalid in (diagnostics * 2, diagnostics.replace("2 123", "0 123"),
                        diagnostics.replace("1 0", "-1 2")):
            with self.assertRaises(ValueError):
                trial(sizes + invalid + summary, 128)
        self.assertIsNone(trial(sizes + "CW_PREVIEW 126 1 125 2 10 0 0", 128)["host_to_present"])
        frame = "CW_PRESENT_NS 2 19000000\n"
        self.assertEqual(trial(sizes + frame + "CW_PREVIEW 126 1 124 2 10 126 0", 128)["confirmed"], 1)
        for flag in (frame * 2, frame.replace("19000000", "0"), ""):
            with self.assertRaises(ValueError):
                trial(sizes + flag + "CW_PREVIEW 126 1 124 2 10 0 0", 128)
        with self.assertRaises(ValueError):
            trial(sizes.replace("800 480", "500 500") + "CW_PREVIEW 128 0 128 0 10 0 0", 128)

    def test_preview_requires_matching_drawable_limit_and_measurements(self):
        trial = BRIDGE["preview_report"]
        raw = ("CW_PREVIEW_SIZE 1 250 250 1\nCW_PREVIEW_SIZE 65 400 240 1\n"
               "CW_PREVIEW_SLOTS 2\nCW_PRESENT_NS 3 5000\nCW_PREVIEW_STAGES 3 17 1000 3983\n"
               "CW_PREVIEW 128 0 127 0 10 128 0")
        self.assertEqual(trial(raw, 128, 2)["stages"]["next_drawable"]["p95_ns"], 1000)
        for bad in ("SLOTS 3", "STAGES 4 17 1000 3983", "STAGES 3 17 -1 4984",
                    "STAGES 3 17 1000 3700", ""):
            pattern = "SLOTS 2" if bad.startswith("SLOTS") else "STAGES 3 17 1000 3983"
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                trial(raw.replace(pattern, bad), 128, 2)

    def test_pointer_requires_complete_rounds_and_monotonic_intervals(self):
        header = "CW_CURSOR 64 16 1376 2\nCW_CURSOR_PAIRS 512 ABBA\n"
        sample = "CW_CURSOR_NS 10 15 9 40\n"
        raw = header + sample * 64
        report = BRIDGE["pointer_report"](raw, {})
        self.assertEqual(report["relative_moves"], 1024)
        self.assertEqual(report["paired_moves"], 512)
        self.assertEqual(report["timing"]["paired_burst_18_ack"]["count"], 32)
        self.assertEqual(report["timing"]["focus_to_client_shape"]["p99_ns"], 15)
        for invalid in (raw + header, raw.replace("1376", "1375"), header + sample * 63,
                        raw.replace("512 ABBA", "511 ABBA"), raw.replace("ABBA", "ABAB"),
                        raw.replace("10 15", "15 10", 1), raw.replace("9 40", "9 0", 1)):
            with self.assertRaises(ValueError):
                BRIDGE["pointer_report"](invalid, {})

    def test_metal_checks_require_partial_frames_and_both_orders(self):
        raw = ("CW_METAL 1 full 250000 22 11 40\nCW_METAL 1 delta 250000 23 1 50\n"
               "CW_METAL 2 delta 256 24 0 50\nCW_METAL 2 full 250000 26 15 78\n")
        data = BRIDGE["metal_report"](raw, 2)
        self.assertEqual(data["full"]["gpu"]["p50_ns"], 15)
        self.assertIsNone(data["delta"]["gpu"])
        self.assertEqual(data["delta"]["gpu_missing"], 1)
        self.assertEqual(data["delta"]["staging_bytes"], 256)
        for bad in [raw.replace("256", "250000"), raw.replace("2 delta", "2 full")]:
            with self.assertRaises(ValueError):
                BRIDGE["metal_report"](bad, 2)

    def test_rank_and_coverage(self):
        data = "".join(map(fixture, range(1, 5)))
        result = BRIDGE["ordered_trials"](data, HASHES)
        self.assertEqual(result["pooled_ns"]["crop"]["moving"]["image"],
                         dict(count=800, p50_ns=2, p95_ns=4, p99_ns=4))
        self.assertEqual(result["pooled_ns"]["merged"]["withheld"]["client"]["count"], 320)
        self.assertNotIn("image", result["pooled_ns"]["held"]["withheld"])
        self.assertEqual(result["trials"][1]["order"][0], "waypipe")
        self.assertEqual(BRIDGE["percentiles"](list(range(100, 0, -1)))["p99_ns"], 99)

    def test_reject_incomplete_or_reordered_samples(self):
        one, two, three, four = map(fixture, range(1, 5))
        for first in ("", one + one, two.replace("CW_TRIAL 2", "CW_TRIAL 1"),
                      one.replace("CW_NS crop moving dispatch", "CW_NS crop moving other"),
                      one.replace("CW_WP 204", "CW_WP 203"),
                      one.replace("74037760", "1433600"),
                      one.replace("CW_NS full moving image [1", "CW_NS full moving image [true")):
            with self.assertRaises(ValueError):
                BRIDGE["ordered_trials"](first + two + three + four, HASHES)


if __name__ == "__main__":
    unittest.main()
