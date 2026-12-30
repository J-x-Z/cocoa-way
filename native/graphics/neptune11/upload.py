"""Optional stage counters for the pinned native resource implementation."""
import hashlib
from pathlib import Path

RESOURCE = "355fa3343cf93ad9916bd10db2def9fc5f192b2f963d649dc45be2c404399549"

STATS = r'''
#include "npt_profile.h"

struct cw_stages {
    uint64_t attempts, bound, shared, sync, renamed, bytes, map, copy, unmap;
};

static _Thread_local struct cw_stages stages;

void cw_upload_finish(uint32_t ctx, uint64_t id)
{
    const struct cw_stages s = stages;
    if (s.attempts || s.shared || s.sync || s.renamed)
        npt_log("CW-STAGES ctx=%u ring=%" PRIu64 " bind=%" PRIu64 "/%" PRIu64
                " external_map=%" PRIu64 " sync_copy=%" PRIu64 " rename_copy=%" PRIu64
                " bytes=%" PRIu64 " map_ns=%" PRIu64 " copy_ns=%" PRIu64 " unmap_ns=%" PRIu64,
                ctx, id, s.bound, s.attempts, s.shared, s.sync, s.renamed,
                s.bytes, s.map, s.copy, s.unmap);
    stages = (struct cw_stages){0};
}
'''


def attach(r, ring="idle_ring.c"):
    """Instrument only the private build. Never log a handle or shared data."""
    ref, = [cmd for cmd in r["compile"] if cmd[-3] == ring and cmd[-2] == "-o"]
    path, = [Path(p) / "npt_resource.c" for p in ref if p.endswith("/virgl/src/neptune")]
    data = path.read_bytes()
    if path.resolve(strict=True) != path or hashlib.sha256(data).hexdigest() != RESOURCE:
        raise ValueError("unexpected resource implementation")
    src = data.decode("ascii")
    def replace(old, new):
        nonlocal src
        if src.count(old) != 1:
            raise ValueError(old)
        src = src.replace(old, new)

    def after(old, more):
        replace(old, old + "\n" + more)

    after('#include "npt_library.h"', STATS)
    after('   *out_external_cookie = external_cookie;', '   if (external) ++stages.shared;')
    after('      memset(&mapped, 0, sizeof(mapped));',
          '      const uint64_t begin = npt_profile_now_ns();')
    after('                          d3d11_map_type, 0, &mapped);',
          '      const uint64_t mapped_at = npt_profile_now_ns();')
    after('         memcpy(mapped.pData, slot_src, (size_t)bound);',
          '         ++stages.renamed;\n         stages.bytes += bound;')
    replace('      unmap_fn(imm_ctx, resource, subresource);\n      return NPT_S_OK;',
            """      const uint64_t done = npt_profile_now_ns();
      unmap_fn(imm_ctx, resource, subresource);
      const uint64_t end = npt_profile_now_ns();
      stages.map += mapped_at - begin;
      stages.copy += done - mapped_at;
      stages.unmap += end - done;
      return NPT_S_OK;""")
    after('      memcpy(entry->mapped_data, slot_src, (size_t)bound);',
          '      ++stages.sync;\n      stages.bytes += bound;')
    after('            buffer, fd, shmem->size, cookie);',
          '         ++stages.attempts;\n         stages.bound += !NPT_FAILED(hr);')
    slot = r["files"][ring]
    key = "   cw_npt11_finish(&totals, ctx->ctx_id, ring->id);"
    if slot.count(key) != 1 or "cw_resource.c" in r["files"]:
        raise ValueError("unexpected ring")
    slot = slot.replace(key, key + "\n   extern void cw_upload_finish(uint32_t, uint64_t);"
                       "\n   cw_upload_finish(ctx->ctx_id, ring->id);")
    r["files"].update({ring: slot, "cw_resource.c": src})
    r["compile"].append([*ref[:-3], "cw_resource.c", "-o", "cw_resource.o"])
    r["link"].insert(r["link"].index("cw_plan.o") + 1, "cw_resource.o")
    return r
