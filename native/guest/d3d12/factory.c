/* An opt-in COM facade. The system factory never receives a Neptune queue. */
#define WIN32_LEAN_AND_MEAN
#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0a00
#endif
#define COBJMACROS
#define CONST_VTABLE
#define WIDL_C_INLINE_WRAPPERS
#include "factory.h"
#include "window_private.h"
#include <stdbool.h>
#include <string.h>

struct factory {
    IDXGIFactory2 iface;
    LONG refs;
    DWORD thread;
    bool claimed;
    IDXGIFactory2 *system;
    ID3D12CommandQueue *queue;
    IUnknown *identity;
    struct cwn_packet offer;
};

struct swap {
    IDXGISwapChain3 iface;
    LONG refs;
    struct factory *parent;
    IDXGISwapChain3 *inner;
    DXGI_SWAP_CHAIN_FULLSCREEN_DESC mode;
};

static const IDXGIFactory2Vtbl factory_methods;
static const IDXGISwapChain3Vtbl swap_methods;

_Static_assert(offsetof(IDXGIFactory2Vtbl,CreateSwapChain)==10*sizeof(void *) &&
               offsetof(IDXGIFactory2Vtbl,CreateSwapChainForHwnd)==15*sizeof(void *) &&
               sizeof(IDXGIFactory2Vtbl)==25*sizeof(void *) &&
               sizeof(IDXGISwapChain3Vtbl)==40*sizeof(void *), "DXGI COM ABI");

static struct factory *owner(IDXGIFactory2 *p) { return (struct factory *)p; }
static struct swap *child(IDXGISwapChain3 *p) { return (struct swap *)p; }

static ULONG STDMETHODCALLTYPE factory_add(IDXGIFactory2 *p)
{
    return (ULONG)InterlockedIncrement(&owner(p)->refs);
}

static ULONG STDMETHODCALLTYPE factory_release(IDXGIFactory2 *p)
{
    struct factory *f=owner(p);
    LONG n=InterlockedDecrement(&f->refs);
    if (!n) {
        IUnknown_Release(f->identity);
        ID3D12CommandQueue_Release(f->queue);
        IDXGIFactory2_Release(f->system);
        HeapFree(GetProcessHeap(),0,f);
    }
    return (ULONG)n;
}

static HRESULT STDMETHODCALLTYPE factory_query(IDXGIFactory2 *p, REFIID iid, void **out)
{
    if (!out) return E_POINTER;
    *out=NULL;
    if (!iid) return E_INVALIDARG;
    if (!IsEqualIID(iid,&IID_IUnknown) && !IsEqualIID(iid,&IID_IDXGIObject) &&
        !IsEqualIID(iid,&IID_IDXGIFactory) && !IsEqualIID(iid,&IID_IDXGIFactory1) &&
        !IsEqualIID(iid,&IID_IDXGIFactory2)) return E_NOINTERFACE;
    factory_add(p);
    *out=p;
    return S_OK;
}

static ULONG STDMETHODCALLTYPE swap_add(IDXGISwapChain3 *p)
{
    return (ULONG)InterlockedIncrement(&child(p)->refs);
}

static ULONG STDMETHODCALLTYPE swap_release(IDXGISwapChain3 *p)
{
    struct swap *s=child(p);
    LONG n=InterlockedDecrement(&s->refs);
    if (!n) {
        IDXGISwapChain3_Release(s->inner);
        factory_release(&s->parent->iface);
        HeapFree(GetProcessHeap(),0,s);
    }
    return (ULONG)n;
}

/* Never expose an inner interface through QI: it would have a different
 * controlling IUnknown and would lose the application-local parent. */
