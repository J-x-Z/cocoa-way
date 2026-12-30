#include "output.h"
#include "../core/pcm.h"

#include <AudioToolbox/AudioQueue.h>
#include <dispatch/dispatch.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>

enum {
    /* Three periods plus one callback-jitter slot, not a prefill target.
     * Submit as soon as the first period arrives, never wait to fill it. */
    BUFFERS = 4,
    FRAME_BYTES = 2 * sizeof(int16_t),
    CAPACITY = CW_PCM_FRAMES * FRAME_BYTES,
    IDLE_MS = 60,
    STALL_MS = 500,
    DRAIN_MS = 120
};

/* Producer -> submit thread -> AudioQueue callback -> submit thread.
 * Only the submit thread recycles a buffer and credits its original length. */
enum state { FREE, READY, QUEUED, RETURNED };
struct slot {
    AudioQueueBufferRef buffer;
    dispatch_semaphore_t available;
    uint32_t frames;
    atomic_uint state;
};

struct cw_output {
    AudioQueueRef queue;
    dispatch_semaphore_t changed;
    pthread_t thread;
    struct slot slots[BUFFERS];
    unsigned write_index;
    atomic_bool failed;
    atomic_bool closing;
    atomic_bool notified;
    dispatch_time_t deadline;
    uint64_t completed;
};

/* State lives in the slots, not in semaphore counts. Merge bursts into a
 * single wake, then acquire all changes before the next scan. */
static void notify(cw_output *o)
{
    if (!atomic_exchange_explicit(&o->notified, true, memory_order_release))
        dispatch_semaphore_signal(o->changed);
}

static bool wait_for_change(cw_output *o, dispatch_time_t until)
{
    if (dispatch_semaphore_wait(o->changed, until) != 0) return false;
    atomic_exchange_explicit(&o->notified, false, memory_order_acquire);
    return true;
}

static void returned(void *user, AudioQueueRef queue, AudioQueueBufferRef buffer)
{
    cw_output *o = user;
    (void)queue;
    struct slot *s = buffer->mUserData;
    unsigned expected = QUEUED;
    if (atomic_compare_exchange_strong(&s->state, &expected, RETURNED)) notify(o);
}

static void running_changed(void *user, AudioQueueRef queue, AudioQueuePropertyID property)
{
    (void)queue;
    (void)property;
    cw_output *o = user;
    if (atomic_load_explicit(&o->closing, memory_order_acquire)) notify(o);
}

static unsigned collect(cw_output *o)
{
    unsigned count = 0;
    for (unsigned i = 0; i < BUFFERS; ++i) {
        struct slot *s = &o->slots[i];
        if (atomic_load_explicit(&s->state, memory_order_acquire) != RETURNED) continue;
        o->completed += s->frames;
        ++count;
        atomic_store_explicit(&s->state, FREE, memory_order_release);
        dispatch_semaphore_signal(s->available);
    }
    return count;
}

static bool drain(cw_output *o, unsigned pending)
{
    if (AudioQueueStop(o->queue, false) != noErr) return false;
    for (;;) {
        pending -= collect(o);
        /* IsRunning alone may still be false just after a short start. */
        if (!pending) {
            UInt32 running = 0, size = sizeof running;
            if (AudioQueueGetProperty(o->queue, kAudioQueueProperty_IsRunning,
                                      &running, &size) != noErr || size != sizeof running)
                return false;
            if (!running) return true;
        }
        if (!wait_for_change(o, o->deadline)) return false;
    }
}

static bool play(cw_output *o)
{
    unsigned next = 0, pending = 0;
    bool running = false;
    for (;;) {
        /* Once closing is visible, all of the owner's final pushes are visible too. */
        bool closing = atomic_load_explicit(&o->closing, memory_order_acquire);
        pending -= collect(o);
        while (atomic_load_explicit(&o->slots[next].state, memory_order_acquire) == READY) {
            struct slot *s = &o->slots[next];
            atomic_store_explicit(&s->state, QUEUED, memory_order_release);
            if (AudioQueueEnqueueBuffer(o->queue, s->buffer, 0, NULL) != noErr) return false;
            ++pending;
            next = (next + 1) % BUFFERS;
        }
        if (!running && pending) {
            if (AudioQueueStart(o->queue, NULL) != noErr) return false;
            running = true;
        }
        if (closing) return !running || drain(o, pending);

        dispatch_time_t until = DISPATCH_TIME_FOREVER;
        if (running)
            until = dispatch_time(DISPATCH_TIME_NOW, (pending ? STALL_MS : IDLE_MS) * NSEC_PER_MSEC);
        if (wait_for_change(o, until)) continue;
        if (atomic_load(&o->closing) || atomic_load(&o->slots[next].state) == READY) continue;
        if (pending) {
            unsigned done = collect(o);
            if (!done) return false; /* device stopped returning buffers */
            pending -= done;
        } else {
            /* One idle transition, then sleep indefinitely until new data or close. */
            if (AudioQueuePause(o->queue) != noErr) return false;
            running = false;
        }
    }
}

