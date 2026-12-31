/* Compile against DXMT's native ABI only. NPT and vkd3d have different
 * declarations for these interfaces, in particular the width of WCHAR. */
#include "host.h"
#include <dxgi1_6.h>
#include <dlfcn.h>
#include <string.h>
#if CW_NEPTUNE_DXMT_TRACE
#include <stdio.h>
#endif

static int32_t acquire(void *library, void **parent, uint64_t *luid)
{
    if (!parent || !luid) return E_INVALIDARG;
    *parent=NULL;
    *luid=0;
    if (!library || library==RTLD_DEFAULT || library==RTLD_NEXT ||
        library==RTLD_SELF || library==RTLD_MAIN_ONLY) return DXGI_ERROR_UNSUPPORTED;
    __typeof__(&CreateDXGIFactory1) make=dlsym(library,"CreateDXGIFactory1");
    Dl_info factory_info, adapter_info;
    if (!make || !dladdr(make,&factory_info)) return DXGI_ERROR_UNSUPPORTED;

    IDXGIFactory1 *factory=NULL;
    IDXGIAdapter1 *adapter=NULL;
    DXGI_ADAPTER_DESC1 desc={0};
    _Static_assert(sizeof(desc)==568 && offsetof(DXGI_ADAPTER_DESC1,VendorId)==512,
                   "DXMT requires the native adapter description");
    _Static_assert(sizeof(desc.AdapterLuid)==sizeof(*luid),"DXMT LUID");
    HRESULT hr=make(&IID_IDXGIFactory1,(void **)&factory);
    if (!hr && factory) hr=factory->lpVtbl->EnumAdapters1(factory,0,&adapter);
    if (!hr && adapter && dladdr(adapter->lpVtbl->GetDesc1,&adapter_info) &&
        factory_info.dli_fbase==adapter_info.dli_fbase) {
        hr=adapter->lpVtbl->GetDesc1(adapter,&desc);
        if (!hr && desc.VendorId==0x106b && !(desc.Flags&DXGI_ADAPTER_FLAG_SOFTWARE)) {
            memcpy(luid,&desc.AdapterLuid,sizeof(*luid));
            if (*luid) *parent=adapter;
#if CW_NEPTUNE_DXMT_TRACE
            fprintf(stderr,"cw12: adapter=default vendor=%x flags=%x luid_nonzero=%d\n",
                    (unsigned)desc.VendorId,(unsigned)desc.Flags,*luid!=0);
#endif
        }
    }
    if (adapter && !*parent) adapter->lpVtbl->Release(adapter);
    if (factory) factory->lpVtbl->Release(factory);
    return *parent ? 0 : (hr ? hr : DXGI_ERROR_UNSUPPORTED);
}

static void drop(void *parent)
{
    IDXGIAdapter1 *adapter=parent;
    adapter->lpVtbl->Release(adapter);
}

struct cwn_adapter cwn_dxmt_adapter(void *library)
{
    return (struct cwn_adapter){library,acquire,drop};
}
