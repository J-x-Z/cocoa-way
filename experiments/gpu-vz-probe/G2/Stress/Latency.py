"""Replay four sealed paced boots; synthetic host deadlines to drawable feedback only."""
import argparse
import hashlib
import json
import math
import re
import sys

sys.dont_write_bytecode = True
import Presenter
from Check import ROOT, STRESS_FRAMES, STRESS_KEYS, WARMUP, checked, digest, host_events, worktree_root
from VenusWSICheck import alternating_rgb, raw_rgb_counts


def segments(events, series):
    """Join the checker's matched keys to the same frames' host command samples."""
    def rows(name, count):
        items = [e for e in events if e["event"] == name]
        if name == "g2_present_drawable":  # asynchronous handlers
            items.sort(key=lambda e: e["sequence"])
        if len(items) != count or any(type(e["sequence"]) is not int or e["sequence"] != i
                                      for i, e in enumerate(items, 1)):
            raise ValueError("missing or mismatched " + name)
        return items

    keys = rows("g2_wayland_key", STRESS_KEYS)
    metal = rows("g2_wayland_metal", STRESS_FRAMES)
    raw_rgb = raw_rgb_counts(events, metal)
    alternating = alternating_rgb(metal, raw_rgb)
    draw = rows("g2_present_drawable", STRESS_FRAMES)[WARMUP:]
    commands = zip(metal[WARMUP:], draw, series["encode"], series["command_gpu_including_validation"], strict=True)
    matches = []
    moving = False
    for m, d, encode, gpu in commands:
        received, callback, present = d["received_s"], m["completed_s"], d["presented_time"]
        if (not 0 < received < callback < present < math.inf or
                type(encode) is not int or type(gpu) is not int or min(encode, gpu) <= 0 or
                encode + gpu > (callback - received) * 1e9):
            raise ValueError("invalid Metal or drawable timing at frame " + str(m["sequence"]))
        # Check already verified coverage and pongs. Both starting AND stopping
        # motion count; a changed pixel or the next received frame alone does not.
        motion = m["changed"] * 256 >= m["pixel_count"] and m["changed_rows"] >= 4
        if raw_rgb is not None and not motion and m["sequence"] - 1 not in alternating:
            # Independently forbid an uncorroborated raw excursion from defining a stop.
            pixels = raw_rgb[m["sequence"] - 1]
            if pixels * 256 >= m["pixel_count"] and (
                    moving or m["changed"] or pixels * 128 > m["pixel_count"] or
                    m["sequence"] == WARMUP + 1 or
                    (len(matches) < len(keys) and received >= keys[len(matches)]["ready_s"])):
                raise ValueError("ambiguous raw RGB transition at frame " + str(m["sequence"]))
        if motion != moving:
            matches.append((received, callback, present, encode, gpu))
            moving = motion

    out = {}
    for key, (received, callback, present, encode, gpu) in zip(keys, matches, strict=True):
        ready, sent = key["ready_s"], key["sent_s"]
        if not 0 < ready <= sent < received:
            raise ValueError("noncausal key " + str(key["sequence"]))
        # Durations are nested in receipt-to-callback, not additional timestamps.
        spans = dict(ready_to_send=(sent - ready) * 1e9,
                     send_to_changed_frame=(received - sent) * 1e9,
                     changed_frame_to_metal_callback=(callback - received) * 1e9,
                     metal_callback_to_present=(present - callback) * 1e9,
                     changed_frame_to_present=(present - received) * 1e9,
                     key_ready_to_changed_frame=(received - ready) * 1e9,
                     key_ready_to_metal_callback=(callback - ready) * 1e9,
                     key_ready_to_present=(present - ready) * 1e9,
                     key_send_to_present=(present - sent) * 1e9,
                     matched_encode=encode, matched_command_gpu_including_validation=gpu)
        for name, ns in spans.items():
            out.setdefault(name, []).append(ns)
    for name in ("ready_to_send", "key_ready_to_changed_frame", "key_ready_to_metal_callback",
                 "key_ready_to_present"):
        if out[name] != series[name]:
            raise ValueError("different matched key series: " + name)
    return out


def read(token):
    report, series = Presenter.read(token)
    if report["display_feedback"] is not True:
        raise ValueError("requires steady drawable feedback")
    raw = checked(ROOT / "evidence" / (report["name"] + ".log")).read_bytes()
    if hashlib.sha256(raw).hexdigest() != report["log_sha256"]:
        raise ValueError("changed replay log")
    return report, segments(host_events(raw.decode(errors="replace")), series)


def compare(tokens):
    if len(tokens) != 4 or not all(re.fullmatch(r"p0[0-9]{2}", t) for t in tokens):
        raise ValueError("expected four paced p0NN tokens")
    result = Presenter.compare([read(t) for t in tokens])
    return dict(result, schema="cocoa-way.g2.key-latency.v1", checker_sha256=digest(__file__),
                presenter_sha256=result["checker_sha256"],
                scope="1080p paced Linux vkcube, host synthetic deadlines to CAMetalDrawable.presentedTime",
                durations="Matched encode and GPU (including validation) are within receipt to callback.")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("boots", nargs=4)
    args = cli.parse_args()
    worktree_root(str(ROOT))
    print(json.dumps(compare(args.boots), indent=2, allow_nan=False))
