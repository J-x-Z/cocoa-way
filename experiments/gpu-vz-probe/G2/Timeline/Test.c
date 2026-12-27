/* Unit exercise of the private thread/thread worker, without Vulkan or a VM. */
#include <assert.h>
#include <stdint.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

struct render_context { _Atomic uint32_t seq[2]; };

static void render_context_update_timeline(struct render_context *ctx,
                                           uint32_t ring, uint32_t sequence)
{
    atomic_store_explicit(&ctx->seq[ring], sequence, memory_order_release);
}

#include "Timeline.inc"

static void *late(void *arg)
{
    /* Wait for the first poll to miss so this exercises both signal orders. */
    for (unsigned i = 0; i < 2000; ++i) {
        pthread_mutex_lock(&g2_trace.lock);
        unsigned waits = g2_trace.pending[0].waits;
        pthread_mutex_unlock(&g2_trace.lock);
        if (waits) {
            g2_publish(arg, 5, 0, 2);
            return NULL;
        }
        usleep(50);
    }
    abort();
}

int main(void)
{
    struct render_context ctx = {0};
    unsetenv("G2_TIMELINE");
    g2_ticket_init();
    g2_ticket_arm(5, 0, 1);
    g2_publish(&ctx, 5, 0, 1);
    assert(ctx.seq[0] == 1 && !g2_ticket_wait(0) && !g2_trace.pending[0].token);
    setenv("G2_TIMELINE", "backoff", 1);
    g2_ticket_init();
    g2_ticket_arm(5, 0, 1);
    assert(!g2_ticket_wait(0));
    g2_publish(&ctx, 5, 0, 1);
    g2_ticket_done(0);
    assert(g2_trace.count == 1 && !g2_trace.errors);

    setenv("G2_TIMELINE", "signal", 1);
    g2_ticket_init();
    g2_ticket_arm(5, 0, 2);
    pthread_t thread;
    assert(!pthread_create(&thread, NULL, late, &ctx));
    for (unsigned i = 0; i < 50 && ctx.seq[0] != 2; ++i)
        assert(g2_ticket_wait(0));
    assert(!pthread_join(thread, NULL));
    assert(ctx.seq[0] == 2 && !g2_trace.count);
    g2_ticket_done(0);
    assert(g2_trace.count == 1 && g2_trace.samples[0].waits > 0);

    g2_ticket_arm(5, 1, 3);
    g2_queue_stamp(5, 99, 1, 2);
    g2_wait_stamp(5, 99, 3, 4, 0);
    g2_publish(&ctx, 5, 1, 99);
    assert(g2_ticket_wait(1) && ctx.seq[1] == 99);
    assert(g2_trace.count == 1 && !g2_trace.pending[1].timeouts);
    g2_ticket_done(1);
    assert(g2_trace.count == 2 && g2_trace.samples[1].token == 3 && !g2_trace.errors);

    g2_ticket_arm(5, 0, 4);
    g2_publish(&ctx, 6, 0, 3);
    assert(g2_trace.errors == 1 && !g2_trace.pending[0].published);
    assert(g2_ticket_wait(0) && g2_trace.pending[0].timeouts == 1);
    assert(g2_trace.count == 2 && g2_trace.pending[0].token == 4);
    return 0;
}
