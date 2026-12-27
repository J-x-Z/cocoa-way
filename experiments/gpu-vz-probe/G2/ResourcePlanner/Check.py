#!/usr/bin/env python3
"""Export a bounded 1080p G2 log or a synthetic resource JSONL trace to stdout.

Usage: python3 -B Check.py {log|fixture} FILE   (use - for stdin)
Exit 0 means exported, not that the workload passed. Invalid input exits 2.

log: one stopped G2 1080p bridge run, no resets. No provenance validation.
fixture: one synthetic transition per line, e.g.:
{"vm":1,"scope":"guest","owner":2,"id":3,"generation":0,"op":"alloc","kind":"blob","bytes":8388608,"zero_id":true}
{"vm":1,"scope":"guest","owner":2,"id":3,"generation":0,"op":"release"}
See Planner.py for the transition fields. Both inputs are limited to 8 MiB,
8192 bytes per line, 32768 lines and 4096 exported resource events.
"""

import json
import sys

sys.dont_write_bytecode = True
from Planner import (APERTURE, BASE, BLOB_LIMIT, MAX_EVENTS, TURNOVER,
                     bridge_admission, number, plan, require)

CREATE_BLOB, UNREF, SUBMIT, MAP, UNMAP = 0x10C, 0x102, 0x207, 0x208, 0x209
MAP_EVENTS = {"g2_venus_map_begin", "g2_venus_map_callback",
              "g2_venus_unmap_begin", "g2_venus_unmap_callback"}
MARKERS = {"g2_vm_started", "g2_venus_driver_ok", "g2_present_surface_bound",
           "g2_present_extent", "g2_present_disconnected", "g2_venus_renderer_quiescent",
           "g2_guest_stopped", "g2_venus_summary"}


def unique(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs))
    return result


def records(stream, log):
    remaining = 8 * 1024**2
    for _ in range(32768):
        line = stream.readline(8193)
        if not line:
            return
        remaining -= len(line)
        require(len(line) <= 8192 and remaining >= 0)
        if log:
            # Guest serial can immediately precede a Host JSON record.
            start = line.find(b"{")
            if start < 0:
                continue
            line = line[start:]
        row = json.loads(line, object_pairs_hook=unique)
        require(isinstance(row, dict))
        yield row
    require(not stream.read(1))


