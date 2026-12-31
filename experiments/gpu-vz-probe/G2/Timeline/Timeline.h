/* Only for the pinned G2 in-process render server. No guest ABI changes. */
#ifndef G2_TIMELINE_H
#define G2_TIMELINE_H
#include <stdint.h>
#include <time.h>

static inline uint64_t g2_tick(void)
{
    return clock_gettime_nsec_np(CLOCK_MONOTONIC);
}

#define G2_API __attribute__((visibility("default")))
G2_API void g2_ticket_init(void);
G2_API void g2_ticket_arm(uint32_t context, uint32_t ring, uint64_t token);
G2_API int g2_ticket_wait(uint32_t ring);
G2_API void g2_ticket_done(uint32_t ring);
G2_API void g2_ticket_report(void);
#undef G2_API

/* Private to the render server and its Vulkan queue worker. */
void g2_queue_stamp(uint32_t context, uint64_t sequence, uint64_t before, uint64_t after);
void g2_wait_stamp(uint32_t context, uint64_t sequence, uint64_t before, uint64_t after, int result);
#endif
