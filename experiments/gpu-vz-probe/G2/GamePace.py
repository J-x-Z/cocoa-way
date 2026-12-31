"""Export a verified desktop game recording for offline ag_pace decision replay.

Offer only frames that entered the render queue. A frame coalesced before
encoding has no measured finish to replay. No invented GPU or display times.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re

from GameCheck import namespace, stamp, timeline
from Paths import checked, worktree_root
from VenusSessionCheck import require


def export(raw, depth=None):
    data = timeline(raw, False, depth)
    arrived = {int(n): stamp(t) for n, t in re.findall(r"CW_GAME_IN (\d+) ([0-9.]+) ", raw)}
    done = {int(n): stamp(t) for n, t in re.findall(r"CW_DRAW (\d+) (?:[0-9.]+ ){3}([0-9.]+)", raw)}
    keys = [stamp(t) for t in re.findall(r"CW_GAME_KEY \d+ [01] ([0-9.]+)", raw)]
    # A retried drawable uses the same frame id. Use the last real completion.
    events = [(arrived[n], 0, "offer", n) for n in done]
    events += [(t, 1, "finish", n) for n, t in done.items()]
    events += [(t, 2, "input", 0) for t in keys]
    events.sort()
    origin = events[0][0]
    trace = "kind,serial,ns\n" + "".join(f"{op},{n},{t-origin}\n" for t, _, op, n in events)
    return trace, dict(frames=len(done), omitted_before_draw=len(arrived)-len(done), input=len(keys),
                       period_ns=round(1e12/data["host_commands"]["refresh_mhz"]),
                       offer="complete host image", finish="host composite GPU end, not presentedTime")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("trial")
    cli.add_argument("--depth", type=int, choices=(1, 2))
    args = cli.parse_args()
    require(re.fullmatch(r"[0-9]{3}", args.trial), "expected three-digit trial")
    root = worktree_root(str(Path(__file__).resolve().parent)) / "evidence"
    name = "run" + args.trial + ".log"
    log = checked(root / name).read_bytes()
    require(len(log) <= 64 << 20, "oversized game log")
    ns = namespace(args.trial, False, args.depth)
    where = checked(root / ns, directory=True)
    report = json.loads(checked(where / "game.json").read_bytes())
    require(report["namespace"] == ns and report["evidence"][name] == hashlib.sha256(log).hexdigest(),
            "unverified game trace")
    text, stats = export(log.decode(errors="replace"), args.depth)
    path = where / "pace.csv"
    with path.open("x", encoding="ascii") as output:
        output.write(text)
    print(json.dumps(dict(stats, path=str(path), sha256=hashlib.sha256(text.encode()).hexdigest())))


if __name__ == "__main__":
    main()
