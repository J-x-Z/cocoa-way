// SPDX-License-Identifier: GPL-3.0-only
// Cocoa-Way, experiments/windows-graphics/d3d12-host: bridge.h and guest-r3/qa.h.
#pragma once
#include <stdint.h>

/* Do not pass a DXGI descriptor between Wine (16-bit WCHAR) and native DXMT
 * (32-bit WCHAR). The acquired COM reference is transferred to the caller. */
int32_t cw_dxmt_acquire(void *input, void **owned, uint64_t *luid);
void cw_dxmt_drop(void *adapter);
uint64_t metal_registry(void *module, void *physical);
int32_t cw_signal(void *handle);
