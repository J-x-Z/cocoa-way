#ifndef CW_READ_LEASE_H
#define CW_READ_LEASE_H
#include <stdbool.h>
#include <stdint.h>

/* Serialized, zero-initialized, single reader; covers a fixed source or a
 * rotating pair. The local owner supplies fence/completion observations.
 * The display ticket may outlive this read lease. No callbacks or handles. */
typedef struct CWReadLease {
    uint64_t serial;
    uint32_t phase, lane;
} CWReadLease;

enum CWLeasePhase {
    CW_FREE, CW_WRITING, CW_FENCED, CW_READABLE, CW_READING,
    CW_RETIRED, CW_UNSAFE
};
enum CWLeaseEvent {
    CW_RESERVE = 1,    /* value = authorized lane (0 or 1) */
    CW_SIGNAL, CW_OBSERVE, /* OBSERVE value = private producer fence */
    CW_SUBMIT, CW_COLLECT, /* COLLECT value = 0 pending, 1 success, else error */
    CW_CANCEL, CW_DISCARD, CW_LOST
};
enum CWLeaseResult {
    CW_LEASE_OK, CW_LEASE_WAIT, CW_LEASE_INVALID, CW_LEASE_LOST, CW_LEASE_ERROR
};

static inline bool cw_lease_is(const CWReadLease *s, uint64_t n, uint32_t phase)
{
    return n && n != UINT64_MAX && n == s->serial && s->phase == phase;
}

static inline bool cw_lease_idle(const CWReadLease *s)
{
    return s->phase == CW_FREE || s->phase == CW_RETIRED;
}

#ifdef CW_LEASE_AETHER
#ifdef __cplusplus
extern "C"
#endif
uint32_t cw_lease_step_v1(CWReadLease *, uint32_t, uint64_t, uint64_t);
#else
static inline uint32_t cw_lease_step_v1(CWReadLease *s, uint32_t op, uint64_t n, uint64_t value)
{
    if (!s || !n || n == UINT64_MAX) return CW_LEASE_INVALID;
    if (op == CW_RESERVE) {
        if (value > 1 || n <= s->serial || s->phase >= CW_RETIRED) return CW_LEASE_INVALID;
        if (s->phase != CW_FREE) return CW_LEASE_WAIT;
        s->serial = n;
        s->lane = (uint32_t)value;
        s->phase = CW_WRITING;
        return CW_LEASE_OK;
    }
    if (n != s->serial) return CW_LEASE_INVALID;
    if (op == CW_SIGNAL && s->phase == CW_WRITING) {
        s->phase = CW_FENCED;
    } else if (op == CW_OBSERVE && s->phase == CW_FENCED) {
        if (value < n) return CW_LEASE_WAIT;
        if (value != n) { s->phase = CW_UNSAFE; return CW_LEASE_LOST; }
        s->phase = CW_READABLE;
    } else if (op == CW_SUBMIT && s->phase == CW_READABLE) {
        s->phase = CW_READING;
    } else if (op == CW_COLLECT && s->phase == CW_READING) {
        if (!value) return CW_LEASE_WAIT;
        if (value != 1) { s->phase = CW_RETIRED; return CW_LEASE_ERROR; }
        s->phase = CW_FREE;
    } else if (op == CW_CANCEL && s->phase == CW_READABLE) {
        s->phase = CW_FREE;
    } else if (op == CW_DISCARD && s->phase == CW_WRITING) {
        s->phase = CW_RETIRED;
    } else if (op == CW_LOST && (s->phase == CW_WRITING || s->phase == CW_READABLE)) {
        s->phase = CW_UNSAFE;
        return CW_LEASE_LOST;
    } else {
        return CW_LEASE_INVALID;
    }
    return CW_LEASE_OK;
}
#endif
#endif
