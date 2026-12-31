// SPDX-License-Identifier: GPL-3.0-only
// Cocoa-Way, experiments/windows-graphics/d3d12-host: backend.c and guest-r3/plugin.c.
#define VK_NO_PROTOTYPES
#define COBJMACROS
#define WIDL_C_INLINE_WRAPPERS
#include <vkd3d.h>
#include <dlfcn.h>
#include <stdbool.h>
#include <pthread.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include "bridge.h"

static bool matches(const VkPhysicalDeviceProperties *p, uint64_t registry, uint64_t luid)
{
    return registry && __builtin_bswap64(registry) == luid &&
        p->deviceType == VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU &&
        p->vendorID == 0x106b && !strcmp(p->deviceName, "Apple M4");
}

static VkPhysicalDevice select_m4(void *module, PFN_vkGetInstanceProcAddr proc,
                                   VkInstance instance, uint64_t luid)
{
    PFN_vkEnumeratePhysicalDevices enumerate = (PFN_vkEnumeratePhysicalDevices)
        proc(instance, "vkEnumeratePhysicalDevices");
    PFN_vkGetPhysicalDeviceProperties properties = (PFN_vkGetPhysicalDeviceProperties)
        proc(instance, "vkGetPhysicalDeviceProperties");
    VkPhysicalDevice devices[8], found = VK_NULL_HANDLE;
    uint32_t count = 8;
    if (!enumerate || !properties ||
        enumerate(instance, &count, devices) != VK_SUCCESS || count > 8) return VK_NULL_HANDLE;
    for (uint32_t i = 0; i < count; ++i) {
        VkPhysicalDeviceProperties p;
        properties(devices[i], &p);
        uint64_t registry = metal_registry(module, devices[i]);
        if (!matches(&p, registry, luid)) continue;
        if (found) return VK_NULL_HANDLE;
        found = devices[i];
    }
    return found;
}

#define EXPORT __attribute__((visibility("default")))
static pthread_once_t once = PTHREAD_ONCE_INIT;
static void *mvk;
static PFN_vkGetInstanceProcAddr get_proc;

/* Vulkan dispatch must stay mapped until the last vkd3d worker exits. */
static void load_vulkan(void)
{
    mvk = dlopen(MVK_PATH, RTLD_LOCAL | RTLD_NOW);
    if (mvk) get_proc = (PFN_vkGetInstanceProcAddr)dlsym(mvk, "vkGetInstanceProcAddr");
}

static HRESULT create_for_adapter(void *adapter, uint64_t luid, D3D_FEATURE_LEVEL minimum,
                                  REFIID iid, void **out)
{
    if (pthread_once(&once, load_vulkan) || !get_proc) return DXGI_ERROR_UNSUPPORTED;
    const struct vkd3d_application_info app = {
        .type = VKD3D_STRUCTURE_TYPE_APPLICATION_INFO,
        .application_name = "cw-neptune",
        .api_version = VKD3D_API_VERSION_1_18,
    };
    const struct vkd3d_instance_create_info ic = {
        .type = VKD3D_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .next = &app,
        .pfn_signal_event = cw_signal, .wchar_size = 2,
        .pfn_vkGetInstanceProcAddr = get_proc,
    };
    struct vkd3d_device_create_info dc = {
        .type = VKD3D_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .minimum_feature_level = minimum,
        .parent = adapter,
    };
    HRESULT hr = vkd3d_create_instance(&ic, &dc.instance);
    if (FAILED(hr)) return hr;
    dc.vk_physical_device = select_m4(mvk, get_proc, vkd3d_instance_get_vk_instance(dc.instance), luid);
    memcpy(&dc.adapter_luid, &luid, sizeof(luid));
    ID3D12Device *device = NULL;
    hr = dc.vk_physical_device ?
        vkd3d_create_device(&dc, &IID_ID3D12Device, (void **)&device) : DXGI_ERROR_UNSUPPORTED;
    vkd3d_instance_decref(dc.instance);
    if (FAILED(hr)) return hr;
    if (!device) return E_FAIL;
    LUID echo = ID3D12Device_GetAdapterLuid(device);
    if (!vkd3d_get_vk_device(device) || vkd3d_get_vk_physical_device(device) != dc.vk_physical_device ||
        vkd3d_get_device_parent(device) != adapter || memcmp(&echo, &luid, sizeof(luid))) {
        hr = DXGI_ERROR_UNSUPPORTED;
    } else {
        void *iface = NULL;
        hr = ID3D12Device_QueryInterface(device, iid, &iface);
        if (SUCCEEDED(hr) && !iface) hr = E_FAIL;
        if (SUCCEEDED(hr) && out) *out = iface;
        if (SUCCEEDED(hr) && !out) {
            IUnknown_Release((IUnknown *)iface);
            hr = S_FALSE;
        }
    }
    ID3D12Device_Release(device);
    return hr;
}

EXPORT HRESULT __stdcall D3D12CreateDevice(IUnknown *input, D3D_FEATURE_LEVEL minimum,
                                           REFIID iid, void **out)
{
    if (out) *out = NULL;
    if (!iid || minimum < D3D_FEATURE_LEVEL_11_0) return E_INVALIDARG;
    if (getenv("VKD3D_VULKAN_DEVICE") || getenv("VKD3D_FEATURE_LEVEL") ||
        getenv("NPT_CAPSET_CAPS") || getenv("NPT_CAPSET_D3D12")) return DXGI_ERROR_UNSUPPORTED;
    void *adapter = NULL;
    uint64_t luid = 0;
    fprintf(stderr, "cw12: create requested=0x%x iid=%08x explicit=%d\n", minimum, iid->Data1, !!input);
    HRESULT hr = cw_dxmt_acquire(input, &adapter, &luid);
    if (hr == S_OK) {
        hr = create_for_adapter(adapter, luid, minimum, iid, out);
        cw_dxmt_drop(adapter);
    }
    fprintf(stderr, "cw12: D3D12CreateDevice hr=%08x object=%d\n", (unsigned)hr, !!(out && *out));
    return hr;
}

EXPORT HRESULT __stdcall D3D12SerializeRootSignature(const D3D12_ROOT_SIGNATURE_DESC *desc,
                     D3D_ROOT_SIGNATURE_VERSION version, ID3DBlob **blob, ID3DBlob **error)
{
    if (!desc || !blob) return E_INVALIDARG;
    return vkd3d_serialize_root_signature(desc, version, blob, error);
}

EXPORT HRESULT __stdcall D3D12SerializeVersionedRootSignature(
    const D3D12_VERSIONED_ROOT_SIGNATURE_DESC *desc, ID3DBlob **blob, ID3DBlob **error)
{
    if (!desc || !blob) return E_INVALIDARG;
    return vkd3d_serialize_versioned_root_signature(desc, blob, error);
}
