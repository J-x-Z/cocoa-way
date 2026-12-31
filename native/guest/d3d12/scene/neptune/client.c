/* Explicit app-owned DLL. No DXGI interception or system DDI registration.
 * Build this TU instead of compiling the upstream Win32 renderer separately. */
#include "npt_renderer_virtgpu_win32.c"
#include "npt_device.h"
#include "npt_com.h"

extern HRESULT npt_d3d12_create_device_internal(IUnknown *, D3D_FEATURE_LEVEL, REFIID, void **);

__declspec(dllexport) HRESULT WINAPI CWCreateNptDevice(const LUID *requested,
        D3D_FEATURE_LEVEL minimum, REFIID iid, void **result, LUID *transport)
{
    if (!result || !transport || !requested || !iid || minimum != D3D_FEATURE_LEVEL_11_0)
        return NPT_E_INVALIDARG;
    *result = NULL;
    *transport = (LUID){0};
    if ((!requested->HighPart && !requested->LowPart) || memcmp(iid, &NPT_IID_ID3D12Device, sizeof *iid))
        return NPT_E_INVALIDARG;
    npt_com_init();
    struct npt_device *dev = npt_device_acquire();
    if (!dev) return NPT_E_FAIL;
    HRESULT hr = NPT_DXGI_ERROR_UNSUPPORTED;
    if (dev->renderer && dev->renderer->ops.destroy == npt_vgw32_destroy) {
        _Static_assert(offsetof(struct npt_virtgpu, base) == 0, "transport base");
        struct npt_virtgpu *gpu = (struct npt_virtgpu *)dev->renderer;
        *transport = gpu->luid;
        const struct npt_renderer *r = dev->renderer;
        bool match = !memcmp(requested, transport, sizeof *transport);
        npt_log("cw-client wddm2=%u virtual=%u match=%u wire=%u caps=%x",
                gpu->wddm2, gpu->virtual_ctx, match, r->info.wire_format_version, r->info.caps_flags);
        if (match && gpu->wddm2 && gpu->virtual_ctx && r->info.wire_format_version == 2 &&
            (r->info.caps_flags & NPT_CAPSET_CAP_D3D12))
            hr = npt_d3d12_create_device_internal(NULL, minimum, iid, result);
    }
    npt_device_release();
    return hr;
}
