"""Trace only the 301-frame Coast marker v1, in each host's own clock."""
import re

if __package__:
    from .frames import quantiles, rates
else:
    from frames import quantiles, rates

COUNT = 301
PACE_SHA = "1d0c397701442ac063e6192bf657702b60b7354d03ee8ac4b421468826d82678"
NUMBER = r"(?:0|[1-9][0-9]{0,8})"
TRIPLE = re.compile(rf"({NUMBER}):({NUMBER}):({NUMBER})")


def check(condition, what):
    if not condition:
        raise ValueError("Coast marker: " + what)


def decode(event):
    check(isinstance(event, dict) and set(event) == {"event", "marker_v", "matched", "shown"}
          and event["event"] == "g2_app_marker" and type(event["marker_v"]) is int
          and event["marker_v"] == 1, "wrong receipt")
    matched, shown = event["matched"], event["shown"]
    check(type(matched) is int and 0 <= matched <= 65536, "unreasonable match count")
    check(type(shown) is str and len(shown) <= COUNT * 30, "bad sample list")
    frames = []
    for item in shown.split(",") if shown else ():
        m = TRIPLE.fullmatch(item)
        check(m, "malformed frame")
        seq, rx, presented = map(int, m.groups())
        check(seq < COUNT and rx <= presented <= 90_000_000, "impossible frame or time")
        if frames:
            prev, _, stamp = frames[-1]
            check(prev < seq and stamp < presented, "duplicate or out-of-order presentation")
        frames.append((seq, rx, presented))
    check(len(frames) <= matched, "more presented frames than receipts")
    return frames


def analyse(event):
    frames = decode(event)
    check(len(frames) >= 2, "no sustained display evidence")

    def window(samples):
        if len(samples) < 2:
            return None
        out = rates([p * 1000 for _, _, p in samples])
        out.update(first=samples[0][0], last=samples[-1][0],
                   rx_to_present_ns=quantiles([(p - r) * 1000 for _, r, p in samples]))
        return out

    # Use producer frame numbers, not the first 60 *surviving* callbacks.
    steady = [f for f in frames if f[0] >= 60]
    return dict(matched=event["matched"], presented=len(frames), unobserved=COUNT - len(frames),
                scope="first Metal presentedTime per observed marker; not photon latency",
                all=window(frames), steady=window(steady), steady_unobserved=COUNT - 60 - len(steady),
                warmup_source_frames=60)


def read_receipt(stream):
    import json

    def fields(pairs):
        check(len(pairs) == len(dict(pairs)), "duplicate field")
        return dict(pairs)

    data = stream.read(16385)
    check(len(data) <= 16384, "oversized receipt")
    return analyse(json.loads(data, object_pairs_hook=fields))


if __name__ == "__main__":
    import argparse
    import json
    import sys
    from pathlib import Path

    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("receipt", help="one g2_app_marker JSON object, or -")
    args = cli.parse_args()
    try:
        if args.receipt == "-":
            data = read_receipt(sys.stdin.buffer)
        else:
            with Path(args.receipt).open("rb") as stream:
                data = read_receipt(stream)
        print(json.dumps(data, allow_nan=False, sort_keys=True))
    except (ValueError, OSError, RecursionError) as exc:
        cli.error(str(exc))
