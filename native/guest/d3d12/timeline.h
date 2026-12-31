#ifndef CW_NEPTUNE_TIMELINE_H
#define CW_NEPTUNE_TIMELINE_H
#include "wire.h"
#include <string.h>

enum cw_step { CW_BAD, CW_DONE, CW_RELEASE, CW_RETAIN, CW_WAIT, CW_ERROR, CW_ARM };

#ifdef CW_CWN_NATIVE
/* Source-compatible fallback for a build without the Aether compiler.
 * Never fall through to another implementation on an invalid receipt. */
static inline uint32_t cw_cwn_ack_v1(const struct cwn_packet *req,
    const struct cwn_packet *reply, uint32_t offer, uint32_t retiring)
{
    const uint32_t wait=cwn_uses_events(offer) ? CW_ARM : CW_WAIT;
    if (!cwn_is_offer(offer) || retiring>1 ||
        !req->session || !req->generation || !req->epoch ||
        !cwn_valid_extent(req->width,req->height) ||
        req->op<CWN_BIND || req->op>CWN_CLOSE || req->index>=CWN_BUFFERS || req->sync>1 ||
        (req->op!=CWN_PRESENT && (req->sync || retiring)) ||
        (req->op>=CWN_RESIZE && req->index) ||
        (req->op==CWN_PRESENT && !req->serial)) return CW_BAD;
    struct cwn_packet ref=cwn_packet_from(req,req->epoch,req->op,req->serial,req->index,req->sync);
    if (memcmp(req,&ref,sizeof ref)) return CW_BAD;
    ref.phase=reply->phase;
    ref.retired=reply->retired;
    ref.error=reply->error;
    if (memcmp(reply,&ref,sizeof ref) || ref.retired>req->serial) return CW_BAD;
    if (ref.phase==CWN_FAILED || ref.error) return CW_ERROR;
    if (req->op==CWN_BIND)
        return ref.phase==CWN_BOUND && ref.retired==req->serial ? CW_DONE : CW_BAD;
    if (req->op==CWN_PRESENT) {
        if (ref.phase==CWN_RELEASED && ref.retired==req->serial) return CW_RELEASE;
        if (ref.retired!=req->serial-1) return CW_BAD;
        if (ref.phase==CWN_QUEUED)
            return retiring || (offer==CWN_OFFER_PACED && req->sync) ? wait : CW_RETAIN;
        return ref.phase==CWN_COPYING && !retiring && offer!=CWN_OFFER_ASYNC ? wait : CW_BAD;
    }
    if (ref.retired!=req->serial) return CW_BAD;
    if (ref.phase==CWN_DRAINED) return CW_DONE;
    return ref.phase==CWN_DRAINING ? wait : CW_BAD;
}
#else
uint32_t cw_cwn_ack_v1(const struct cwn_packet *, const struct cwn_packet *, uint32_t, uint32_t);
#endif
#endif
