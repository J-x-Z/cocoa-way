"""Offline G2 lifetime model. Local observations, not an optimizer ABI.

Synthetic JSONL uses trace-local integer vm, owner, id and generation, plus
scope (vm/host/guest/gpu) on every row. The owner is e.g. a device or context.
alloc, alloc_failure and reuse add kind and bytes; blob also requires zero_id.
submitted/completed/wait use a per-lifetime token for a unit of work; alias
and unalias use a separate token space for external pins. release ends a
lifetime. Reuse is explicit, exact-shape, same owner and a newer generation.
"""

from collections import Counter
from dataclasses import dataclass, field

MIB = 1024 ** 2
BLOB_LIMIT = 8 * MIB
BASE = 50 * MIB
TURNOVER = BASE + BLOB_LIMIT
APERTURE = 64 * MIB
MAX_EVENTS = 4096
KINDS = {"blob", "staging", "shm", "iosurface", "metal_buffer", "metal_image",
         "vulkan_buffer", "vulkan_image", "swapchain", "command_pool",
         "command_buffer", "frame_resource", "fence", "timeline"}
SCOPES = {"vm", "host", "guest", "gpu"}
CREATE = {"alloc", "alloc_failure", "reuse"}
WORK = {"submitted", "completed", "wait"}
PIN = {"alias", "unalias"}


def require(ok):
    if not ok:
        raise ValueError("invalid resource trace")


def number(row, name, low=0, high=2**32 - 1):
    value = row.get(name)
    require(type(value) is int and low <= value <= high)
    return value


def bridge_admission(live, size, zero_id, prior_pool):
    """1080p bridge only. Byte budget, not a guarantee of placement or allocation."""
    if not 0 < size <= BLOB_LIMIT:
        return "blob_limit"
    if live + size <= BASE:
        return "base"
    if zero_id and size == BLOB_LIMIT and prior_pool and live + size <= TURNOVER:
        return "turnover"
    return "aggregate_limit"


def validate(row):
    fields = {"vm", "scope", "owner", "id", "generation", "op"}
    for key in fields - {"scope", "op"}:
        number(row, key)
    op = row.get("op")
    require(row.get("scope") in SCOPES)
    if op in CREATE:
        fields.update(("kind", "bytes"))
        kind = row.get("kind")
        require(kind in KINDS)
        number(row, "bytes", 0 if kind in {"fence", "timeline"} else 1)
        if kind == "blob":
            fields.add("zero_id")
            require(type(row.get("zero_id")) is bool)
    elif op in WORK or op in PIN:
        fields.add("token")
        number(row, "token", 1)
    else:
        require(op == "release")
    require(row.keys() == fields)


@dataclass
class Lifetime:
    generation: int
    kind: str
    size: int
    zero_id: bool
    released: bool = False
    submitted: set = field(default_factory=set)
    pending: set = field(default_factory=set)
    aliases: set = field(default_factory=set)
    used_aliases: set = field(default_factory=set)

    @property
    def pool(self):
        return self.zero_id and self.size == BLOB_LIMIT

    def step(self, op, token):
        if self.released:
            return "already_released"
        if op == "submitted":
            if token in self.submitted:
                return "duplicate_submission"
            self.submitted.add(token)
            self.pending.add(token)
        elif op == "wait":
            if token not in self.submitted:
                return "unknown_submission"
            return "wait_pending" if token in self.pending else "wait_complete"
        elif op == "completed":
            if token not in self.pending:
                return "not_pending"
            self.pending.remove(token)
        elif op == "alias":
            if token in self.used_aliases:
                return "duplicate_alias"
            self.used_aliases.add(token)
            self.aliases.add(token)
        elif op == "unalias":
            if token not in self.aliases:
                return "unknown_alias"
            if self.pending:
                return "in_flight"
            self.aliases.remove(token)
        elif op == "release":
            if self.pending:
                return "in_flight"
            if self.aliases:
                return "pinned"
            self.released = True
        return "ok"


def plan(rows):
    """Check proposed transitions. Rejected steps never free or charge backing."""
    slots, events = {}, []
    blobs, pools = Counter(), Counter()
    live = peak = rejected = failures = 0
    for row in rows:
        require(len(events) < MAX_EVENTS)
        validate(row)
        vm, op, generation = row["vm"], row["op"], row["generation"]
        owner = vm, row["scope"], row["owner"]
        key = owner + (row["id"],)
        old = slots.get(key)
        decision = "ok"
        if op == "alloc_failure":
            decision = "not_allocated"
            failures += 1
        elif op in CREATE:
            new = Lifetime(generation, row["kind"], row["bytes"], row.get("zero_id", False))
            if old and not old.released:
                decision = "still_live"
            elif old and generation <= old.generation:
                decision = "stale_generation"
            elif op == "reuse" and not old:
                decision = "no_prior_lifetime"
            elif op == "reuse" and (old.kind, old.size, old.zero_id) != (new.kind, new.size, new.zero_id):
                decision = "incompatible_reuse"
            elif new.kind == "blob":
                decision = bridge_admission(blobs[vm], new.size, new.zero_id, pools[owner])
            if decision in {"ok", "base", "turnover"}:
                slots[key] = new
                live += new.size
                peak = max(peak, live)
                if new.kind == "blob":
                    blobs[vm] += new.size
                    pools[owner] += new.pool
        elif not old:
            decision = "unknown_resource"
        elif old.generation != generation:
            decision = "wrong_generation"
        else:
            decision = old.step(op, row.get("token"))
            if op == "release" and decision == "ok":
                live -= old.size
                if old.kind == "blob":
                    blobs[vm] -= old.size
                    pools[owner] -= old.pool
        if decision not in {"ok", "base", "turnover", "wait_pending", "wait_complete", "not_allocated"}:
            rejected += 1
        events.append(dict(row, decision=decision, live_bytes=live))
    require(events)
    active = [s for s in slots.values() if not s.released]
    return dict(source="synthetic", events=events, rejected=rejected, alloc_failures=failures,
                peak_declared_bytes=peak, live_bytes=live, unreleased=len(active),
                pending=sum(len(s.pending) for s in active), aliases=sum(len(s.aliases) for s in active),
                not_captured=["physical_residency", "implicit_aliases", "gpu_timing"])
