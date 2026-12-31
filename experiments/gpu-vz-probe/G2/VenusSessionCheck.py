"""Check real bounded renderer activity, pairing and quiescence for one offline graphics trial."""
from VenusWSICheck import pool_rollover

MIB = 1 << 20
ZINK_FRAMES = 120


def require(condition, label):
    if not condition:
        raise ValueError(label)


def lifecycle(events, *, cube=False, hd=False, game=False, fex=False, pe_scene=False):
    require(sum(map(bool, (cube, game, fex))) <= 1, "mutually exclusive workload budgets")
    require(not hd or cube, "HD allocation is specific to the app cube")
    require(not pe_scene or fex, "PE scenes require FEX")
    aperture = (256 if game else 128 if hd else 16 if fex and not pe_scene else 32)*MIB
    def all_of(name):
        return [e for e in events if e["event"] == "g2_" + name]

    def only(name):
        items = all_of(name)
        require(len(items) == 1, "expected one " + name)
        return items[0]

    guest, driver = only("vm_started"), only("venus_driver_ok")
    require(guest["cpus"] == 2 and guest["ram_bytes"] == 2048*MIB and guest["networks"] == 0,
            "expected offline 2-vCPU/2-GiB Guest")
    require(driver["capset_id"] == 4 and driver["device_id"] == 16 and driver["blob_alignment"] == 16384
            and driver["region_bytes"] == aperture, "unexpected transport")
    require(not any(all_of(tag) for tag in ("deadline", "guest_error", "forced_stop", "present_window",
                                             "venus_cleanup_debt", "venus_map_rejected", "venus_queue_failed")),
            "unhealthy renderer or unexpected window")
    done, summary = only("guest_stopped"), only("venus_summary")
    quiet = all_of("venus_renderer_quiescent")
    require(quiet and events.index(quiet[-1]) < events.index(done) < events.index(summary),
            "incomplete shutdown")
    zeros = ("maps", "pins", "resources", "aliases")
    for i, item in enumerate(quiet, 1):
        require(item["renderer_closed"] is True and item["native_opens"] == item["native_closes"] == i and
                not any(item[k] for k in (*zeros, "contexts", "alias_pending", "close_result")),
                "native ownership after close")
    replies = all_of("venus_reply")
    min_fences = 360 if game else 192 if cube else 1 if fex else ZINK_FRAMES
    if game:
        require(32*MIB <= summary["peak_blob_bytes"] <= 192*MIB and len(quiet) == 1 and
                not summary["actual_live_resets"], "unexpected game resource lifetime")
        creates = [e for e in replies if e["command"] == 0x10c]
        require(any(e["blob_id"] and e["blob_size"] == 32*MIB for e in creates) and
                all(0 < e["blob_size"] <= (64 if e["blob_id"] else 8)*MIB for e in creates),
                "missing staging allocation or invalid per-blob quota")
    elif cube:
        require(0 < summary["peak_blob_bytes"] <= (90 if hd else 24)*MIB and len(quiet) == 1 and
                not summary["actual_live_resets"], "unexpected cube resource lifetime")
    elif fex:
        require(0 < summary["peak_blob_bytes"] <= aperture and len(quiet) == 1 and
                not summary["actual_live_resets"], "unexpected FEX resource lifetime")
        if pe_scene:
            require(all(0 < e["blob_size"] <= 8*MIB for e in replies if e["command"] == 0x10c),
                    "unexpected FEX scene blob")
    else:
        require(16*MIB < summary["peak_blob_bytes"] <= 22*MIB and pool_rollover(events),
                "expected bounded Zink pool handover")
    fence_only = [item for item in replies if item["command"] == 0x207 and item.get("submit_bytes") == 0]
    submits = [item for item in replies if item["command"] == 0x207]
    require(replies and all(0x1100 <= item["code"] < 0x1200 for item in replies) and
            all(item["fenced"] and item["ring"] == 1 and item["request_bytes"] == 32 for item in fence_only) and
            len(submits) == summary["submissions"] and
            sum(e["ring"] == 1 for e in submits) == summary["gpu_context_fences"] and
            len(replies) == summary["replies"] and summary["renderer_closed"] is True and
            summary["native_closes"] == summary["native_opens"] == len(quiet) and
            not any(summary[k] for k in (*zeros, "failures")) and
            summary["submissions"] >= summary["gpu_context_fences"] >= min_fences,
            "expected actual GPU completion and no failed submissions")
    live, seen = {}, set()
    for e in events:
        if e["event"] in ("g2_venus_map_callback", "g2_venus_unmap_callback"):
            key = e["serial"]
            require(e["success"] is True and e["aperture"] == aperture, "bad mapping")
            if e["event"] == "g2_venus_map_callback":
                require(key not in seen, "duplicate map")
                live[key] = e
                seen.add(key)
            else:
                start = live.pop(key, None)
                require(start and start["monotonic_ns"] < e["monotonic_ns"] and
                        all(e[k] == start[k] for k in ("host_pointer", "offset", "bytes")), "unpaired map")
        if e["event"] == "g2_venus_renderer_quiescent":
            require(not live, "map survived a provider close")
    require(seen and not live, "map leaked")
    return dict(matched_maps=len(seen), gpu_fences=summary["gpu_context_fences"], fence_only=len(fence_only),
                peak_blob_bytes=summary["peak_blob_bytes"], releases=len(quiet))


def verify_job(job, renderer="KosmicKrisp"):
    require(job["returncode"] == 0 and job["owned_child_reaped"] is True and
            not job["supervisor_failure"] and not job["cleanup_errors"] and
            job["renderer"] == renderer and 0 < job["seconds"] < 180 and
            0 <= job["whole_volume_growth_maximum"] <= job["growth_limit"] == 256*MIB,
            "unverified execution")
