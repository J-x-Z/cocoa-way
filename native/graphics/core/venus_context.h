// One Venus context lifetime. No pointer identity, platform types or clocks.
#ifndef CW_VENUS_CONTEXT_H
#define CW_VENUS_CONTEXT_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    bool active, terminal, finalSync, pendingDevice, frameSlot;
    uint32_t id, created, attached, detached;
    uint64_t submits, fences, setupFences, deviceBlobs;
} cw_venus_context;

enum cw_venus_role { CW_VENUS_INVALID, CW_VENUS_PROBE, CW_VENUS_RENDER, CW_VENUS_FRAME };

#define CW_VENUS_FRAME_BYTES (9u << 20)

enum { CW_VENUS_DRAW_CONTEXTS = 4 };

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
static inline bool cw_venus_submit(cw_venus_context *c, uint64_t ring,
                                   uint64_t request, uint64_t payload,
                                   bool mappedDevice) {
    if (!c->active || c->frameSlot || c->terminal || !c->attached || c->submits == UINT64_MAX ||
        ring > 1 || payload > UINT32_MAX || request != payload + 32 ||
        (!payload && !ring) || (c->submits < 2 && (ring || request != (c->submits ? 56 : 172))) ||
        (c->finalSync && (ring || (request != 56 && request != 48))))
        return false;

    if (ring) {
        if (request == 48 || c->attached == c->detached)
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
    c->terminal = request == 48;
    ++c->submits;
    return true;
}

static inline enum cw_venus_role cw_venus_closed_role(const cw_venus_context *c) {
    if (!c->active || c->created != c->attached || c->attached != c->detached ||
        c->pendingDevice || c->fences < c->setupFences || c->submits < c->fences)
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
