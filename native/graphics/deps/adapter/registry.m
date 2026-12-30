// SPDX-License-Identifier: GPL-3.0-only
// Cocoa-Way, experiments/windows-graphics/d3d12-host: main.m (registry lookup only).
#include "bridge.h"
#include <dlfcn.h>

@protocol RegistryDevice
- (uint64_t)registryID;
@end

uint64_t metal_registry(void *module, void *physical)
{
    typedef void (*get_device_fn)(void *, id<RegistryDevice> *);
    get_device_fn get = (get_device_fn)dlsym(module, "vkGetMTLDeviceMVK");
    id<RegistryDevice> device = (id)0;
    if (get) get(physical, &device);
    return device ? [device registryID] : 0;
}
