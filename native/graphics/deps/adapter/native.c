// SPDX-License-Identifier: GPL-3.0-only
// Cocoa-Way, experiments/windows-graphics/d3d12-host: guest-r3/native.c.
#include "bridge.h"
#include <dxgi1_6.h>
#include <dlfcn.h>
#include <stdio.h>
#include <string.h>

static int same_library(const void *fn, const void *origin)
{
    Dl_info a, b;
    return dladdr(fn, &a) && dladdr(origin, &b) && a.dli_fbase == b.dli_fbase;
}

int32_t cw_dxmt_acquire(void *input, void **owned, uint64_t *luid)
{
    *owned = NULL;
    *luid = 0;
    /* The renderer, not CW12, owns the DXMT image and its lifetime. */
    void *lib = dlopen(DXMT_PATH, RTLD_NOLOAD | RTLD_LOCAL | RTLD_NOW);
    if (!lib) return DXGI_ERROR_UNSUPPORTED;
    __typeof__(&CreateDXGIFactory1) make = dlsym(lib, "CreateDXGIFactory1");
    IDXGIAdapter1 *a = NULL;
    IDXGIFactory1 *f = NULL;
    HRESULT hr = DXGI_ERROR_UNSUPPORTED;
    if (!make) goto out;
    if (input) {
        IUnknown *u = input;
        if (!same_library(u->lpVtbl->QueryInterface, make)) goto out;
        hr = u->lpVtbl->QueryInterface(u, &IID_IDXGIAdapter1, (void **)&a);
    } else {
        hr = make(&IID_IDXGIFactory1, (void **)&f);
        if (hr != S_OK || !f) goto out;
        hr = f->lpVtbl->EnumAdapters1(f, 0, &a);
    }
    if (hr != S_OK || !a) goto out;
    hr = DXGI_ERROR_UNSUPPORTED;
    if (!same_library(a->lpVtbl->GetDesc1, make)) goto out;
    DXGI_ADAPTER_DESC1 d = {0};
    hr = a->lpVtbl->GetDesc1(a, &d);
    if (hr != S_OK) goto out;
    memcpy(luid, &d.AdapterLuid, sizeof(*luid));
    fprintf(stderr, "cw12: adapter=%s vendor=%x flags=%x luid_nonzero=%d\n",
            input ? "explicit" : "default", d.VendorId, d.Flags, !!*luid);
    if (!*luid || d.VendorId != 0x106b || (d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE)) {
        hr = DXGI_ERROR_UNSUPPORTED;
        goto out;
    }
    *owned = a;
out:
    if (!*owned && a) a->lpVtbl->Release(a);
    if (f) f->lpVtbl->Release(f);
    dlclose(lib);
    return !*owned && SUCCEEDED(hr) ? DXGI_ERROR_UNSUPPORTED : hr;
}

void cw_dxmt_drop(void *adapter)
{
    IDXGIAdapter1 *a = adapter;
    a->lpVtbl->Release(a);
}
