#ifndef CW_FRAME_CREDIT_H
#define CW_FRAME_CREDIT_H

#include <stdbool.h>
#include <stdint.h>

/* One owner (or one lock), zero-initialized. Bind a nonzero generation once;
 * never recycle a ledger while callback references exist. This is private
 * state, not a wire packet. A single reader may overlap two display leases. */
typedef struct CWFrameLedger {
    uint64_t generation, submitted, gpu_completed, source_returned;
    uint64_t display_returned, display_positive, first, second;
} CWFrameLedger;

enum CWFrameEvent {
    CW_FRAME_RESERVE = 1, CW_FRAME_ABORT = 2,
    CW_FRAME_GPU = 3, CW_FRAME_SOURCE = 4,
    CW_FRAME_DISCARDED = 5, CW_FRAME_SHOWN = 6
};

static inline bool cw_frame_source_free(const CWFrameLedger *l)
{
    return l->gpu_completed == l->submitted && l->source_returned == l->submitted;
}

static inline bool cw_frame_credit(const CWFrameLedger *l)
{
    return !l->first || !l->second;
}

static inline bool cw_frame_drained(const CWFrameLedger *l)
{
    return cw_frame_source_free(l) && !l->first && !l->second;
}

/* The next producer grant is not a display receipt. An explicitly bounded
 * synchronous stream can move the drawable wait ahead of the next producer
 * without reserving its source. Never fetch for the last frame or idle UI. */
enum CWFrameGate {
    CW_GATE_WAIT = 0, CW_GATE_PRODUCE = 1, CW_GATE_FETCH = 2
};

/* Zero rejects without mutation. ABORT is only for a rejected submission
 * with no callbacks possible. Never cancel an accepted reader. SHOWN requires
 * a positive display timestamp, not merely a successful command completion. */
#ifdef __cplusplus
extern "C" {
static_assert(sizeof(CWFrameLedger) == 64, "frame ledger ABI");
#else
_Static_assert(sizeof(CWFrameLedger) == 64, "frame ledger ABI");
#endif
#if defined(CW_FRAME_AETHER) && CW_FRAME_AETHER
uint32_t cw_frame_apply_v1(CWFrameLedger *, uint32_t, uint64_t, uint64_t);
uint32_t cw_frame_gate_v1(const CWFrameLedger *, uint64_t limit, uint32_t fetching, uint32_t ready);
#else
static inline uint32_t cw_frame_gate_v1(const CWFrameLedger *l, uint64_t limit,
                                        uint32_t fetching, uint32_t ready)
{
    if (!l || !l->generation || !l->submitted || fetching || !cw_frame_source_free(l) ||
        !cw_frame_credit(l)) return CW_GATE_WAIT;
    return !ready && l->submitted < limit ? CW_GATE_FETCH : CW_GATE_PRODUCE;
}

static inline uint32_t cw_frame_apply_v1(CWFrameLedger *l, uint32_t event,
                                         uint64_t generation, uint64_t serial)
{
    if (!l || !generation || generation != l->generation || !serial || serial == UINT64_MAX)
        return 0;
    if (event == CW_FRAME_RESERVE) {
        if (l->submitted != serial - 1 || !cw_frame_source_free(l) || !cw_frame_credit(l))
            return 0;
        if (!l->first) l->first = serial;
        else l->second = serial;
        l->submitted = serial;
        return 1;
    }
    if (event == CW_FRAME_GPU || event == CW_FRAME_SOURCE) {
        uint64_t *done = event == CW_FRAME_GPU ? &l->gpu_completed : &l->source_returned;
        if (l->submitted != serial || *done != serial - 1) return 0;
        *done = serial;
        return 1;
    }
    if (l->first != serial && l->second != serial) return 0;
    if (event == CW_FRAME_ABORT) {
        if (l->submitted != serial || l->gpu_completed != serial - 1 ||
            l->source_returned != serial - 1) return 0;
        l->submitted = serial - 1;
    } else if (event == CW_FRAME_DISCARDED || event == CW_FRAME_SHOWN) {
        ++l->display_returned;
        if (event == CW_FRAME_SHOWN) ++l->display_positive;
    } else return 0;
    if (l->first == serial) l->first = 0;
    else l->second = 0;
    return 1;
}
#endif
#ifdef __cplusplus
}
#endif
#endif
