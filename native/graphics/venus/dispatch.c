/* C fallback for dispatch.aeth. Operates only on host-owned snapshots. */
#include "dispatch.h"

uint32_t cw_gpu_acquire_v1(CWGPUPage *pages, uint32_t capacity,
                           const CWGPUHold *holds, uint32_t count, uint32_t context)
{
    if (!context || !capacity || capacity > 64 || count > capacity) return 1;
    uint32_t i = 0, error = 1;
    for (; i < count; ++i) {
        const CWGPUHold *h = holds + i;
        if (h->slot >= capacity || h->context != context || !h->id || !h->generation) break;
        CWGPUPage *p = pages + h->slot;
        if (p->context != context || p->id != h->id || p->blob != h->blob ||
            p->generation != h->generation) break;
        if (!p->mapped || p->pins) { error = 2; break; }
        p->pins = 1;
    }
    if (i == count) return 0;
    while (i) pages[holds[--i].slot].pins = 0;
    return error;
}

enum { SUBMIT_3D = 0x207, OK_NODATA = 0x1100 };

uint32_t cw_gpu_decode_v1(const uint32_t *arena, uint32_t bytes, CWGPUPacket *entries,
                          uint32_t count, uint32_t queue)
{
    if (!count || count > 8 || queue > 1)
        return 0;

    /* Only the final count publishes the batch, not a decoded prefix. */
    uint32_t end = 0;
    for (uint32_t i = 0; i < count; ++i) {
        CWGPUPacket *p = &entries[i];
        uint32_t start = p->offset, n = p->length;
        if ((start & 15) || start < end || start > bytes || n < 24 || n > 131104 ||
            n > bytes - start)
            return 0;
        end = start + n;

        const uint32_t *h = arena + start / 4;
        uint32_t flags = h[1], tail = h[5], ring = tail & 255;
        uint32_t size = n >= 28 ? h[6] : 0;
        uint32_t kind = 0;
        if (h[0] == SUBMIT_3D) {
            kind = 1;
            if (p->capacity >= sizeof(CWGPUReply) && queue == 0 && tail <= 1 &&
                flags <= 3 && flags != 2 && (!ring || flags == 3)) {
                kind = 2;
                if (n >= 32 && size == n - 32 && size <= 65536 && !(size & 3) &&
                    (size || ring == 1) && h[7] == 0)
                    kind = 3;
            }
        }
        *p = (CWGPUPacket){
            .offset = start, .length = n, .capacity = p->capacity, .kind = kind,
            .command = h[0], .flags = flags, .context = h[4], .ring = ring,
            .size = size, .fence_lo = h[2], .fence_hi = h[3], .reserved = 0,
        };
    }
    return count;
}

uint32_t cw_gpu_reply_v1(const CWGPUPacket *p, uint32_t code, CWGPUReply *out)
{
    if (p->command != SUBMIT_3D || !p->kind || p->kind > 3 || p->capacity < sizeof(*out))
        return 0;
    *out = (CWGPUReply){
        .code = code, .flags = p->flags,
        .fence_lo = (p->flags & 1) ? p->fence_lo : 0,
        .fence_hi = (p->flags & 1) ? p->fence_hi : 0,
        .context = p->context, .ring = p->ring,
    };
    return sizeof(*out);
}

uint32_t cw_gpu_span_v1(CWGPUSpan *span, const CWGPUPacket *p, uint64_t generation,
                        uint32_t code, uint32_t fenced)
{
    if (generation || code != OK_NODATA || p->kind != 3 || p->command != SUBMIT_3D ||
        !p->context || p->length != 56 || p->size != 24 || p->ring > 1 || fenced != p->ring)
        return 0;
    uint32_t n = span->count;
    if (n >= 1024 || (n && span->context != p->context))
        return 2;

    /* A flush resets the count, not the lane storage. */
    uint32_t bit = n & 7;
    uint8_t *lane = &span->lanes[n >> 3];
    *lane = (uint8_t)((bit ? *lane : 0) | (p->ring << bit));
    span->context = p->context;
    span->count = n + 1;
    return 1;
}
