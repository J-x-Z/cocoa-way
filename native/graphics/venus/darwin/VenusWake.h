/* Host-only wake hints for the in-process Venus renderer. The owner still
 * polls virgl and validates the pending fence; no guest or wire ABI change. */
#ifndef CW_VENUS_WAKE_H
#define CW_VENUS_WAKE_H

#include <stdint.h>
#include <time.h>

#define CW_WAKE_API __attribute__((visibility("default")))
CW_WAKE_API void cw_venus_arm_v1(uint32_t context, uint32_t ring);
CW_WAKE_API int cw_venus_wait_v1(uint32_t context, uint32_t ring, long nanoseconds);
#undef CW_WAKE_API
#endif
