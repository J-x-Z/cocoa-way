#!/usr/bin/env python3
"""Check one G2 DMA-BUF log only. No boot, sibling files or provenance verification."""
import json
from pathlib import Path
import re
import sys

MIB = 1 << 20
PAGE = 16384
PIXELS = 640 * 360
ICD = "/usr/share/vulkan/icd.d/virtio_icd.json"
QUANTILES = "_ns_p50_p95_p99"
SCOPE = "scope=guest-local host_transfer=not_tested zero_copy=not_tested"


def require(ok, label):
    if not ok:
        raise ValueError(label)


def unique(pairs):
    obj = dict(pairs)
    require(len(obj) == len(pairs), "duplicate JSON key")
    return obj


def records(raw):
    require(not re.search(r"Kernel panic|Oops:|BUG:|VK_ERROR|segmentation fault|llvmpipe|lavapipe"
                          r"|(?:serial|sequence)[ _-]gap|(?:lost|dropped|suppressed) \d+ messages", raw, re.I),
            "driver, guest or log failure")
    # Serial console and host JSON share a stream; a JSON object may abut a marker.
    host, guest, order = [], [], []
    for match in re.finditer(r'\{[^{}\r\n]*\}|G2_[^{}\r\n]*', raw):
        row = match[0]
        if row.startswith("{"):
            obj = json.loads(row, object_pairs_hook=unique)
            tag = obj.get("event")
            require(type(tag) is str and tag.startswith("g2_"), "invalid host event")
            for key, value in obj.items():
                kind = (bool if key in ("success", "fenced", "renderer_closed", "vulkan")
                        else str if key in ("event", "route")
                        else list if key.endswith(QUANTILES) else int)
                require(type(value) is kind and (kind is not int or 0 <= value < 2**64),
                        "invalid host field type or range")
                if key in ("error", "errors", "failures", "dropped", "skipped", "gaps", "serial_gaps"):
                    require(value == 0, "host failure or missing samples")
            host.append(obj)
        else:
            tag = row.split(" ", 1)[0]
            guest.append(row)
        order.append(tag)
    require(raw.count("g2_") == len(host) and raw.count("G2_") == len(guest)
            and raw.count("{") == raw.count("}") == len(host), "broken or merged record")
    require(len(guest) >= 3 and guest[0] == "G2_ICD_FORCED driver=" + ICD
            and guest[-1] == "G2_ICD_GUEST_RESULT exit=0"
            and all(s.startswith("G2_DMABUF_") for s in guest[1:-1]), "missing or failed guest result")
    require(order[:2] == ["g2_vm_started", "g2_venus_driver_ok"]
            and order[-2:] == ["g2_guest_stopped", "g2_venus_summary"], "missing start or actual stop")
    return host, [s.removeprefix("G2_DMABUF_") for s in guest[1:-1]], order


def expect(event, **fields):
    require(all(event.get(k) == v for k, v in fields.items()), "inconsistent " + event["event"])


