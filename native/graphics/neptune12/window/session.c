/* No per-frame forwarding: the NPT ring calls the display directly. */
#include <stdlib.h>
#include <pthread.h>
#include "session_owner.h"

struct cwn_session {
    struct cwn_host *host;
    struct npt_context *context;
    pthread_t owner;
    cwn_display *display;
    uint64_t session, generation;
    struct cwn_display_counts counts;
    bool joined;
};

struct cwn_session *cwn_session_attach(struct npt_context *ctx, uint32_t context,
        uint64_t session, uint64_t generation, const struct cwn_adapter *adapter,
        cwn_display **display, const struct cwn_source_policy *sources)
{
    if (!display || !*display || !cwn_session_policy_valid(sources)) return NULL;
    struct cwn_session *s=calloc(1,sizeof *s);
    if (!s) return NULL;
    struct cwn_consumer sink=cwn_display_consumer(*display);
    s->host=cwn_renderer_attach(ctx,context,session,generation,adapter,&sink,sources);
    if (!s->host) {
        free(s);
        return NULL;
    }
    s->context=ctx;
    s->owner=pthread_self();
    s->session=session;
    s->generation=generation;
    s->display=*display;
    if (sources && sources->reserve_next)
        cwn_display_reserve_next(s->display,sources->fixed_frames);
    *display=NULL;
    return s;
}

struct npt_context *cwn_session_owned_context(const struct cwn_session *s)
{
    if (!s || !s->display || !pthread_equal(pthread_self(),s->owner)) return NULL;
    return s->context;
}

int cwn_session_stop(struct cwn_session *s)
{
    if (!s || !s->display) return -1;
    s->joined=cwn_display_stop(&s->display,&s->counts);
    if (s->display) return -1;
    return s->joined ? 1 : 0;
}

bool cwn_session_after_destroy(struct cwn_session **ref, struct cwn_session_result *result)
{
    if (!ref || !*ref || (*ref)->display) return false;
    struct cwn_session *s=*ref;
    *ref=NULL;
    struct cwn_session_result r={.display=s->counts};
    bool clean=cwn_after_destroy_counts(&s->host,&r.last,&r.sources);
    const uint64_t n=r.display.submitted;
    /* The counts have different owners. Check the source sum by subtraction
     * so malformed or stale totals cannot wrap into an apparently clean run. */
    clean=clean && s->joined && r.last.session==s->session &&
        r.last.generation==s->generation && r.last.serial==n &&
        r.display.gpu_completed==n && r.display.ca_returned==n &&
        r.display.ca_positive<=n && r.sources.copied<=n &&
        r.sources.borrowed[0]<=n-r.sources.copied &&
        r.sources.borrowed[1]==n-r.sources.copied-r.sources.borrowed[0];
    free(s);
    if (result) *result=r;
    return clean;
}