class Mappings:
    """Track aperture intervals by callback serial, never by pointer or blob ID."""

    def __init__(self):
        self.ranges = {}
        self.pending = {}
        self.seen = set()
        self.live = self.peak = self.pools = self.peak_pools = 0

    def observe(self, row):
        event = row["event"]
        serial = number(row, "serial", 1)
        offset = number(row, "offset")
        size = number(row, "bytes", 1, BLOB_LIMIT)
        require(number(row, "aperture") == APERTURE and offset + size <= APERTURE)
        require(row.get("success") is True)
        mapping = event.startswith("g2_venus_map_")
        span = offset, offset + size
        if event.endswith("_begin"):
            require(serial not in self.pending)
            if mapping:
                require(serial not in self.seen and len(self.seen) < MAX_EVENTS // 2)
                require(all(span[1] <= lo or hi <= offset for lo, hi in self.ranges.values()))
                self.seen.add(serial)
                self.ranges[serial] = span  # reserve through the unmap callback
            else:
                require(self.ranges.get(serial) == span)
            self.pending[serial] = mapping, span
            return None
        require(self.pending.pop(serial, None) == (mapping, span))
        if not mapping:
            del self.ranges[serial]
        sign = 1 if mapping else -1
        self.live += sign * size
        self.pools += sign * (size == BLOB_LIMIT)
        self.peak = max(self.peak, self.live)
        self.peak_pools = max(self.peak_pools, self.pools)
        return dict(op="map" if mapping else "unmap", scope="host", kind="blob",
                    map_serial=serial, bytes=size, mapped_bytes=self.live)


def observe(rows):
    """One stopped bridge run only. A successful unref has no resource key."""
    markers, events, maps = {}, [], Mappings()
    replies = submits = unrefs = errors = alloc_failures = 0
    map_replies = unmap_replies = 0
    metal = drawables = created = 0
    generation = first_error = model = None
    pool_owners = set()
    for row in rows:
        tag = row.get("event")
        require(isinstance(tag, str) and "g2_venus_summary" not in markers)
        if tag in MARKERS:
            require(tag not in markers)
            markers[tag] = row
            continue
        if tag == "g2_wayland_metal":
            metal += 1
            require(number(row, "sequence") == metal)
        elif tag == "g2_present_drawable":
            drawables += 1
            require(number(row, "sequence") == drawables)
        elif tag in MAP_EVENTS:
            callback = maps.observe(row)
            if callback:
                events.append(dict(callback, after_metal=metal))
        elif tag == "g2_venus_reply":
            replies += 1
            command, code = number(row, "command"), number(row, "code")
            current = number(row, "generation")
            if generation is None:
                generation = current
            require(current == generation)
            ok = 0x1100 <= code < 0x1200
            if not ok:
                errors += 1
                if first_error is None:
                    first_error = dict(command=command, code=code, after_metal=metal,
                                       after_drawables=drawables)
            if command == UNREF and ok:
                unrefs += 1
            elif command == MAP and ok:
                map_replies += 1
            elif command == UNMAP and ok:
                unmap_replies += 1
            elif command == SUBMIT and ok:
                submits += 1
            elif command == CREATE_BLOB:
                size = number(row, "blob_size", 1)
                owner = number(row, "context")
                zero = number(row, "blob_id", high=2**64 - 1) == 0
                require(not ok or size <= BLOB_LIMIT)
                events.append(dict(op="alloc" if ok else "alloc_failure", scope="guest",
                                   kind="blob", owner=owner, generation=current, zero_id=zero,
                                   bytes=size, code=code, after_metal=metal, after_drawables=drawables))
                # Before the first unref, the acknowledged byte sum is unambiguous.
                # Matching map sizes alone cannot identify a particular allocation.
                if zero and size == BLOB_LIMIT and not unrefs:
                    if model is None and owner in pool_owners and maps.pools:
                        model = dict(after_metal=metal, acknowledged_bytes=created,
                                     mapped_bytes=maps.live, request_bytes=size,
                                     projected_bytes=created + size,
                                     over_base_bytes=max(0, created + size - BASE),
                                     admission=bridge_admission(created, size, zero, True),
                                     observed_reply_code=code)
                    if ok:
                        pool_owners.add(owner)
                if ok:
                    created += size
                else:
                    alloc_failures += 1
        require(len(events) <= MAX_EVENTS)
    require(markers.keys() == MARKERS and not maps.pending and not maps.ranges)
    extent, summary = markers["g2_present_extent"], markers["g2_venus_summary"]
    require(number(extent, "width") == 1920 and number(extent, "height") == 1080)
    require(number(markers["g2_venus_driver_ok"], "region_bytes") == APERTURE)
    bound = markers["g2_present_surface_bound"]
    require(number(bound, "pixel_bytes") == 1920 * 1080 * 4 and number(bound, "generation") == generation)
    disconnect = markers["g2_present_disconnected"]
    require(number(disconnect, "frames") == metal == drawables and metal > 0)
    require(number(summary, "replies") == replies and number(summary, "submissions") == submits)
    require(number(summary, "actual_live_resets") == 0 and maps.seen)
    require(map_replies == unmap_replies == len(maps.seen))
    peak = number(summary, "peak_blob_bytes", 1, TURNOVER)
    require(maps.peak <= peak <= created)
    closed = markers["g2_venus_renderer_quiescent"]
    require(type(summary.get("renderer_closed")) is bool)
    end = {key: number(summary, key) for key in ("resources", "aliases", "maps", "pins", "failures")}
    end.update(renderer_closed=summary["renderer_closed"], alias_pending=number(closed, "alias_pending"))
    return dict(source="g2_log", events=events, generation=generation,
                observed=dict(metal_callbacks=metal, drawable_receipts=drawables,
                              disconnect_eof=disconnect.get("reason") == "eof",
                              replies=replies, reply_errors=errors, first_reply_error=first_error,
                              alloc_failures=alloc_failures, successful_unrefs=unrefs,
                              submissions=submits, gpu_context_fences=number(summary, "gpu_context_fences"),
                              peak_blob_bytes=peak, peak_mapped_bytes=maps.peak,
                              peak_simultaneous_8mib_maps=maps.peak_pools, final=end),
                turnover_model=model,
                not_captured=["vm_identity", "create_to_resource_id", "map_to_allocation", "per_resource_submit_complete",
                              "per_resource_wait_release_reuse", "per_resource_aliases",
                              "native_object_lifetimes", "allocation_failure_cause"])


def export(stream, mode):
    require(mode in ("log", "fixture"))
    rows = records(stream, mode == "log")
    result = observe(rows) if mode == "log" else plan(rows)
    result.update(schema="cocoa-way.g2.resources.v1",
                  bridge_1080p_policy=dict(blob_bytes=BLOB_LIMIT, base_bytes=BASE,
                                          turnover_bytes=TURNOVER, aperture_bytes=APERTURE))
    return result


def main(args):
    if args == ["--help"]:
        print(__doc__)
        return 0
    if len(args) != 2 or args[0] not in ("log", "fixture"):
        print(__doc__, file=sys.stderr)
        return 2
    mode, path = args
    try:
        if path == "-":
            result = export(sys.stdin.buffer, mode)
        else:
            with open(path, "rb") as stream:
                result = export(stream, mode)
    except (OSError, ValueError, TypeError, RecursionError, OverflowError):
        print("invalid, incomplete, unsupported or unreadable resource trace", file=sys.stderr)
        return 2
    try:
        print(json.dumps(result, sort_keys=True, allow_nan=False))
    except BrokenPipeError:
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
