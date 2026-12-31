/* Compiled only inside the pinned thread-mode render server. One owner
 * serializes submissions and admits at most one unresolved fence per ring. */
#include "VenusWake.h"
#include <errno.h>
#include <pthread.h>
#include <stdbool.h>

struct cw_notice {
    pthread_mutex_t lock;
    pthread_cond_t changed;
    uint32_t context;
    bool ready;
};

static struct cw_notice cw_rings[2] = {
    {PTHREAD_MUTEX_INITIALIZER, PTHREAD_COND_INITIALIZER, 0, false},
    {PTHREAD_MUTEX_INITIALIZER, PTHREAD_COND_INITIALIZER, 0, false},
};

void cw_venus_arm_v1(uint32_t context, uint32_t ring)
{
    if (ring > 1) return;
    struct cw_notice *slot = &cw_rings[ring];
    pthread_mutex_lock(&slot->lock);
    slot->context = context;
    slot->ready = false;
    pthread_mutex_unlock(&slot->lock);
}

/* Call after the timeline store. Retain the edge even if publication races
 * the first poll or lands between a failed poll and the wait. Never invoke
 * renderer code while holding this lock or retain a renderer pointer. */
static void cw_venus_notify(uint32_t context, uint32_t ring)
{
    if (ring > 1) return;
    struct cw_notice *slot = &cw_rings[ring];
    pthread_mutex_lock(&slot->lock);
    if (slot->context == context) {
        slot->ready = true;
        pthread_cond_signal(&slot->changed);
    }
    pthread_mutex_unlock(&slot->lock);
}

int cw_venus_wait_v1(uint32_t context, uint32_t ring, long nanoseconds)
{
    if (ring > 1 || nanoseconds < 1 || nanoseconds > 20000000) return EINVAL;
    struct cw_notice *slot = &cw_rings[ring];
    pthread_mutex_lock(&slot->lock);
    int err = 0;
    if (slot->context != context) {
        err = EINVAL;
    } else {
        if (!slot->ready) {
            const struct timespec bound = {.tv_nsec = nanoseconds};
            err = pthread_cond_timedwait_relative_np(&slot->changed, &slot->lock, &bound);
        }
        // Even a stale signal, spurious wake, or timeout just re-polls.
        slot->ready = false;
    }
    pthread_mutex_unlock(&slot->lock);
    return err;
}
