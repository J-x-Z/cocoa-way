#pragma once
#include "Layout.h"
#include <stdbool.h>
#include <string.h>

// Called only with the sole vCPU stopped. The host selects the complete
// operation; a guest descriptor can confirm that grant, never widen it.
static inline bool authorized(const Handoff *mailbox, const Handoff *grant) {
    return grant->generation != 0 &&
           __atomic_load_n(&mailbox->generation, __ATOMIC_ACQUIRE) == grant->generation &&
           memcmp(mailbox, grant, sizeof(*grant)) == 0;
}

// Only the vCPU thread changes credits. A successful Metal notification is
// required before retiring the oldest grant, even if another slot finishes first.
typedef struct {
    uint32_t depth, issued, retired, owner[2];
} Credits;

static inline bool reserve(Credits *c, Handoff d) {
    if (c->depth < 1 || c->depth > 2 || !d.generation || d.generation != c->issued + 1) return false;
    if (d.slot != slot_update(d.generation, c->depth).slot || c->owner[d.slot - SLOT]) return false;
    c->owner[d.slot - SLOT] = d.generation;
    c->issued = d.generation;
    return true;
}

static inline bool retire(Credits *c, uint32_t slot, uint32_t generation) {
    if (!generation || generation != c->retired + 1 || slot - SLOT >= 2 ||
        c->owner[slot - SLOT] != generation)
        return false;
    c->owner[slot - SLOT] = 0;
    c->retired = generation;
    return true;
}

typedef struct { size_t bytes; unsigned calls; } Staging;

static inline Staging stage(void *dst, const void *src, Handoff d) {
    // Contiguous full frame or individual dirty rows, with identical blit layout.
    unsigned calls = d.w == WIDTH ? 1 : d.h;
    size_t len = d.w == WIDTH ? d.h * STRIDE : d.w * 4;
    for (unsigned row = 0; row < calls; ++row) {
        size_t pos = d.offset + row * STRIDE;
        memcpy((uint8_t *)dst + pos, (const uint8_t *)src + pos, len);
    }
    return (Staging){calls * len, calls};
}

// Check the complete retained image, including all pixels outside the latest
// patch. Derive the oracle from the generation, not from shared guest memory.
static inline bool matches(const uint32_t *image, uint32_t generation) {
    uint32_t base = (generation - 1) | 1;
    for (uint32_t i = 0; i < WIDTH * HEIGHT; ++i) {
        uint32_t tile = (i / WIDTH / 16) * 4 + i % WIDTH / 64;
        uint32_t tag = tile == ((generation - 1) / 2) % 64 ? generation : base;
        if (image[i] != (0xff000000u | ((tag * 0x10921u + i) & 0xffffffu))) return false;
    }
    return true;
}