static void *submit(void *user)
{
    cw_output *o = user;
    if (!play(o)) {
        atomic_store_explicit(&o->failed, true, memory_order_release);
        /* Stop(true) can synchronously return discarded buffers. No more
         * collect() calls from this point, even if the device recovers. */
        AudioQueueStop(o->queue, true);
    }
    return NULL;
}

static void dispose(cw_output *o)
{
    /* Synchronous disposal outside any callback joins callback delivery
     * and frees the queue's buffers, including partial open failures. */
    if (o->queue) AudioQueueDispose(o->queue, true);
    for (unsigned i = 0; i < BUFFERS; ++i)
        if (o->slots[i].available) dispatch_release(o->slots[i].available);
    if (o->changed) dispatch_release(o->changed);
    free(o);
}

cw_output *cw_output_open(void)
{
    const AudioStreamBasicDescription format = {
        .mSampleRate = CW_PCM_RATE,
        .mFormatID = kAudioFormatLinearPCM,
        .mFormatFlags = kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked,
        .mBytesPerPacket = FRAME_BYTES,
        .mFramesPerPacket = 1,
        .mBytesPerFrame = FRAME_BYTES,
        .mChannelsPerFrame = 2,
        .mBitsPerChannel = 16
    };
    cw_output *o = calloc(1, sizeof *o);
    if (!o) return NULL;
    atomic_init(&o->failed, false);
    atomic_init(&o->closing, false);
    atomic_init(&o->notified, false);
    o->changed = dispatch_semaphore_create(0);
    if (!o->changed ||
        AudioQueueNewOutput(&format, returned, o, NULL, NULL, 0, &o->queue) != noErr ||
        !o->queue) goto fail;
    for (unsigned i = 0; i < BUFFERS; ++i) {
        struct slot *s = &o->slots[i];
        atomic_init(&s->state, FREE);
        /* Slot 0 starts reserved for the warm-up frame. Start each semaphore
         * at zero so a failed device can dispose outstanding credits. */
        s->available = dispatch_semaphore_create(0);
        if (!s->available) goto fail;
        if (i) dispatch_semaphore_signal(s->available);
        if (AudioQueueAllocateBuffer(o->queue, CAPACITY, &s->buffer) != noErr ||
            !s->buffer || !s->buffer->mAudioData ||
            s->buffer->mAudioDataBytesCapacity < CAPACITY) goto fail;
        s->buffer->mUserData = s;
    }
    if (AudioQueueAddPropertyListener(o->queue, kAudioQueueProperty_IsRunning,
                                      running_changed, o) != noErr ||
        pthread_create(&o->thread, NULL, submit, o) != 0) goto fail;
    /* The device's first start may cost several periods. Pay it during
     * guest boot, then pause as usual. The one silent frame is not guest
     * data: its completion must not inflate the application counters. */
    struct slot *warm = &o->slots[0];
    memset(warm->buffer->mAudioData, 0, FRAME_BYTES);
    warm->buffer->mAudioDataByteSize = FRAME_BYTES;
    warm->frames = 0;
    o->write_index = 1;
    atomic_store_explicit(&warm->state, READY, memory_order_release);
    notify(o);
    return o;
fail:
    dispose(o);
    return NULL;
}

static int push(cw_output *o, const int16_t *stereo, uint32_t frames, dispatch_time_t until)
{
    if (!o || !stereo || !frames || frames > CW_PCM_FRAMES ||
        atomic_load_explicit(&o->failed, memory_order_acquire)) return -1;
    struct slot *s = &o->slots[o->write_index];
    if (dispatch_semaphore_wait(s->available, until) != 0)
        return atomic_load_explicit(&o->failed, memory_order_acquire) ? -1 : 0;
    if (atomic_load_explicit(&o->failed, memory_order_acquire)) return -1;
    UInt32 bytes = frames * FRAME_BYTES;
    memcpy(s->buffer->mAudioData, stereo, bytes);
    s->buffer->mAudioDataByteSize = bytes;
    s->frames = frames;
    o->write_index = (o->write_index + 1) % BUFFERS;
    atomic_store_explicit(&s->state, READY, memory_order_release);
    notify(o);
    return 1;
}

int cw_output_push(cw_output *o, const int16_t *stereo, uint32_t frames)
{
    return push(o, stereo, frames, DISPATCH_TIME_NOW);
}

int cw_output_retry(cw_output *o, const int16_t *stereo, uint32_t frames)
{
    if (!frames || frames > CW_PCM_FRAMES) return -1;
    /* Always shorter than the packet itself, including short final blocks. */
    int64_t budget = INT64_C(8000000) * frames / CW_PCM_FRAMES;
    return push(o, stereo, frames, dispatch_time(DISPATCH_TIME_NOW, budget));
}

void cw_output_close(cw_output *o, uint64_t *completed_frames)
{
    if (completed_frames) *completed_frames = 0;
    if (!o) return;
    o->deadline = dispatch_time(DISPATCH_TIME_NOW, DRAIN_MS * NSEC_PER_MSEC);
    atomic_store_explicit(&o->closing, true, memory_order_release);
    notify(o);
    pthread_join(o->thread, NULL);
    if (completed_frames) *completed_frames = o->completed;
    dispose(o);
}
