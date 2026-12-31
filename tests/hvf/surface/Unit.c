// CPU only: exercise the fixed grants, row copies and readback oracle without HVF or Metal.
#include "Host.h"
#include <assert.h>
#include <stdio.h>

static uint32_t pixels[WIDTH * HEIGHT], copy[WIDTH * HEIGHT];

static void test_credits(void) {
    Credits c = {.depth = 2};
    Handoff a = slot_update(1, 2), b = slot_update(2, 2), next = slot_update(3, 2);
    assert(!reserve(&c, b));                            // Skipped generation.
    assert(reserve(&c, a));
    assert(!reserve(&c, slot_update(2, 1)));           // Wrong slot.
    assert(reserve(&c, b));
    assert(!reserve(&c, next));                        // Slot one still in flight.
    assert(!retire(&c, b.slot, 2));                    // Out of order.
    assert(!retire(&c, b.slot, 1));
    assert(!retire(&c, 0, 1));
    assert(retire(&c, a.slot, 1));
    assert(!reserve(&c, a));                           // Stale producer.
    assert(reserve(&c, next));
    assert(!retire(&c, a.slot, 1));                    // Late notification after reuse.
    assert(c.owner[0] == 3 && c.owner[1] == 2);
    assert(retire(&c, b.slot, 2) && retire(&c, next.slot, 3));
    assert(!retire(&c, next.slot, 3));
}

static void test_slots(unsigned depth) {
    static uint32_t retained[WIDTH * HEIGHT];
    uint32_t *slots[] = {pixels, copy};
    Credits c = {.depth = depth};
    for (uint32_t g = 1; g <= 130 + depth; ++g) {
        // Defer the simulated queue read until just before reuse. At depth two
        // the local slot never contains the intervening full frame.
        if (g > depth) {
            Handoff old = slot_update(g - depth, depth);
            assert(c.owner[old.slot - SLOT] == old.generation);
            stage(retained, slots[old.slot - SLOT], old);
            assert(matches(retained, old.generation));
            assert(retire(&c, old.slot, old.generation));
        }
        if (g <= 130) {
            Handoff d = slot_update(g, depth);
            assert(d.slot == SLOT + (g - 1) % depth);
            assert(reserve(&c, d));
            paint(slots[d.slot - SLOT], d);
            if (g >= depth) assert(!reserve(&c, slot_update(g + 1, depth)));
        }
    }
    assert(c.retired == 130 && !c.owner[0] && !c.owner[1]);
}

int main(void) {
    Handoff zero = update(0);
    assert(!authorized(&zero, &zero));
    for (uint32_t g = 1; g <= 130; ++g) {
        Handoff grant = update(g), msg = grant;
        assert(authorized(&msg, &grant));
        assert(grant.offset + (grant.h - 1) * grant.stride + grant.w * 4 <= CAPACITY);
        paint(pixels, msg);
        Staging s = stage(copy, pixels, grant);
        assert(s.bytes == ((g & 1) ? CAPACITY : 4096) && s.calls == ((g & 1) ? 1 : 16));
        assert(matches(copy, g));
        assert(!memcmp(pixels, copy, CAPACITY));
        Handoff next = update(g + 1);
        assert(!authorized(&msg, &next));
    }
    Handoff last = update(128);
    assert(last.x == 192 && last.y == 240 && last.offset + 15 * STRIDE + 256 == CAPACITY);
#define REJECT(field, value) do { Handoff bad = last; bad.field = (value); \
    assert(!authorized(&bad, &last)); } while (0)
    REJECT(slot, 2);
    REJECT(generation, 126);
    REJECT(generation, 129);
    REJECT(offset, UINT32_MAX);
    REJECT(offset, 0);
    REJECT(stride, STRIDE + 4);
    REJECT(x, WIDTH);
    REJECT(y, HEIGHT);
    REJECT(w, 0);
    REJECT(h, 17);
    copy[WIDTH * HEIGHT - 1] ^= 1; // Outside generation 130's patch.
    assert(!matches(copy, 130));
    puts("surface grants, staging and retained pixels: ok");
    test_credits();
    test_slots(1);
    test_slots(2);
    puts("ordered credits, stale generations, slot collisions and retained pixels at depths 1/2: ok");
}
