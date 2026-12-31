#pragma once
#include <stdint.h>

// Fixed, page-aligned BGRA8 slots, separate from the session's stack/mailbox.
enum {
    PIXELS_IPA = 0x40100000, WIDTH = 256, HEIGHT = 256, STRIDE = WIDTH * 4,
    CAPACITY = STRIDE * HEIGHT, SLOT = 1, READY = 0x201,
};

typedef struct {
    uint32_t slot, offset, stride, x, y, w, h, generation;
} Handoff;

_Static_assert(sizeof(Handoff) == 32, "fixed mailbox without padding");

typedef struct {
    Handoff ready;
    uint32_t depth; // Host sets this once before the first EL1 entry.
} SurfaceMailbox;

// Every odd generation replaces the entire image; the next patches one tile.
static inline Handoff update(uint32_t generation) {
    uint32_t tile = ((generation - 1) / 2) % 64;
    uint32_t x = (generation & 1) ? 0 : (tile % 4) * 64;
    uint32_t y = (generation & 1) ? 0 : (tile / 4) * 16;
    return (Handoff){SLOT, y * STRIDE + x * 4, STRIDE, x, y,
                     (generation & 1) ? WIDTH : 64, (generation & 1) ? HEIGHT : 16, generation};
}

static inline Handoff slot_update(uint32_t generation, uint32_t depth) {
    Handoff d = update(generation);
    if (depth == 2) d.slot += (generation - 1) & 1;
    return d;
}

static inline void paint(volatile uint32_t *pixels, Handoff d) {
    for (uint32_t y = d.y; y < d.y + d.h; ++y)
        for (uint32_t x = d.x; x < d.x + d.w; ++x) {
            uint32_t i = y * WIDTH + x;
            pixels[i] = 0xff000000u | ((d.generation * 0x10921u + i) & 0xffffffu);
        }
}
