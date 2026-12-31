// One Venus context lifetime. No pointer identity, platform types or clocks.
#ifndef CW_VENUS_CONTEXT_H
#define CW_VENUS_CONTEXT_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    bool active, terminal, finalSync, pendingDevice, frameSlot;
    uint32_t id, created, attached, detached;
    uint32_t liveRings;
    uint64_t submits, fences, setupFences, deviceBlobs;
} cw_venus_context;

enum cw_venus_role { CW_VENUS_INVALID, CW_VENUS_PROBE, CW_VENUS_RENDER, CW_VENUS_FRAME };

#define CW_VENUS_FRAME_BYTES (9u << 20)

enum { CW_VENUS_DRAW_CONTEXTS = 4 };

// Venus transport commands, not virtio fence lanes. Only the context-local
// ordinal is journaled: the opaque u64 can be a guest virtual address.
enum { CW_VN_CREATE = 188, CW_VN_DESTROY = 189, CW_VN_RINGS = 24 };
typedef struct {
    uint64_t handle;
    uint32_t resource, op;
} cw_venus_ring_command;
typedef struct {
    uint64_t handle;
    uint32_t resource, context, ordinal;
} cw_venus_ring_entry;
typedef struct { cw_venus_ring_entry live[CW_VN_RINGS]; } cw_venus_ring_book;

static inline uint32_t cw_vn_u32(const uint8_t *p) {
    return (uint32_t)p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 | (uint32_t)p[3] << 24;
}

static inline uint64_t cw_vn_u64(const uint8_t *p) {
    return cw_vn_u32(p) | (uint64_t)cw_vn_u32(p + 4) << 32;
}

// Single, no-reply vk{Create,Destroy}RingMESA from the private SUBMIT_3D
// payload, before dispatch. Do not scan embedded streams or retain bytes.
static inline cw_venus_ring_command cw_venus_ring_read(const void *payload, uint32_t size) {
    const cw_venus_ring_command none = {0};
    const uint8_t *p = (const uint8_t *)payload;
    if (!p || (size != 16 && size != 140 && size != 156) || cw_vn_u32(p + 4))
        return none;
    uint32_t op = cw_vn_u32(p);
    if (size == 16)
        return op == CW_VN_DESTROY ? (cw_venus_ring_command){cw_vn_u64(p + 8), 0, op} : none;
    if (op != CW_VN_CREATE || cw_vn_u64(p + 16) != 1 || cw_vn_u32(p + 24) != 1000384000)
        return none;
    // VkRingCreateInfoMESA: pNext links are u64 presence + u32 sType;
    // the one-word monitor/priority bodies follow the final null in reverse.
    const unsigned links = (size - 124) / 16;
    unsigned seen = 0;
    for (unsigned i = 0; i < links; ++i) {
        const uint8_t *link = p + 28 + 12 * i;
        uint32_t kind = cw_vn_u32(link + 8) - 1000384006u;
        if (cw_vn_u64(link) != 1 || kind > 1 || (seen & (1u << kind))) return none;
        seen |= 1u << kind;
    }
    const uint8_t *info = p + size - 88;
    if (cw_vn_u64(p + 28 + 12 * links) || cw_vn_u32(info) || !cw_vn_u32(info + 4)) return none;
    return (cw_venus_ring_command){cw_vn_u64(p + 8), cw_vn_u32(info + 4), op};
}

// Called only after the renderer and the virtio reply both succeeded.
// The game profile has at most 24 live resources. No allocation or hashing.
static inline uint32_t cw_venus_ring_confirm(cw_venus_ring_book *book, uint32_t context,
                                              cw_venus_ring_command cmd) {
    if (!context || (cmd.op != CW_VN_CREATE && cmd.op != CW_VN_DESTROY)) return 0;
    cw_venus_ring_entry *slot = 0;
    uint32_t ordinal = 1;
    for (unsigned i = 0; i < CW_VN_RINGS; ++i) {
        cw_venus_ring_entry *r = &book->live[i];
        if (!r->context) { slot = r; continue; }
        if (r->context != context) continue;
        if (r->handle == cmd.handle) {
            if (cmd.op != CW_VN_DESTROY) return 0;
            ordinal = r->ordinal;
            *r = (cw_venus_ring_entry){0};
            return ordinal;
        }
        if (cmd.op == CW_VN_CREATE && cmd.resource == r->resource) return 0;
        if (ordinal <= r->ordinal) ordinal = r->ordinal + 1;
    }
    if (!slot || cmd.op != CW_VN_CREATE || !cmd.resource || ordinal > CW_VN_RINGS) return 0;
    *slot = (cw_venus_ring_entry){cmd.handle, cmd.resource, context, ordinal};
    return ordinal;
}

// DETACH invalidates the backing; CTX_DESTROY (resource zero) ends this
// lifetime even if a later CTX_CREATE reuses the same numeric context ID.
static inline void cw_venus_ring_forget(cw_venus_ring_book *book, uint32_t context, uint32_t resource) {
    for (unsigned i = 0; i < CW_VN_RINGS; ++i) {
        cw_venus_ring_entry *r = &book->live[i];
        if (r->context == context && (!resource || r->resource == resource))
            *r = (cw_venus_ring_entry){0};
    }
}

// A mapping-only owner must not take a Vulkan slot from adapter discovery.
static inline bool cw_venus_context_room(unsigned live, bool displayOwner) {
    return live < CW_VENUS_DRAW_CONTEXTS + (unsigned)displayOwner;
}

