/* Included only by the same-process worker in the offline measurement library. */
#include "Timeline.h"
#include <errno.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct g2_sample {
    uint32_t context, ring, seq, waits, timeouts;
    uint64_t token, start, queue_begin, queue_end, wait_begin, wait_end, published, observed;
};
static struct {
    pthread_mutex_t lock;
    pthread_cond_t changed;
    enum { G2_OFF, G2_BACKOFF, G2_SIGNAL } mode;
    struct g2_sample pending[2];
    struct g2_sample samples[2048];
    unsigned count, errors;
} g2_trace = { .lock = PTHREAD_MUTEX_INITIALIZER, .changed = PTHREAD_COND_INITIALIZER };

/* The G2 shim serializes submissions. Init precedes all worker creation;
 * reporting follows the join, so neither needs the mutex. */
void g2_ticket_init(void)
{
    const char *mode = getenv("G2_TIMELINE");
    g2_trace.mode = !mode ? G2_OFF : !strcmp(mode, "signal") ? G2_SIGNAL :
                    !strcmp(mode, "backoff") ? G2_BACKOFF : G2_OFF;
    g2_trace.count = g2_trace.errors = 0;
    memset(g2_trace.pending, 0, sizeof(g2_trace.pending));
}

void g2_ticket_arm(uint32_t context, uint32_t ring, uint64_t token)
{
    if (!g2_trace.mode || ring > 1) return;
    pthread_mutex_lock(&g2_trace.lock);
    if (g2_trace.pending[ring].token) ++g2_trace.errors;
    g2_trace.pending[ring] = (struct g2_sample){
        .context = context, .ring = ring, .token = token, .start = g2_tick()
    };
    pthread_mutex_unlock(&g2_trace.lock);
}

void g2_queue_stamp(uint32_t context, uint64_t sequence, uint64_t before, uint64_t after)
{
    if (!g2_trace.mode) return;
    pthread_mutex_lock(&g2_trace.lock);
    struct g2_sample *t = &g2_trace.pending[1];
    if (context != t->context || !t->token || t->seq || !sequence || sequence > UINT32_MAX)
        ++g2_trace.errors;
    else {
        t->seq = (uint32_t)sequence;
        t->queue_begin = before;
        t->queue_end = after;
    }
    pthread_mutex_unlock(&g2_trace.lock);
}

void g2_wait_stamp(uint32_t context, uint64_t sequence, uint64_t before, uint64_t after, int result)
{
    if (!g2_trace.mode) return;
    pthread_mutex_lock(&g2_trace.lock);
    struct g2_sample *t = &g2_trace.pending[1];
    if (result || context != t->context || !t->token || t->seq != sequence || t->wait_end)
        ++g2_trace.errors;
    else {
        t->wait_begin = before;
        t->wait_end = after;
    }
    pthread_mutex_unlock(&g2_trace.lock);
}

static void g2_publish(struct render_context *ctx, uint32_t context, uint32_t ring, uint32_t seq)
{
    if (!g2_trace.mode || ring > 1) {
        render_context_update_timeline(ctx, ring, seq);
        return;
    }
    pthread_mutex_lock(&g2_trace.lock);
    struct g2_sample *t = &g2_trace.pending[ring];
    /* Mark immediately before the release store: another thread might read
     * the shared timeline before the publishing thread can return from it. */
    if (context != t->context || !t->token || t->published || (ring && seq != t->seq))
        ++g2_trace.errors;
    else {
        t->seq = seq;
        t->published = g2_tick();
    }
    render_context_update_timeline(ctx, ring, seq);
    if (g2_trace.mode == G2_SIGNAL) pthread_cond_signal(&g2_trace.changed);
    pthread_mutex_unlock(&g2_trace.lock);
}

/* A wake is only permission to re-poll, never proof of completion. An
 * already-published edge is retained across the poll-to-wait race. */
int g2_ticket_wait(uint32_t ring)
{
    if (!g2_trace.mode || ring > 1) return 0;
    pthread_mutex_lock(&g2_trace.lock);
    struct g2_sample *t = &g2_trace.pending[ring];
    ++t->waits;
    const int signal = g2_trace.mode == G2_SIGNAL;
    if (signal && !t->published) {
        const struct timespec bound = {.tv_nsec = 20000000};
        int err = pthread_cond_timedwait_relative_np(&g2_trace.changed, &g2_trace.lock, &bound);
        if (err == ETIMEDOUT) ++t->timeouts;
        else if (err) ++g2_trace.errors;
    }
    pthread_mutex_unlock(&g2_trace.lock);
    return signal;
}

void g2_ticket_done(uint32_t ring)
{
    if (!g2_trace.mode || ring > 1) return;
    const uint64_t observed = g2_tick();
    pthread_mutex_lock(&g2_trace.lock);
    struct g2_sample *t = &g2_trace.pending[ring];
    t->observed = observed;
    if (!t->token || !t->published || g2_trace.count >= sizeof(g2_trace.samples) / sizeof(*t))
        ++g2_trace.errors;
    else
        g2_trace.samples[g2_trace.count++] = *t;
    *t = (struct g2_sample){0};
    pthread_mutex_unlock(&g2_trace.lock);
}

void g2_ticket_report(void)
{
    if (!g2_trace.mode) return;
    for (unsigned i = 0; i < g2_trace.count; ++i) {
        const struct g2_sample *t = &g2_trace.samples[i];
        fprintf(stderr, "G2_FENCE %u %u %llu %u %llu %llu %llu %llu %llu %llu %llu %u %u\n",
                t->context, t->ring, t->token, t->seq, t->start, t->queue_begin, t->queue_end,
                t->wait_begin, t->wait_end, t->published, t->observed, t->waits, t->timeouts);
    }
    fprintf(stderr, "G2_FENCE_END %s count=%u errors=%u pending=%u\n",
            g2_trace.mode == G2_SIGNAL ? "signal" : "backoff", g2_trace.count, g2_trace.errors,
            (unsigned)!!g2_trace.pending[0].token + (unsigned)!!g2_trace.pending[1].token);
}
