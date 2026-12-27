#!/usr/bin/env python3
"""Replay checked, paced runs. Never compare a Guest timestamp to a Host timestamp."""
import argparse
import json
import re
import sys

sys.dont_write_bytecode = True
from Check import ROOT, WARMUP, block, checked, digest, expand, tails


def split(prev, current):
    """CLOCK_MONOTONIC at the Guest client and compositor, nanoseconds."""
    _, _, _, last_done, last_commit, last_copy = prev
    start, submit, returned, done, commit, copy = current
    # Present can return either before or after the server sees the commit.
    # It is not a GPU completion timestamp and must not be summed twice.
    if not (last_commit <= last_commit + last_copy <= last_done <= start <= submit
            <= commit <= commit + copy <= done and submit <= returned <= done):
        raise ValueError("invalid or overlapping paced timestamps")
    return {
        "previous_commit_to_callback": last_done - last_commit,
        "callback_to_acquire": start - last_done,
        "acquire_to_present": submit - start,
        "present_entry_to_commit": commit - submit,
        "present_call": returned - submit,
        "return_to_commit_nonoverlap": max(0, commit - returned),
        "current_copy": copy,
        "guest_commit_gap": commit - last_commit,
    }


def replay(token):
    if not re.fullmatch(r"p0\d{2}", token):
        raise ValueError("requires a paced, sealed run")
    report, series = block(token, replay=True)
    path = checked(ROOT / "evidence" / (report["name"] + ".log"))
    if digest(path) != report["log_sha256"]:
        raise ValueError("changed log")
    raw = expand(path.read_text(errors="replace"))
    trace = [tuple(map(int, row)) for row in re.findall(
        r"G2_PACE index=\d+ start=(\d+) submit=(\d+) returned=(\d+) done=(\d+)\b", raw)]
    commits = list(map(int, re.findall(r"G2_WL_FRAME [^\r\n]+?commit_ns=(\d+)", raw)))
    copies = list(map(int, re.findall(r"G2_WL_ACK [^\r\n]+?copy_ns=(\d+)", raw)))
    samples = [(*pace, commit, copy) for pace, commit, copy in zip(trace, commits, copies, strict=True)]
    steady = samples[WARMUP:]
    for i, (prev, frame, receipt) in enumerate(
            zip(steady[:-1], steady[1:], series["receipt_interval"], strict=True), WARMUP + 2):
        yield token, i, {"host_receive_gap": receipt, **split(prev, frame)}


def analyze(tokens):
    if not tokens or len(set(tokens)) != len(tokens):
        raise ValueError("expected distinct paced runs")
    ns, outliers = {}, []
    for token in tokens:
        for name, index, spans in replay(token):
            for k, v in spans.items():
                ns.setdefault(k, []).append(v)
            if spans["host_receive_gap"] > 25_000_000:
                outliers.append(dict(run=name, sequence=index, **{
                    k + "_ms": round(v / 1e6, 6) for k, v in spans.items()}))
    return {"measure": "paced delivery, not display or GPU time", "steady": tails(ns),
            "over_25ms": outliers}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runs", nargs="+")
    print(json.dumps(analyze(parser.parse_args().runs), indent=2, allow_nan=False))
