"""Endpoint-local nanosecond intervals. Do not mix guest and host clocks."""
import math
from statistics import fmean


def quantiles(values):
    if not values or min(values) < 0:
        raise ValueError("empty or negative duration")
    ordered = sorted(values)
    return {"n": len(values), **{f"p{q}": ordered[math.ceil(len(values)*q/100)-1] for q in (50, 95, 99)},
            "max": ordered[-1]}


def rates(ns):
    """Low FPS is the inverse mean of the slowest ceil(n*p) intervals."""
    steps = [b-a for a, b in zip(ns, ns[1:])]
    if not steps or min(steps) <= 0:
        raise ValueError("non-increasing or incomplete frame series")
    slow = sorted(steps, reverse=True)

    def low(divisor):
        if len(slow) < divisor:
            return None
        return round(1e9/fmean(slow[:math.ceil(len(slow)/divisor)]), 3)

    return dict(frames=len(ns), elapsed_ns=sum(steps), avg_fps=round(1e9/fmean(steps), 3),
                low_1pct_fps=low(100), low_01pct_fps=low(1000), frame_ns=quantiles(steps),
                over_33333us=sum(t > 33_333_333 for t in steps),
                over_50ms=sum(t > 50_000_000 for t in steps))


def sections(ns, warmup=60):
    if len(ns) <= warmup + 1:
        raise ValueError("insufficient post-warmup frames")
    return dict(all=rates(ns), warmup_frames=warmup, steady=rates(ns[warmup:]))