static HRESULT STDMETHODCALLTYPE swap_query(IDXGISwapChain3 *p, REFIID iid, void **out)
{
    if (!out) return E_POINTER;
    *out=NULL;
    if (!iid) return E_INVALIDARG;
    if (!IsEqualIID(iid,&IID_IUnknown) && !IsEqualIID(iid,&IID_IDXGIObject) &&
        !IsEqualIID(iid,&IID_IDXGIDeviceSubObject) && !IsEqualIID(iid,&IID_IDXGISwapChain) &&
        !IsEqualIID(iid,&IID_IDXGISwapChain1) && !IsEqualIID(iid,&IID_IDXGISwapChain2) &&
        !IsEqualIID(iid,&IID_IDXGISwapChain3)) return E_NOINTERFACE;
    swap_add(p);
    *out=p;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE swap_parent(IDXGISwapChain3 *p, REFIID iid, void **out)
{
    return factory_query(&child(p)->parent->iface,iid,out);
}

HRESULT WINAPI CWCloseNeptuneFactorySwapChain(IDXGISwapChain3 *p)
{
    if (!p || p->lpVtbl!=&swap_methods) return E_INVALIDARG;
    if (child(p)->parent->thread!=GetCurrentThreadId()) return DXGI_ERROR_INVALID_CALL;
    return CWCloseNeptuneSwapChain(child(p)->inner);
}

/* Read only the existing private receipt. The NPT host independently checks
 * the approved context and DIRECT queue; no handle or grant comes from DXGI. */
static HRESULT read_offer(ID3D12CommandQueue *q, struct cwn_packet *offer)
{
    static const GUID key=CWN_RECEIPT_GUID;
    UINT bytes=sizeof *offer;
    *offer=(struct cwn_packet){0};
    HRESULT hr=ID3D12CommandQueue_GetPrivateData(q,&key,&bytes,offer);
    if (FAILED(hr)) return hr;
    return hr==S_OK && bytes==sizeof *offer && cw_supports_offer(offer)
            ? S_OK : DXGI_ERROR_INVALID_CALL;
}

HRESULT WINAPI CWCreateNeptuneFactory(IDXGIFactory1 *system_factory,
        ID3D12CommandQueue *approved_queue, IDXGIFactory2 **out)
{
    if (!out) return E_POINTER;
    *out=NULL;
    if (!system_factory || !approved_queue) return E_INVALIDARG;
    D3D12_COMMAND_QUEUE_DESC desc=ID3D12CommandQueue_GetDesc(approved_queue);
    /* A single-node runtime can report the default mask as node zero's bit. */
    if (desc.Type!=D3D12_COMMAND_LIST_TYPE_DIRECT || desc.NodeMask>1 ||
        desc.Flags || desc.Priority!=D3D12_COMMAND_QUEUE_PRIORITY_NORMAL)
        return DXGI_ERROR_UNSUPPORTED;
    struct factory *f=HeapAlloc(GetProcessHeap(),HEAP_ZERO_MEMORY,sizeof *f);
    if (!f) return E_OUTOFMEMORY;
    HRESULT hr=IDXGIFactory1_QueryInterface(system_factory,&IID_IDXGIFactory2,(void **)&f->system);
    if (hr!=S_OK || !f->system) goto fail;
    hr=ID3D12CommandQueue_QueryInterface(approved_queue,&IID_IUnknown,(void **)&f->identity);
    if (hr!=S_OK || !f->identity) goto fail;
    hr=read_offer(approved_queue,&f->offer);
    if (FAILED(hr)) goto fail;
    f->iface.lpVtbl=&factory_methods;
    f->refs=1;
    f->thread=GetCurrentThreadId();
    f->queue=approved_queue;
    ID3D12CommandQueue_AddRef(approved_queue);
    *out=&f->iface;
    return S_OK;
fail:
    if (f->identity) IUnknown_Release(f->identity);
    if (f->system) IDXGIFactory2_Release(f->system);
    HeapFree(GetProcessHeap(),0,f);
    return FAILED(hr) ? hr : E_UNEXPECTED;
}

static HRESULT same_identity(const struct factory *f, IUnknown *object)
{
    IUnknown *id=NULL;
    HRESULT hr=IUnknown_QueryInterface(object,&IID_IUnknown,(void **)&id);
    if (hr!=S_OK || !id) return FAILED(hr) ? hr : E_UNEXPECTED;
    bool match=id==f->identity;
    IUnknown_Release(id);
    return match ? S_OK : DXGI_ERROR_INVALID_CALL;
}

static HRESULT same_queue(const struct factory *f, IUnknown *device)
{
    /* Check both the caller and its queue interface. A wrapper handing out
     * some other object's queue does not own that queue's COM identity. */
    HRESULT hr=same_identity(f,device);
    if (FAILED(hr)) return hr;
    ID3D12CommandQueue *q=NULL;
    hr=IUnknown_QueryInterface(device,&IID_ID3D12CommandQueue,(void **)&q);
    if (hr==E_NOINTERFACE) return DXGI_ERROR_INVALID_CALL;
    if (hr!=S_OK || !q) return FAILED(hr) ? hr : E_UNEXPECTED;
    hr=same_identity(f,(IUnknown *)q);
    ID3D12CommandQueue_Release(q);
    return hr;
}

static bool own_window(HWND hwnd)
{
    DWORD pid=0;
    return hwnd && GetWindowThreadProcessId(hwnd,&pid) && pid==GetCurrentProcessId();
}

/* Reject unsupported options before consuming the single-use binding.
 * A windowed refresh rate is descriptor metadata, never host pacing. */
static HRESULT normalize(HWND hwnd, DXGI_SWAP_CHAIN_DESC1 *d,
                         const DXGI_SWAP_CHAIN_FULLSCREEN_DESC *mode,
                         const struct cwn_packet *offer)
{
    if (!own_window(hwnd)) return E_INVALIDARG;
    if (!mode->Windowed || d->Stereo || d->Flags || d->BufferCount!=CWN_BUFFERS ||
        d->BufferUsage!=DXGI_USAGE_RENDER_TARGET_OUTPUT ||
        d->Format!=DXGI_FORMAT_R8G8B8A8_UNORM || d->SwapEffect!=DXGI_SWAP_EFFECT_FLIP_DISCARD ||
        d->SampleDesc.Count!=1 || d->SampleDesc.Quality || d->Scaling!=DXGI_SCALING_STRETCH ||
        (d->AlphaMode!=DXGI_ALPHA_MODE_IGNORE && d->AlphaMode!=DXGI_ALPHA_MODE_UNSPECIFIED) ||
        mode->Scaling!=DXGI_MODE_SCALING_UNSPECIFIED ||
        (mode->ScanlineOrdering!=DXGI_MODE_SCANLINE_ORDER_UNSPECIFIED &&
         mode->ScanlineOrdering!=DXGI_MODE_SCANLINE_ORDER_PROGRESSIVE))
        return DXGI_ERROR_UNSUPPORTED;
    if (mode->RefreshRate.Numerator && !mode->RefreshRate.Denominator)
        return DXGI_ERROR_INVALID_CALL;
    if (!cw_resolve_extent(hwnd,&d->Width,&d->Height)) return DXGI_ERROR_INVALID_CALL;
    return d->Width==offer->width && d->Height==offer->height ? S_OK : DXGI_ERROR_UNSUPPORTED;
}

static HRESULT create(struct factory *f, IUnknown *device, HWND hwnd,
        DXGI_SWAP_CHAIN_DESC1 desc, DXGI_SWAP_CHAIN_FULLSCREEN_DESC mode, struct swap **out)
{
    if (!device) return E_INVALIDARG;
    if (f->thread!=GetCurrentThreadId() || f->claimed) return DXGI_ERROR_INVALID_CALL;
    HRESULT hr=normalize(hwnd,&desc,&mode,&f->offer);
    if (FAILED(hr)) return hr;

    /* Guard reentrant QI. Transfer this reference to the child on success;
     * there is no reverse reference from the factory to the swap chain. */
    f->claimed=true;
    factory_add(&f->iface);
    struct swap *s=NULL;
    hr=same_queue(f,device);
    if (FAILED(hr)) goto retryable;
    s=HeapAlloc(GetProcessHeap(),HEAP_ZERO_MEMORY,sizeof *s);
    if (!s) {
        hr=E_OUTOFMEMORY;
        goto retryable;
    }
    /* Only the pinned interface is used, never the argument's vtable.
     * A failed BIND might have taken effect. Never reopen on that grant. */
    IDXGISwapChain1 *inner=NULL;
    hr=cw_create_window_for_grant(f->queue,hwnd,&desc,&f->offer,&inner);
    if (hr!=S_OK || !inner) goto fail;
    hr=IDXGISwapChain1_QueryInterface(inner,&IID_IDXGISwapChain3,(void **)&s->inner);
    IDXGISwapChain1_Release(inner);
    if (hr!=S_OK || !s->inner) goto fail;
    s->iface.lpVtbl=&swap_methods;
    s->refs=1;
    s->parent=f;
    s->mode=mode;
    *out=s;
    return S_OK;

retryable:
    f->claimed=false;
fail:
    if (s) HeapFree(GetProcessHeap(),0,s);
    factory_release(&f->iface);
    return FAILED(hr) ? hr : E_UNEXPECTED;
}

static HRESULT STDMETHODCALLTYPE create_hwnd(IDXGIFactory2 *p, IUnknown *device, HWND hwnd,
        const DXGI_SWAP_CHAIN_DESC1 *desc, const DXGI_SWAP_CHAIN_FULLSCREEN_DESC *fullscreen,
        IDXGIOutput *restrict_to, IDXGISwapChain1 **out)
{
    if (!out) return E_POINTER;
    *out=NULL;
    if (!desc || !device) return E_INVALIDARG;
    if (restrict_to) return DXGI_ERROR_UNSUPPORTED;
    DXGI_SWAP_CHAIN_FULLSCREEN_DESC mode={.Windowed=TRUE};
    if (fullscreen) mode=*fullscreen;
    struct swap *s=NULL;
    HRESULT hr=create(owner(p),device,hwnd,*desc,mode,&s);
    if (hr==S_OK) *out=(IDXGISwapChain1 *)&s->iface;
    return hr;
}

static HRESULT STDMETHODCALLTYPE create_legacy(IDXGIFactory2 *p, IUnknown *device,
        DXGI_SWAP_CHAIN_DESC *desc, IDXGISwapChain **out)
{
    if (!out) return E_POINTER;
    *out=NULL;
    if (!desc || !device) return E_INVALIDARG;
    const DXGI_MODE_DESC *b=&desc->BufferDesc;
    /* MODE_SCALING and DXGI_SCALING describe different things. Do not cast. */
    DXGI_SWAP_CHAIN_DESC1 d={
        .Width=b->Width,.Height=b->Height,.Format=b->Format,.SampleDesc=desc->SampleDesc,
        .BufferUsage=desc->BufferUsage,.BufferCount=desc->BufferCount,
        .Scaling=DXGI_SCALING_STRETCH,.SwapEffect=desc->SwapEffect,
        .AlphaMode=DXGI_ALPHA_MODE_IGNORE,.Flags=desc->Flags};
    DXGI_SWAP_CHAIN_FULLSCREEN_DESC mode={
        .RefreshRate=b->RefreshRate,.ScanlineOrdering=b->ScanlineOrdering,
        .Scaling=b->Scaling,.Windowed=desc->Windowed};
    struct swap *s=NULL;
    HRESULT hr=create(owner(p),device,desc->OutputWindow,d,mode,&s);
    if (hr==S_OK) *out=(IDXGISwapChain *)&s->iface;
    return hr;
}

static HRESULT STDMETHODCALLTYPE swap_desc(IDXGISwapChain3 *p, DXGI_SWAP_CHAIN_DESC *out)
{
    struct swap *s=child(p);
    if (!out) return E_POINTER;
    HRESULT hr=IDXGISwapChain3_GetDesc(s->inner,out);
    if (hr==S_OK) {
        out->BufferDesc.RefreshRate=s->mode.RefreshRate;
        out->BufferDesc.ScanlineOrdering=s->mode.ScanlineOrdering;
        out->BufferDesc.Scaling=s->mode.Scaling;
    }
    return hr;
}

static HRESULT STDMETHODCALLTYPE swap_mode(IDXGISwapChain3 *p, DXGI_SWAP_CHAIN_FULLSCREEN_DESC *out)
{
    if (!out) return E_POINTER;
    *out=child(p)->mode;
    return S_OK;
}

/* Adapter enumeration stays native, including the adapters' own GetParent.
 * Do not pass a foreign window or any swap-chain creation to system DXGI. */
static HRESULT STDMETHODCALLTYPE adapters(IDXGIFactory2 *p, UINT i, IDXGIAdapter **out)
{
    if (!out) return E_POINTER;
    *out=NULL;
    return IDXGIFactory2_EnumAdapters(owner(p)->system,i,out);
}

static HRESULT STDMETHODCALLTYPE adapters1(IDXGIFactory2 *p, UINT i, IDXGIAdapter1 **out)
{
    if (!out) return E_POINTER;
    *out=NULL;
    return IDXGIFactory2_EnumAdapters1(owner(p)->system,i,out);
}

static HRESULT STDMETHODCALLTYPE associate(IDXGIFactory2 *p, HWND hwnd, UINT flags)
{
    if (hwnd && !own_window(hwnd)) return E_INVALIDARG;
    return IDXGIFactory2_MakeWindowAssociation(owner(p)->system,hwnd,flags);
}

static HRESULT STDMETHODCALLTYPE association(IDXGIFactory2 *p, HWND *out)
{
    if (!out) return E_POINTER;
    *out=NULL;
    return IDXGIFactory2_GetWindowAssociation(owner(p)->system,out);
}

static BOOL STDMETHODCALLTYPE current(IDXGIFactory2 *p)
{
    return IDXGIFactory2_IsCurrent(owner(p)->system);
}

static BOOL STDMETHODCALLTYPE stereo(IDXGIFactory2 *p)
{
    return IDXGIFactory2_IsWindowedStereoEnabled(owner(p)->system);
}

static HRESULT STDMETHODCALLTYPE no_parent(IDXGIFactory2 *p, REFIID iid, void **out)
{
    (void)p;
    if (!out) return E_POINTER;
    *out=NULL;
    return iid ? E_NOINTERFACE : E_INVALIDARG;
}

static HRESULT STDMETHODCALLTYPE no_data(IDXGIFactory2 *p, REFGUID key, UINT n, const void *bytes)
{
    (void)p; (void)key; (void)n; (void)bytes;
    return DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE no_interface(IDXGIFactory2 *p, REFGUID key, const IUnknown *v)
{
    (void)p; (void)key; (void)v;
    return DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE get_data(IDXGIFactory2 *p, REFGUID key, UINT *n, void *bytes)
{
    (void)p; (void)key; (void)bytes;
    if (!n) return E_POINTER;
    *n=0;
    return DXGI_ERROR_NOT_FOUND;
}

static HRESULT STDMETHODCALLTYPE no_software(IDXGIFactory2 *p, HMODULE dll, IDXGIAdapter **out)
{
    (void)p; (void)dll;
    if (!out) return E_POINTER;
    *out=NULL;
    return DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE no_composition(IDXGIFactory2 *p, IUnknown *device,
        const DXGI_SWAP_CHAIN_DESC1 *desc, IDXGIOutput *output, IDXGISwapChain1 **out)
{
    (void)p; (void)device; (void)desc; (void)output;
    if (!out) return E_POINTER;
    *out=NULL;
    return DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE no_core(IDXGIFactory2 *p, IUnknown *device, IUnknown *window,
        const DXGI_SWAP_CHAIN_DESC1 *desc, IDXGIOutput *output, IDXGISwapChain1 **out)
{
    (void)window;
    return no_composition(p,device,desc,output,out);
}

static HRESULT STDMETHODCALLTYPE no_shared(IDXGIFactory2 *p, HANDLE handle, LUID *out)
{
    (void)p; (void)handle;
    if (!out) return E_POINTER;
    *out=(LUID){0};
    return DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE no_event(IDXGIFactory2 *p, HANDLE event, DWORD *cookie)
{
    (void)p; (void)event;
    if (!cookie) return E_POINTER;
    *cookie=0;
    return DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE no_window(IDXGIFactory2 *p, HWND hwnd, UINT msg, DWORD *cookie)
{
    (void)hwnd; (void)msg;
    return no_event(p,NULL,cookie);
}

static void STDMETHODCALLTYPE unregister_status(IDXGIFactory2 *p, DWORD cookie)
{
    (void)p; (void)cookie; /* No registration can succeed. */
}

static const IDXGIFactory2Vtbl factory_methods={
    .QueryInterface=factory_query, .AddRef=factory_add, .Release=factory_release,
    .SetPrivateData=no_data, .SetPrivateDataInterface=no_interface,
    .GetPrivateData=get_data, .GetParent=no_parent, .EnumAdapters=adapters,
    .MakeWindowAssociation=associate, .GetWindowAssociation=association,
    .CreateSwapChain=create_legacy, .CreateSoftwareAdapter=no_software,
    .EnumAdapters1=adapters1, .IsCurrent=current, .IsWindowedStereoEnabled=stereo,
    .CreateSwapChainForHwnd=create_hwnd, .CreateSwapChainForCoreWindow=no_core,
    .GetSharedResourceAdapterLuid=no_shared,
    .RegisterStereoStatusWindow=no_window, .RegisterStereoStatusEvent=no_event,
    .UnregisterStereoStatus=unregister_status,
    .RegisterOcclusionStatusWindow=no_window, .RegisterOcclusionStatusEvent=no_event,
    .UnregisterOcclusionStatus=unregister_status, .CreateSwapChainForComposition=no_composition
};

/* Legacy and fixed contracts cannot be re-opened. Refuse locally without
 * allocating, draining or touching any application-provided arrays. */
static HRESULT STDMETHODCALLTYPE swap_resize(IDXGISwapChain3 *p, UINT n, UINT w, UINT h,
                                              DXGI_FORMAT format, UINT flags)
{
    struct swap *s=child(p);
    if (!(s->parent->offer.index & CWN_HELLO_REBIND)) return DXGI_ERROR_UNSUPPORTED;
    return IDXGISwapChain3_ResizeBuffers(s->inner,n,w,h,format,flags);
}

static HRESULT STDMETHODCALLTYPE swap_resize1(IDXGISwapChain3 *p, UINT n, UINT w, UINT h,
        DXGI_FORMAT format, UINT flags, const UINT *masks, IUnknown *const *queues)
{
    struct swap *s=child(p);
    if (!(s->parent->offer.index & CWN_HELLO_REBIND)) return DXGI_ERROR_UNSUPPORTED;
    return IDXGISwapChain3_ResizeBuffers1(s->inner,n,w,h,format,flags,masks,queues);
}

/* Typed delegations preserve the original private transport, queue ordering,
 * credit checks and terminal fault handling without changing either vtable. */
#define FORWARD(type, name, params, args) \
    static type STDMETHODCALLTYPE swap_##name params { \
        IDXGISwapChain3 *q=child(p)->inner; \
        return q->lpVtbl->name args; \
    }
FORWARD(HRESULT,SetPrivateData,(IDXGISwapChain3 *p,REFGUID k,UINT n,const void *d),(q,k,n,d))
FORWARD(HRESULT,SetPrivateDataInterface,(IDXGISwapChain3 *p,REFGUID k,const IUnknown *d),(q,k,d))
FORWARD(HRESULT,GetPrivateData,(IDXGISwapChain3 *p,REFGUID k,UINT *n,void *d),(q,k,n,d))
FORWARD(HRESULT,GetDevice,(IDXGISwapChain3 *p,REFIID iid,void **out),(q,iid,out))
FORWARD(HRESULT,Present,(IDXGISwapChain3 *p,UINT sync,UINT flags),(q,sync,flags))
FORWARD(HRESULT,GetBuffer,(IDXGISwapChain3 *p,UINT i,REFIID iid,void **out),(q,i,iid,out))
FORWARD(HRESULT,SetFullscreenState,(IDXGISwapChain3 *p,BOOL full,IDXGIOutput *o),(q,full,o))
FORWARD(HRESULT,GetFullscreenState,(IDXGISwapChain3 *p,BOOL *full,IDXGIOutput **o),(q,full,o))
FORWARD(HRESULT,ResizeTarget,(IDXGISwapChain3 *p,const DXGI_MODE_DESC *mode),(q,mode))
FORWARD(HRESULT,GetContainingOutput,(IDXGISwapChain3 *p,IDXGIOutput **out),(q,out))
FORWARD(HRESULT,GetFrameStatistics,(IDXGISwapChain3 *p,DXGI_FRAME_STATISTICS *out),(q,out))
FORWARD(HRESULT,GetLastPresentCount,(IDXGISwapChain3 *p,UINT *n),(q,n))
FORWARD(HRESULT,GetDesc1,(IDXGISwapChain3 *p,DXGI_SWAP_CHAIN_DESC1 *d),(q,d))
FORWARD(HRESULT,GetHwnd,(IDXGISwapChain3 *p,HWND *out),(q,out))
FORWARD(HRESULT,GetCoreWindow,(IDXGISwapChain3 *p,REFIID iid,void **out),(q,iid,out))
FORWARD(HRESULT,Present1,(IDXGISwapChain3 *p,UINT sync,UINT flags,
        const DXGI_PRESENT_PARAMETERS *params),(q,sync,flags,params))
FORWARD(BOOL,IsTemporaryMonoSupported,(IDXGISwapChain3 *p),(q))
FORWARD(HRESULT,GetRestrictToOutput,(IDXGISwapChain3 *p,IDXGIOutput **o),(q,o))
FORWARD(HRESULT,SetBackgroundColor,(IDXGISwapChain3 *p,const DXGI_RGBA *c),(q,c))
FORWARD(HRESULT,GetBackgroundColor,(IDXGISwapChain3 *p,DXGI_RGBA *c),(q,c))
FORWARD(HRESULT,SetRotation,(IDXGISwapChain3 *p,DXGI_MODE_ROTATION r),(q,r))
FORWARD(HRESULT,GetRotation,(IDXGISwapChain3 *p,DXGI_MODE_ROTATION *r),(q,r))
FORWARD(HRESULT,SetSourceSize,(IDXGISwapChain3 *p,UINT w,UINT h),(q,w,h))
FORWARD(HRESULT,GetSourceSize,(IDXGISwapChain3 *p,UINT *w,UINT *h),(q,w,h))
FORWARD(HRESULT,SetMaximumFrameLatency,(IDXGISwapChain3 *p,UINT n),(q,n))
FORWARD(HRESULT,GetMaximumFrameLatency,(IDXGISwapChain3 *p,UINT *n),(q,n))
FORWARD(HANDLE,GetFrameLatencyWaitableObject,(IDXGISwapChain3 *p),(q))
FORWARD(HRESULT,SetMatrixTransform,(IDXGISwapChain3 *p,const DXGI_MATRIX_3X2_F *m),(q,m))
FORWARD(HRESULT,GetMatrixTransform,(IDXGISwapChain3 *p,DXGI_MATRIX_3X2_F *m),(q,m))
FORWARD(UINT,GetCurrentBackBufferIndex,(IDXGISwapChain3 *p),(q))
FORWARD(HRESULT,CheckColorSpaceSupport,(IDXGISwapChain3 *p,DXGI_COLOR_SPACE_TYPE c,UINT *s),(q,c,s))
FORWARD(HRESULT,SetColorSpace1,(IDXGISwapChain3 *p,DXGI_COLOR_SPACE_TYPE c),(q,c))
#undef FORWARD

#define DELEGATE(name) .name=swap_##name
static const IDXGISwapChain3Vtbl swap_methods={
    .QueryInterface=swap_query, .AddRef=swap_add, .Release=swap_release,
    DELEGATE(SetPrivateData), DELEGATE(SetPrivateDataInterface), DELEGATE(GetPrivateData),
    .GetParent=swap_parent, DELEGATE(GetDevice), DELEGATE(Present), DELEGATE(GetBuffer),
    DELEGATE(SetFullscreenState), DELEGATE(GetFullscreenState), .GetDesc=swap_desc,
    .ResizeBuffers=swap_resize, DELEGATE(ResizeTarget), DELEGATE(GetContainingOutput),
    DELEGATE(GetFrameStatistics), DELEGATE(GetLastPresentCount), DELEGATE(GetDesc1),
    .GetFullscreenDesc=swap_mode, DELEGATE(GetHwnd), DELEGATE(GetCoreWindow),
    DELEGATE(Present1), DELEGATE(IsTemporaryMonoSupported), DELEGATE(GetRestrictToOutput),
    DELEGATE(SetBackgroundColor), DELEGATE(GetBackgroundColor), DELEGATE(SetRotation),
    DELEGATE(GetRotation), DELEGATE(SetSourceSize), DELEGATE(GetSourceSize),
    DELEGATE(SetMaximumFrameLatency), DELEGATE(GetMaximumFrameLatency),
    DELEGATE(GetFrameLatencyWaitableObject), DELEGATE(SetMatrixTransform),
    DELEGATE(GetMatrixTransform), DELEGATE(GetCurrentBackBufferIndex),
    DELEGATE(CheckColorSpaceSupport), DELEGATE(SetColorSpace1), .ResizeBuffers1=swap_resize1
};
#undef DELEGATE