def lifecycle(host, slot):
    expect(host[0], cpus=2, networks=0, ram_bytes=2048*MIB)
    expect(host[1], device_id=16, capset_id=4, blob_alignment=PAGE, region_bytes=16*MIB)
    zero = dict(resources=0, pins=0, aliases=0, maps=0, renderer_closed=True, native_opens=1, native_closes=1)
    stages = ("map_begin", "map_callback", "unmap_begin", "unmap_callback")
    live, commands, sizes = {}, [], []
    serial = clock = fences = closes = peak = 0
    for e in host[2:-2]:
        name = e["event"].removeprefix("g2_venus_")
        if name == "reply":
            cmd = e["command"]
            expect(e, generation=0, code={264: 0x1102, 265: 0x1103, 520: 0x1106}.get(cmd, 0x1100))
            require(cmd in (258, 264, 265, 268, 512, 513, 514, 515, 519, 520, 521)
                    and (not closes or cmd == 258), "unexpected command or reply after close")
            commands.append(cmd)
            if cmd == 268:
                expect(e, blob_mem=2, blob_flags=1, blob_id=0)
                sizes.append(e["blob_size"])
            if cmd == 519:
                require(e["request_bytes"] == 32 + e["submit_bytes"] and e["submit_bytes"] >= 0,
                        "submission length")
                fences += e["ring"] == 1
        elif name in stages:
            key, size, offset, ptr = (e[k] for k in ("serial", "bytes", "offset", "host_pointer"))
            expect(e, aperture=16*MIB, success=True)
            require(not closes and clock < e["monotonic_ns"], "mapping time or lifetime")
            clock = e["monotonic_ns"]
            if name == "map_begin":
                serial += 1
                require(key == serial and 0 < size <= 16*MIB and 0 <= offset <= 16*MIB - size
                        and 0 < ptr < 2**64 - size and (ptr | offset | size) % PAGE == 0
                        and size in sizes
                        and all(offset + size <= p or p + n <= offset for _, p, n, _ in live.values()),
                        "map serial gap or invalid range")
                live[key] = (0, offset, size, ptr)
                peak = max(peak, sum(item[2] for item in live.values()))
            step = stages.index(name)
            require(live.get(key) == (step, offset, size, ptr), "unpaired mapping or callback")
            if name == "unmap_callback":
                del live[key]
            else:
                live[key] = (step + 1, offset, size, ptr)
            expect(e, retained=len(live))
        elif name == "renderer_quiescent":
            require(not live and not closes and e["monotonic_ns"] > clock, "late mapping or duplicate close")
            expect(e, **zero, contexts=0, alias_pending=0, close_result=0)
            closes += 1
        elif slot and name == "g2_app_slot_bound":
            require(len(live) == 1 and live.get(1, ())[:3] == (2, 0, MIB), "slot not mapped at bind")
        else:
            require(slot and name == "g2_slot_checked" and closes, "unexpected host or failure event")
    summary = host[-1]
    expect(summary, **zero, failures=0, actual_live_resets=0, replies=len(commands),
           submissions=commands.count(519), gpu_context_fences=fences)
    require(closes == 1 and serial == commands.count(520) == commands.count(521) > 0
            and commands.count(512) == commands.count(513) == 1
            and commands.count(258) == len(sizes) == commands.count(514) == commands.count(515)
            and sizes and min(sizes) > 0 and max(peak, max(sizes)) <= summary["peak_blob_bytes"] <= 16*MIB,
            "missing lifecycle evidence")
    if slot:
        require(sizes == [MIB] and serial == 1 and summary["peak_blob_bytes"] == MIB
                and commands == [264, 512, 268, 520, 514, 515, 513, 521, 258], "wrong slot backing or commands")
    else:
        require(summary["submissions"] > 0, "no Venus capability queries")
    return dict(stopped=True, renderer_closed=True, matched_maps=serial, replies=len(commands),
                submissions=summary["submissions"], peak_blob_bytes=summary["peak_blob_bytes"],
                failures=0, unreleased=0)


def times(values, label, ceiling=None):
    require(type(values) is list and len(values) == 3 and all(type(x) is int for x in values)
            and 0 < values[0] <= values[1] <= values[2] < 2**64
            and (ceiling is None or all(a <= b for a, b in zip(values, ceiling))), label)
    return values


def slot_result(rows, host, order):
    match = re.fullmatch(r"SLOT_SUMMARY completed=200 mode=([01]) path=(PRIME_SYNC|DRMMAP) "
                         r"resource=([1-9][0-9]*) warmup=20 samples=180"
                         + "".join(f" {k}_p{q}_ns=([0-9]+)" for k in ("fill", "rtt") for q in (50, 95, 99)),
                         rows[-1])
    require(match, "incomplete slot summary")
    mode, path, resource = int(match[1]), match[2], int(match[3])
    require(resource < 2**32 and path == ("PRIME_SYNC" if mode else "DRMMAP")
            and len(rows) == (1 if mode else 2), "slot path or fallback mismatch")
    if not mode:
        require(re.fullmatch(r"SLOT_FALLBACK stage=prime_(?:handle_to_fd|mmap|sync_start|sync_end) "
                             r"errno=[1-9][0-9]* mode=0 path=DRMMAP before_write=1", rows[0]),
                "missing pre-write DRM fallback")
    require(order.count("g2_app_slot_bound") == 1 and order.count("g2_slot_checked") == 2
            and order[-4:-2] == ["g2_slot_checked"] * 2
            and order.index("g2_app_slot_bound") < order.index("G2_DMABUF_SLOT_SUMMARY"),
            "missing, duplicate or unordered slot checks")
    bound = next(e for e in host if e["event"] == "g2_app_slot_bound")
    expect(bound, resource=resource, bytes=MIB, type=3)
    require(bound.get("mode", mode) == mode, "bound slot mode")
    # The first schema binds the resource once, not in each per-route aggregate.
    vulkan = host[-4].get("vulkan", False)
    routes = {}
    for route, e in zip(("alias", "copy"), host[-4:-2]):
        count = 0 if route == "alias" else 4 * PIXELS
        expect(e, route=route, mode=mode, frames=90, samples_exclude_first=20,
               checked_pixels=90*PIXELS, explicit_bytes_per_frame=count)
        require(e.get("resource", resource) == resource and e.get("vulkan", False) is vulkan,
                "mixed resource or Vulkan mode")
        end = times(e["to_metal_completion" + QUANTILES], "Metal completion")
        copy = e["copy" + QUANTILES]
        vk = e.get("vulkan" + QUANTILES, [0, 0, 0])
        for enabled, values, label in ((count, copy, "copy"), (vulkan, vk, "Vulkan")):
            if enabled:
                times(values, label + " timing outside completion", end)
            else:
                require(values == [0, 0, 0] and all(type(x) is int for x in values), "unexpected " + label)
        routes[route] = dict(frames=90, checked_pixels=90*PIXELS, explicit_bytes_per_frame=count,
                             copy_ns_p50_p95_p99=copy, to_metal_completion_ns_p50_p95_p99=end)
        if vulkan:
            routes[route]["vulkan" + QUANTILES] = vk
    ns = [int(x) for x in match.groups()[3:]]
    return dict(mode=mode, path=path, resource=resource, guest_prime=bool(mode),
                completed=200, warmup=20, samples=180, routes=routes,
                fill_ns_p50_p95_p99=times(ns[:3], "fill timing"),
                rtt_ns_p50_p95_p99=times(ns[3:], "round-trip timing"),
                host_vulkan_buffer=vulkan, host_metal_checked=True,
                host_path="VK_EXT_external_memory_host_buffer_to_Metal" if vulkan else "direct_Metal",
                serial_evidence="aggregate_only")


