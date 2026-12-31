/* Build against the owning renderer's actual NPT ring layout. */
#include <pthread.h>
#include "session_owner.h"
#include "npt_context.h"
#include "npt_ring.h"

int cwn_session_finish(struct cwn_session **ref, struct cwn_session_result *out)
{
    if (!ref || pthread_main_np()) return -1;
    struct npt_context *ctx=cwn_session_owned_context(*ref);
    if (!ctx) return -1;

    /* The caller has sole ownership, just as in npt_context_destroy. Leave
     * all ring storage intact for the monitor until NPT tears it down.
     * Never hold ring_mutex across a join: the ring may need that lock. */
    list_for_each_entry(struct npt_ring, ring, &ctx->rings, head) {
        if (!npt_ring_stop(ring)) return -1;
    }
    int joined=cwn_session_stop(*ref);
    if (joined<0) return -1;
    npt_context_destroy(ctx);
    bool clean=cwn_session_after_destroy(ref,out);
    return clean && joined;
}
