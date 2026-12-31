#ifndef CW_VENUS_DISPATCH_H
#define CW_VENUS_DISPATCH_H

#include <stdint.h>

/* Serial owner only. Page and hold arrays are non-overlapping, host-owned
 * storage, not a wire format. A mapping's generation is unique per renderer. */
typedef struct {
    uint32_t id, context;
    uint64_t size, blob;
    uint32_t generation;
    uint16_t mapped, pins;
} CWGPUPage;
typedef struct {
    uint32_t id, context;
    uint64_t blob;
    uint32_t slot, generation;
} CWGPUHold;
_Static_assert(sizeof(CWGPUPage) == 32, "Cocoa-Way Venus page ABI 1");
_Static_assert(sizeof(CWGPUHold) == 24, "Cocoa-Way Venus hold ABI 1");

/* 0 = acquired all, 1 = wrong owner/identity, 2 = busy/duplicate.
 * No change on rejection. Only the fence owner may release successful pins. */
uint32_t cw_gpu_acquire_v1(CWGPUPage *pages, uint32_t capacity,
                           const CWGPUHold *holds, uint32_t count, uint32_t context);

typedef struct {
    uint32_t offset, length, capacity, kind;
    uint32_t command, flags, context, ring;
    uint32_t size, fence_lo, fence_hi, reserved;
} CWGPUPacket;
_Static_assert(sizeof(CWGPUPacket) == 48, "Cocoa-Way Venus descriptor ABI 1");

uint32_t cw_gpu_decode_v1(const uint32_t *arena, uint32_t bytes, CWGPUPacket *entries,
                          uint32_t count, uint32_t queue);

/* Six little-endian words, written once into caller-owned storage. As for
 * decode, the native word view requires a little-endian host. Returns 24
 * or zero (control descriptor / insufficient space, no output touched). */
typedef struct {
    uint32_t code, flags, fence_lo, fence_hi, context, ring;
} CWGPUReply;
_Static_assert(sizeof(CWGPUReply) == 24, "Cocoa-Way submit reply ABI 1");
uint32_t cw_gpu_reply_v1(const CWGPUPacket *packet, uint32_t code, CWGPUReply *out);

/* Lossless lane history for successful, same-context, generation-0,
 * 56-byte SUBMIT_3D replies. Not an execution or synchronization queue. */
typedef struct {
    uint32_t context, count;
    uint8_t lanes[128];  /* little bit order; zero unused high bits */
} CWGPUSpan;
_Static_assert(sizeof(CWGPUSpan) == 136, "Cocoa-Way submit span ABI 1");

/* 1 appended; 0 leave unchanged and use a normal reply; 2 flush then retry. */
uint32_t cw_gpu_span_v1(CWGPUSpan *span, const CWGPUPacket *entry, uint64_t generation,
                        uint32_t code, uint32_t fenced);
#endif
