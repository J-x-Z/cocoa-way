#ifndef CW_CWN_REQUEST_H
#define CW_CWN_REQUEST_H
#include "cwn1.h"

/* Both arguments are private, naturally aligned snapshots, not MMIO. The
 * backend owns the already authenticated session. Zero rejects atomically. */
_Static_assert(CWN_BUFFERS==2, "CWN1 binds two alternating lanes per epoch");
#if CW_CWN_AETHER
uint32_t cw_cwn_retire_v1(uint64_t, uint64_t, uint32_t, uint32_t, uint64_t, uint64_t, uint64_t);
uint32_t cw_cwn_request_v1(const struct cwn_packet *, const struct cwn_packet *,
                           uint32_t, uint32_t, uint32_t);
uint32_t cw_cwn_plan_v1(const struct cwn_packet *, const struct cwn_packet *,
                        uint32_t, uint32_t, uint32_t, uint64_t);
uint32_t cw_cwn_plan_modes_v1(const struct cwn_packet *, const struct cwn_packet *,
                              uint32_t, uint32_t, uint32_t, uint64_t, uint32_t);
#else
static inline uint32_t cw_cwn_retire_v1(uint64_t previous, uint64_t serial,
        uint32_t epochs, uint32_t epoch, uint64_t lane0, uint64_t lane1, uint64_t copied)
{
    if (epochs==UINT32_MAX || epoch!=epochs+1 || serial<previous || serial==UINT64_MAX)
        return 0;
    uint64_t n=serial-previous;
    if (copied) return copied==n && !lane0 && !lane1;
    return lane0==n-n/2 && lane1==n/2;
}

static inline uint32_t cw_cwn_plan_modes_v1(const struct cwn_packet *last,
        const struct cwn_packet *p, uint32_t epoch, uint32_t bound, uint32_t lane,
        uint64_t fixed, uint32_t modes)
{
    if (fixed && (modes || fixed==UINT64_MAX || epoch!=1 || p->op==CWN_RESIZE ||
                  p->serial>fixed || (p->op==CWN_CLOSE && p->serial!=fixed))) return 0;
    if (!last->session || !last->generation || !epoch || last->phase==CWN_FAILED ||
        last->phase==CWN_DRAINING || last->retired!=last->serial || last->serial==UINT64_MAX ||
        p->version!=CWN_VERSION || p->phase || p->retired || p->error ||
        p->session!=last->session || p->generation!=last->generation || p->epoch!=epoch ||
        !cwn_valid_extent(p->width,p->height) || p->format!=CWN_RGBA) return 0;
    if (modes && !cwn_extent_granted(modes,p->width,p->height)) return 0;
    if ((p->width!=last->width || p->height!=last->height) &&
        (p->op!=CWN_RESIZE || !cwn_extent_granted(modes,last->width,last->height))) return 0;
    if (p->op==CWN_PRESENT)
        return bound==CWN_BUFFERS && lane<CWN_BUFFERS && p->index==lane && p->sync<=1 &&
               last->serial<UINT64_MAX-1 && p->serial==last->serial+1 ? CWN_PRESENT : 0;
    if (p->serial!=last->serial || p->sync) return 0;
    if (p->op==CWN_BIND) return bound<CWN_BUFFERS && p->index==bound ? CWN_BIND : 0;
    if (bound!=CWN_BUFFERS || p->index) return 0;
    if (p->op==CWN_RESIZE && epoch!=UINT32_MAX) return CWN_RESIZE;
    return p->op==CWN_CLOSE ? CWN_CLOSE : 0;
}

static inline uint32_t cw_cwn_plan_v1(const struct cwn_packet *last,
        const struct cwn_packet *p, uint32_t epoch, uint32_t bound, uint32_t lane,
        uint64_t fixed)
{
    return cw_cwn_plan_modes_v1(last,p,epoch,bound,lane,fixed,0);
}

static inline uint32_t cw_cwn_request_v1(const struct cwn_packet *last,
        const struct cwn_packet *p, uint32_t epoch, uint32_t bound, uint32_t lane)
{
    return cw_cwn_plan_v1(last,p,epoch,bound,lane,0);
}
#endif
#endif