// The boot-time display allocation is neither a Vulkan command pool nor
// evidence of rendering. It has one host-backed blob and never submits work.
static inline bool cw_venus_frame_create(const cw_venus_context *c, uint64_t bytes,
                                         bool device, bool initial) {
    return initial && c->active && !c->created && !c->attached && !c->frameSlot &&
           !c->submits && !device && bytes == CW_VENUS_FRAME_BYTES;
}

// After UNMAP_BLOB, a context may detach or finish teardown before the
// global RESOURCE_UNREF arrives. The caller still checks the exact context,
// attachment balance and fences. Neither reply consumes the unref credit.
static inline bool cw_venus_reply_order(uint64_t pending, uint64_t cmd,
                                         uint64_t retiring, uint64_t resources) {
    return !pending || pending == cmd ||
           (pending == 258 && (cmd == 515 || cmd == 513) && retiring && resources > 1);
}

// UNMAP removes the mapping before RESOURCE_UNREF retires its allocation.
// Other attached buffers may still carry work between the two replies.
// Never consume the unref credit or count that work as first-render evidence.
static inline bool cw_venus_submit_order(const cw_venus_context *c, uint64_t pending,
                                         uint64_t retiring, uint64_t resources,
                                         uint64_t mappedDevice, uint64_t payload) {
    if (!pending) return true;
    return pending == 258 && retiring && resources > 1 && mappedDevice &&
           payload == 24 && c->active && !c->terminal && !c->finalSync &&
           c->deviceBlobs && c->created == c->attached && c->attached > c->detached &&
           c->fences > c->setupFences;
}

// Validate before advancing counters. A ring-1 submit with no payload is
// legal during adapter discovery, before any device-backed allocation.
// It must match the transport's fence count but cannot attest a draw.
static inline bool cw_venus_submit_record(cw_venus_context *c, uint64_t ring,
                                          uint64_t request, uint64_t payload, bool mappedDevice,
                                          uint64_t op, uint64_t ordinal) {
    if (!c->active || c->frameSlot || !c->attached || c->submits == UINT64_MAX ||
        ring > 1 || payload > UINT32_MAX || request != payload + 32 ||
        (!payload && !ring) || (c->submits < 2 && (ring || request != (c->submits ? 56 : 172))) ||
        (c->finalSync && (ring || (request != 56 && request != 48))))
        return false;

    // Once teardown starts only another confirmed destruction of a distinct
    // live ring is possible. A setup-only probe never earns this exception.
    if (c->terminal && (op != CW_VN_DESTROY || !c->deviceBlobs || c->fences <= c->setupFences))
        return false;
    if (request == 172 || request == 188 || request == 48) {
        if (ring || !ordinal || ordinal > CW_VN_RINGS || c->created != c->attached ||
            c->attached <= c->detached) return false;
        uint32_t bit = 1u << (ordinal - 1);
        if (request == 48) {
            if (op != CW_VN_DESTROY || !(c->liveRings & bit)) return false;
            c->liveRings &= ~bit;
            c->terminal = true;
        } else {
            if (op != CW_VN_CREATE || (request == 172) != !c->submits ||
                c->liveRings != bit - 1 || c->attached - c->detached < ordinal) return false;
            c->liveRings |= bit;
        }
    } else if (op || ordinal) return false;

    if (ring) {
        if (c->attached == c->detached)
            return false;
        if (!c->deviceBlobs) {
            if (payload || c->attached < 2 || c->created != c->attached || c->detached)
                return false;
            ++c->setupFences;
        } else if (!mappedDevice) {
            // The final fence after unmapping cannot establish a render context.
            if (c->fences <= c->setupFences || !c->detached ||
                c->created != c->attached || request != 56)
                return false;
            c->finalSync = true;
        }
        ++c->fences;
    }
    ++c->submits;
    return true;
}

static inline bool cw_venus_submit(cw_venus_context *c, uint64_t ring,
                                   uint64_t request, uint64_t payload, bool mappedDevice) {
    return cw_venus_submit_record(c, ring, request, payload, mappedDevice, 0, 0);
}

static inline enum cw_venus_role cw_venus_closed_role(const cw_venus_context *c) {
    // The primary ring can be reclaimed by context teardown. Every auxiliary
    // ring needs its own explicit, successful destroy before CTX_DESTROY.
    if (!c->active || c->created != c->attached || c->attached != c->detached ||
        (c->liveRings & ~1u) || c->pendingDevice || c->fences < c->setupFences ||
        c->submits < c->fences)
        return CW_VENUS_INVALID;
    if (c->frameSlot)
        return c->created == 1 && !c->deviceBlobs && !c->submits &&
               !c->terminal && !c->finalSync ? CW_VENUS_FRAME : CW_VENUS_INVALID;
    if (c->deviceBlobs)
        return c->fences > c->setupFences ? CW_VENUS_RENDER : CW_VENUS_INVALID;
    if (c->fences)
        return c->terminal && c->fences == c->setupFences ? CW_VENUS_PROBE : CW_VENUS_INVALID;
    return c->created == 2 && c->submits >= 1 && c->submits <= 3 &&
           c->terminal == (c->submits == 3) ? CW_VENUS_PROBE : CW_VENUS_INVALID;
}

#endif
