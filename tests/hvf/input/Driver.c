// Freestanding EL1 side of a split input eventq. Exit codes are test doorbells.
// No guest OS, wall-clock polling, real keystrokes, or CPU spin loop.
#include "Layout.h"

#define TRAP(imm) __asm__ volatile("hvc #" #imm : : : "memory")
#define EXPECT(x) do { if (!(x)) TRAP(0xdead); } while (0)

void entry(volatile Ring *r) {
    for (;;) {
        unsigned batch = r->test.batch, iterations = r->test.iterations, done = 0;
        int pressed = 0;
        EXPECT(batch > 0 && batch <= MAX_BATCH);
        for (unsigned n = 0; n < iterations; ++n) {
            for (unsigned i = 0; i < batch; ++i) {
                unsigned slot = (done + i) & (QUEUE_SIZE - 1);
                unsigned id = (slot * 17 + 3) & (QUEUE_SIZE - 1);
                r->descriptors[id].address = (uintptr_t)&r->data[id];
                r->descriptors[id].len = sizeof(InputEvent);
                r->descriptors[id].flags = WRITABLE;
                r->driver.heads[slot] = id;
            }
            r->driver.event = (uint16_t)done;
            __atomic_store_n(&r->driver.idx, (uint16_t)(done + batch), __ATOMIC_RELEASE);
            TRAP(0x100);
            EXPECT(__atomic_load_n(&r->device.idx, __ATOMIC_ACQUIRE) == (uint16_t)(done + batch));
            for (unsigned i = 0; i < batch; ++i, ++done) {
                unsigned slot = done & (QUEUE_SIZE - 1);
                unsigned id = r->device.used[slot].id;
                EXPECT(r->device.used[slot].size == 8 && id == r->driver.heads[slot]);
                volatile InputEvent *e = &r->data[id];
                if (done % 2) {
                    EXPECT(e->type == 0 && e->code == 0 && e->value == 0);
                } else if (done % 4 == 0) {
                    pressed = !pressed;
                    EXPECT(e->type == 1 && e->code == 30 && e->value == (unsigned)pressed);
                } else {
                    unsigned axis = (done >> 2) & 1;
                    EXPECT(e->type == 2 && e->code == axis);
                    EXPECT(e->value == (axis ? 0u - done : done));
                }
            }
        }
        EXPECT(!pressed);
        r->test.verified = done;
        TRAP(0x101);
    }
}
