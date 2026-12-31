#ifndef CW_NEPTUNE11_PLAN_H
#define CW_NEPTUNE11_PLAN_H

#include <stddef.h>
#include <stdint.h>

enum { CW_NPT11_CAP = 32, CW_NPT11_MAX_BYTES = 16 * 1024 * 1024 };

/* Relative byte interval [begin,end), full wire opcode and receiver ID.
 * a..e: DrawIndexed = count, first, base bits; IB = id lo/hi, format, offset;
 * SRV/VB/CB1 = slot, id lo/hi, pair of stride/offset or first/length.
 * A 64-byte CB1 has NULL ranges; a 72-byte one has two present scalars.
 * Binding count is always one. A zero ID in a present array is legal.
 * For uploads: self is the immediate context. a..g = resource lo/hi,
 * subresource, shmem id, byte count, access flags, byte offset. The range
 * describes a whole upload slot, never an inferred dirty interval. */
struct cw_npt11_op {
    uint32_t begin, end, opcode, self_lo, self_hi;
    uint32_t a, b, c, d, e, f, g;
};

#ifdef __cplusplus
extern "C" {
#endif
/* Disjoint owner buffers: src[bytes] is stable, ops has CW_NPT11_CAP entries.
 * Returns the number of complete fast-path records, never an error verdict.
 * Do not skip or reject the next record: let Neptune decode it normally. */
uint32_t cw_npt11_plan_v2(const uint8_t *src, uint32_t bytes,
                          struct cw_npt11_op ops[CW_NPT11_CAP]);
#ifdef __cplusplus
}
#endif
#endif