def caps_result(rows):
    # Consume every guest record exactly once; a missing result is not a negative capability.
    def take(pattern, optional=False):
        found = rows and re.fullmatch(pattern, rows[0])
        require(found or optional, "missing or invalid caps record: " + pattern.split()[0])
        if found:
            rows.pop(0)
        return found

    def unavailable(stage, code="[1-9][0-9]*", optional=True):
        error = take(f"UNAVAILABLE path=drm stage=({stage}) errno=({code})", optional)
        if error:
            drm["unavailable"].append(dict(stage=error[1], errno=int(error[2])))
        return error

    take("BEGIN " + SCOPE + r" uid=[1-9][0-9]* icd=" + re.escape(ICD))
    drm = dict(advertised=None, exported=False, imported=False, pixels_checked=False, unavailable=[])
    if not unavailable("open_renderD128|version"):
        take("DRM node=renderD128 driver=virtio_gpu")
        if not unavailable("prime_caps"):
            prime = take("PRIME import=([01]) export=([01])")
            drm["advertised"] = {"import": prime[1] == "1", "export": prime[2] == "1"}
        blocked = False
        if unavailable("create_dumb_render"):
            fallback = take(r"DRM fallback=/dev/dri/card(?:[0-9]|1[0-5])", True)
            # primary_node() emits the card before open; only no matching node skips it.
            if fallback:
                blocked = unavailable("open_matching_card|create_dumb_card")
            else:
                unavailable("open_matching_card", "2", optional=False)
                blocked = True
        if not blocked:
            dumb = take(r"DUMB pitch=([0-9]+) bytes=([0-9]+)")
            pitch, size = map(int, dumb.groups())
            if not unavailable("handle_to_fd"):
                take("EXPORT path=drm handle=DMA_BUF result=ok")
                drm["exported"] = True
                if not unavailable("open_import|fd_to_handle"):
                    take("IMPORT path=drm handle=DMA_BUF result=ok")
                    drm["imported"] = True
                if not (128 <= pitch <= 65536 and pitch % 4 == 0 and size >= pitch * 32):
                    take("SKIP path=drm reason=invalid_layout")
                else:
                    for access in ("write", "read"):
                        if unavailable("mmap_" + access):
                            break
                        if access == "read" and not rows[0].startswith("UNAVAILABLE "):
                            # FNV-1a over the probe's 32x32 reference words, not raw bytes.
                            take(f"CHECK path=drm pixels=1024 pitch={pitch} errors=0 word_hash=9193adc5")
                        if unavailable("sync_start|sync_end"):
                            take(f"CPU path=drm access={access} sync_pair=0")
                            break
                        take(f"CPU path=drm access={access} sync_pair=1")
                    else:
                        drm["pixels_checked"] = True
    take("PHASE name=drm exit=0")
    take("DEVICES count=1")
    take(r"GPU index=0 vendor=0x[0-9a-f]+ device=0x[0-9a-f]+ type=[0123] driver=22 "
         r"api=0x[0-9a-f]+ name=Virtio-GPU Venus \([^()]+\)")
    ext = take("EXT memory_fd=([01]) dma_buf=([01]) drm_modifier=([01]) semaphore_fd=([01])")
    fd, dma, modifier, sem = (v == "1" for v in ext.groups())
    mask = r"(0|0x[0-9a-f]{1,8})"
    sync = take(r"SEMAPHORE handle=SYNC_FD query_only=1 import=([01]) export=([01]) features="
                + mask + " compatible=" + mask)
    require(int(sync[3], 0) == 2*int(sync[1]) + int(sync[2]), "inconsistent SYNC_FD query")
    buffers = {}
    for handle, path in (("DMA_BUF", "vk_dma_buf"), ("OPAQUE_FD", "vk_opaque_fd")):
        b = take(f"BUFFER handle={handle} usage=transfer_src_dst import=([01]) export=([01]) "
                 "dedicated_only=([01]) features=" + mask + " compatible=" + mask + " export_from_imported=" + mask)
        require(int(b[4], 0) == 4*int(b[1]) + 2*int(b[2]) + int(b[3]), "inconsistent buffer query")
        buffers[path] = dict(importable=b[1] == "1", exportable=b[2] == "1", imported=False)
    for fmt in ("BGRA8", "RGBA8"):
        image = f"IMAGE handle=DMA_BUF format={fmt} usage=transfer_src tiling="
        if dma:
            for tiling in ("linear", "optimal"):
                take(image + tiling + r" vk=-?[0-9]+(?: [a-z_]+=(?:0x)?[0-9a-f]+)*")
        if modifier:
            mod = take(f"MODIFIERS format={fmt} total=([0-9]+) listed=([0-9]+)")
            require(int(mod[2]) == min(16, int(mod[1])), "modifier count")
            for _ in range(int(mod[2])):
                take(image + r"drm vk=-?[0-9]+ modifier=\w+ planes=[0-9]+.*" if dma
                     else r"MODIFIER value=(?:0x)?[0-9a-f]+ dma_buf=absent")
    # The probe prints *all* unsupported queries before trying any export.
    enabled = []
    for path, result in buffers.items():
        if fd and (path == "vk_opaque_fd" or dma) and result["exportable"]:
            enabled.append(path)
        else:
            take("SKIP path=" + path + " reason=no_exportable_buffer_or_extension")
            result["reason"] = "no_exportable_buffer_or_extension"
    # A positive FD roundtrip would need separate export/import/readback evidence.
    if enabled and take("UNAVAILABLE path=venus stage=vkCreateDevice vk=-[1-9][0-9]*", True):
        for path in enabled:
            buffers[path]["reason"] = "vkCreateDevice"
    else:
        for path in enabled:
            if take(f"SKIP path={path} reason=no_vkGetMemoryFdKHR", True):
                buffers[path]["reason"] = "no_vkGetMemoryFdKHR"
            else:
                fail = take(f"UNAVAILABLE path={path} stage=(vkCreateBuffer|vkAllocateMemory|"
                            "vkBindBufferMemory|get_fd) vk=-[1-9][0-9]*")
                buffers[path]["reason"] = fail[1]
    take("PHASE name=venus exit=0")
    take("DONE " + SCOPE + " exit=0")
    require(not rows, "extra caps records")
    return dict(drm=drm, guest_prime=drm["exported"], host_transfer="not_tested", zero_copy="not_tested",
                extensions=dict(memory_fd=fd, dma_buf=dma, drm_modifier=modifier, semaphore_fd=sem),
                sync_fd=dict(query_only=True, importable=sync[1] == "1", exportable=sync[2] == "1"),
                buffers=buffers, host_vulkan_buffer=False, host_metal_checked=False)


def check(raw):
    """Return a sanitized result or raise ValueError; never infer provenance from a filename."""
    try:
        host, rows, order = records(raw)
        slot = rows[0].startswith("SLOT_")
        status = lifecycle(host, slot)
        result = slot_result(rows, host, order) if slot else caps_result(rows)
        return dict(accepted=True, scope="log_only", schema="slot" if slot else "caps",
                    guest_exit=0, host=status, **result)
    except (KeyError, IndexError, TypeError, RecursionError, json.JSONDecodeError) as exc:
        raise ValueError("missing field or malformed record") from exc


def main():
    try:
        require(len(sys.argv) == 2, "usage: DmaBufCheck.py <log>")
        result = check(Path(sys.argv[1]).read_text(encoding="utf-8"))
    except (OSError, UnicodeError):
        result = dict(accepted=False, scope="log_only", error="cannot read UTF-8 log")
    except ValueError as exc:
        result = dict(accepted=False, scope="log_only", error=str(exc))
    print(json.dumps(result, sort_keys=True, allow_nan=False))
    return 0 if result["accepted"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
