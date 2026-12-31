// SPDX-License-Identifier: GPL-3.0-only
// Cocoa-Way, experiments/windows-graphics/d3d12-host: guest-r3/event.c.
#include <directx-native/dxn_event.h>
#include "bridge.h"

/* Only resolved, renderer-owned DXN events reach the vkd3d instance. */
int32_t cw_signal(void *handle)
{
    if (!handle || !dxn_event_is_event(handle)) return (int32_t)0x80070057;
    dxn_event_signal(handle);
    return 0;
}
