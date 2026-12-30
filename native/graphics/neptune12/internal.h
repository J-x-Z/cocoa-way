#ifndef CW_SCANOUT_INTERNAL_H
#define CW_SCANOUT_INTERNAL_H
#include "scanout.h"
#include "../core/read_lease.h"
#include <stdatomic.h>

static inline int cwsi_lease(CWReadLease *s, uint32_t event, uint64_t n, uint64_t value)
{
    switch (cw_lease_step_v1(s,event,n,value)) {
    case CW_LEASE_OK: return CWSI_OK;
    case CW_LEASE_WAIT: return CWSI_AGAIN;
    case CW_LEASE_LOST: return CWSI_DEVICE_LOST;
    case CW_LEASE_ERROR: return CWSI_METAL_ERROR;
    default: return CWSI_INVALID;
    }
}

/* C/Objective-C boundary. Keep vkd3d's Win32 typedefs out of Foundation. */
bool cwsi_validate_device(void *device,uint64_t luid);
bool cwsi_hold(cwsi_view *view, uint32_t width, uint32_t height);
void cwsi_drop(cwsi_view *view);
bool cwsi_buffer_matches(void *queue,void *command_buffer);
void cwsi_submit(void *command_buffer, atomic_int *done, cwsi_returned notify,
                 void *user, uint64_t serial);
#endif
