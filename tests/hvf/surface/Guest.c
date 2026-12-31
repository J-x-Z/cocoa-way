// Freestanding EL1 producer. No host address, Metal object or GPU command in the guest.
#include "Layout.h"

void entry(volatile SurfaceMailbox *control) {
    volatile Handoff *mailbox = &control->ready;
#ifdef ENABLE_PIPELINE
    const uint32_t depth = control->depth;
#else
    const uint32_t depth = 1;
#endif
    for (uint32_t generation = 1; ; ++generation) {
        Handoff d = slot_update(generation, depth);
        uintptr_t address = PIXELS_IPA + (d.slot - SLOT) * CAPACITY;
        paint((volatile uint32_t *)address, d);
        mailbox->slot = d.slot;
        mailbox->offset = d.offset;
        mailbox->stride = d.stride;
        mailbox->x = d.x;
        mailbox->y = d.y;
        mailbox->w = d.w;
        mailbox->h = d.h;
        __atomic_store_n(&mailbox->generation, generation, __ATOMIC_RELEASE);
        __asm__ volatile("hvc %0" : : "i"(READY) : "memory");
    }
}
