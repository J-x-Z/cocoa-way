/* Guest: a local DXGI object, not a DXGI DLL or a replacement factory. */
#define WIN32_LEAN_AND_MEAN
#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0a00
#endif
#define INITGUID
#define COBJMACROS
#define CONST_VTABLE
#define WIDL_C_INLINE_WRAPPERS
#include "window_private.h"
#include "timeline.h"
#ifdef CW_NPT_CLOSE_PORT
#include "close_port.h"
#elif defined(CW_NPT_START_GATE) && CW_NPT_START_GATE == 1
#error CW_NPT_START_GATE requires CW_NPT_CLOSE_PORT
#endif
#include <stdbool.h>
#include <string.h>

static const GUID command_key=CWN_COMMAND_GUID, receipt_key=CWN_RECEIPT_GUID;
/* Local DXGI lookup through the factory wrapper, never an NPT property. */
static const GUID close_handle_key={0x5ecc4b7a,0xa027,0x4d88,{0x8f,0x16,0x4b,0x53,0xba,0xcd,0x72,0x24}};
static const IDXGISwapChain3Vtbl methods;

struct chain {
    IDXGISwapChain3 iface;
    LONG refs;
    DWORD thread;
    HWND hwnd;
    DXGI_SWAP_CHAIN_DESC1 desc;
    ID3D12Device *device;
    ID3D12CommandQueue *queue;
    ID3D12Resource *buffers[CWN_BUFFERS];
    ID3D12Fence *progress;
    HANDLE changed;
    HANDLE close_wait;
#ifdef CW_NPT_CLOSE_PORT
    struct cwn_close_port *control;
#endif
    UINT64 ticket;
    struct cwn_packet grant, pending;
    uint64_t serial;
    uint32_t epoch;
    UINT next;
    HRESULT fault;
    bool closed;
};

_Static_assert(CWN_D3D12_LAYOUT_OK && offsetof(ID3D12ResourceVtbl,Map)==8*sizeof(void *) &&
               offsetof(ID3D12ResourceVtbl,Unmap)==9*sizeof(void *) &&
               offsetof(ID3D12CommandQueueVtbl,GetDesc)==18*sizeof(void *), "guest D3D12 ABI");
_Static_assert(offsetof(IDXGISwapChain3Vtbl,Present)==8*sizeof(void *) &&
               offsetof(IDXGISwapChain3Vtbl,GetCurrentBackBufferIndex)==36*sizeof(void *) &&
               offsetof(IDXGISwapChain3Vtbl,ResizeBuffers1)==39*sizeof(void *), "DXGI ABI");

static struct chain *local(IDXGISwapChain3 *p) { return (struct chain *)p; }

static HRESULT check(struct chain *s)
{
    if (s->thread!=GetCurrentThreadId() || s->closed) return DXGI_ERROR_INVALID_CALL;
    return s->fault;
}

static HRESULT poison(struct chain *s, HRESULT hr)
{
    s->fault=FAILED(hr) ? hr : DXGI_ERROR_DEVICE_RESET;
    return s->fault;
}

static HRESULT receipt(struct chain *s, struct cwn_packet *p)
{
    UINT size=sizeof *p;
    *p=(struct cwn_packet){0};
    HRESULT hr=ID3D12CommandQueue_GetPrivateData(s->queue,&receipt_key,&size,p);
    if (hr!=S_OK || size!=sizeof *p) return poison(s,hr);
    return S_OK;
}

static struct cwn_packet request(struct chain *s, unsigned op, unsigned index, unsigned sync)
{
    return cwn_packet_from(&s->grant,s->epoch,op,s->serial+(op==CWN_PRESENT),index,sync);
}

/* Only the guest waits. The host translates the fence through NPT; neither
 * the Win32 handle nor a shared pointer travels in the CWN packet. */
static HRESULT await_change(struct chain *s, struct cwn_packet ack, ULONGLONG start)
{
    static const GUID key=CWN_ARM_GUID;
    if (!s->progress || !s->changed || s->ticket>=UINT64_MAX-1)
        return poison(s,E_UNEXPECTED);
    ack.retired=++s->ticket;
    HRESULT hr=ID3D12Fence_SetPrivateData(s->progress,&key,sizeof ack,&ack);
    if (hr!=S_OK) return poison(s,hr);
    hr=ID3D12Fence_SetEventOnCompletion(s->progress,s->ticket,s->changed);
    if (hr!=S_OK) return poison(s,hr);
    ULONGLONG elapsed=GetTickCount64()-start;
    DWORD rc=WaitForSingleObject(s->changed,elapsed<5000 ? 5000-(DWORD)elapsed : 0);
    if (rc==WAIT_OBJECT_0) return S_OK;
    return poison(s,rc==WAIT_TIMEOUT ? DXGI_ERROR_WAIT_TIMEOUT : E_FAIL);
}

/* An ambiguous result is terminal. In particular, a timed-out PRESENT
 * might already be on the real queue and must not be retried. */
static HRESULT await_reply(struct chain *s, const struct cwn_packet *sent,
                           ULONGLONG start, bool retiring, bool no_wait)
{
    for (;;) {
        struct cwn_packet ack;
        HRESULT hr=receipt(s,&ack);
        if (FAILED(hr)) return hr;
        switch (cw_cwn_ack_v1(sent,&ack,s->grant.phase,retiring)) {
        case CW_DONE:
            return S_OK;
        case CW_RELEASE:
            s->pending=(struct cwn_packet){0};
            return S_OK;
        case CW_RETAIN:
            s->pending=*sent;
            return S_OK;
        case CW_ARM:
            if (no_wait) return DXGI_ERROR_WAS_STILL_DRAWING;
            if (GetTickCount64()-start>=5000) return poison(s,DXGI_ERROR_WAIT_TIMEOUT);
            hr=await_change(s,ack,start);
            if (FAILED(hr)) return hr;
            continue;
        case CW_WAIT:
            if (no_wait) return DXGI_ERROR_WAS_STILL_DRAWING;
            break;
        case CW_ERROR:
            return poison(s,(HRESULT)ack.error);
        default:
            return poison(s,E_UNEXPECTED);
        }
        if (GetTickCount64()-start>=5000) return poison(s,DXGI_ERROR_WAIT_TIMEOUT);
        Sleep(1); /* Only while the one physical credit or a drain is pending. */
    }
}

static HRESULT issue(struct chain *s, ID3D12Object *object, struct cwn_packet p,
                     ULONGLONG start)
{
    HRESULT hr=ID3D12Object_SetPrivateData(object,&command_key,sizeof p,&p);
    if (hr!=S_OK) return poison(s,hr);
    return await_reply(s,&p,start,false,false);
}

static HRESULT retire(struct chain *s, ULONGLONG start, bool no_wait)
{
    if (!s->pending.serial) return S_OK;
    return await_reply(s,&s->pending,start,true,no_wait);
}

static HRESULT drain(struct chain *s, uint16_t op, const struct cwn_packet *target)
{
    ULONGLONG start=GetTickCount64();
    HRESULT hr=retire(s,start,false);
    if (FAILED(hr)) return hr;
    /* RESIZE names the next extent but drains the current epoch and serial. */
    struct cwn_packet packet=cwn_packet_from(target,s->epoch,op,s->serial,0,0);
    hr=issue(s,(ID3D12Object *)s->queue,packet,start);
#ifdef CW_NPT_CLOSE_PORT
    if (op==CWN_CLOSE && s->control) {
        ULONGLONG elapsed=GetTickCount64()-start;
        s->close_wait=NULL;
        HRESULT link=cwn_close_end(&s->control,SUCCEEDED(hr) && elapsed<5000 ? 5000-(DWORD)elapsed : 0);
        if (SUCCEEDED(hr) && FAILED(link)) return poison(s,link);
    }
#endif
    return hr;
}

static void drop_buffers(ID3D12Resource **buffers)
{
    for (unsigned i=0; i<CWN_BUFFERS; ++i) {
        if (buffers[i]) ID3D12Resource_Release(buffers[i]);
        buffers[i]=NULL;
    }
}

static HRESULT allocate_buffers(struct chain *s, const struct cwn_packet *target,
                                ID3D12Resource **out)
{
    const D3D12_HEAP_PROPERTIES heap={.Type=D3D12_HEAP_TYPE_DEFAULT,
        .CreationNodeMask=1,.VisibleNodeMask=1};
    const D3D12_RESOURCE_DESC tex={.Dimension=D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        .Width=target->width,.Height=target->height,.DepthOrArraySize=1,.MipLevels=1,
        .Format=DXGI_FORMAT_R8G8B8A8_UNORM,.SampleDesc={1,0},
        .Layout=D3D12_TEXTURE_LAYOUT_UNKNOWN,.Flags=D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET};
    for (unsigned i=0; i<CWN_BUFFERS; ++i) {
        HRESULT hr=ID3D12Device_CreateCommittedResource(s->device,&heap,D3D12_HEAP_FLAG_NONE,
            &tex,D3D12_RESOURCE_STATE_PRESENT,NULL,&IID_ID3D12Resource,(void **)&out[i]);
        if (hr!=S_OK || !out[i]) {
            drop_buffers(out);
            return FAILED(hr) ? hr : E_UNEXPECTED;
        }
    }
    return S_OK;
}

static HRESULT bind_buffers(struct chain *s)
{
    for (unsigned i=0; i<CWN_BUFFERS; ++i) {
        HRESULT hr=issue(s,(ID3D12Object *)s->buffers[i],request(s,CWN_BIND,i,0),GetTickCount64());
        if (FAILED(hr)) return hr;
    }
    s->next=0;
    return S_OK;
}

static ULONG STDMETHODCALLTYPE add_ref(IDXGISwapChain3 *p)
{
    return (ULONG)InterlockedIncrement(&local(p)->refs);
}

static HRESULT STDMETHODCALLTYPE query(IDXGISwapChain3 *p, REFIID iid, void **out)
{
    if (!out) return E_POINTER;
    *out=NULL;
    if (!iid) return E_INVALIDARG;
    if (!IsEqualIID(iid,&IID_IUnknown) && !IsEqualIID(iid,&IID_IDXGIObject) &&
        !IsEqualIID(iid,&IID_IDXGIDeviceSubObject) && !IsEqualIID(iid,&IID_IDXGISwapChain) &&
        !IsEqualIID(iid,&IID_IDXGISwapChain1) && !IsEqualIID(iid,&IID_IDXGISwapChain2) &&
        !IsEqualIID(iid,&IID_IDXGISwapChain3)) return E_NOINTERFACE;
    add_ref(p);
    *out=p;
    return S_OK;
}

HRESULT WINAPI CWCloseNeptuneSwapChain(IDXGISwapChain3 *p)
{
    if (!p || p->lpVtbl!=&methods) return E_INVALIDARG;
    struct chain *s=local(p);
    if (s->closed) return S_OK;
    HRESULT hr=check(s);
    if (FAILED(hr)) return hr;
    hr=drain(s,CWN_CLOSE,&s->grant);
    if (SUCCEEDED(hr)) s->closed=true;
    return hr;
}

static ULONG STDMETHODCALLTYPE release(IDXGISwapChain3 *p)
{
    struct chain *s=local(p);
    LONG remaining=InterlockedDecrement(&s->refs);
    if (!remaining) {
        /* Only release local references here. The host independently owns
         * the resources through the drain even on transport failure. */
        if (s->grant.session && !s->closed) (void)CWCloseNeptuneSwapChain(p);
        drop_buffers(s->buffers);
#ifdef CW_NPT_CLOSE_PORT
        if (s->control) (void)cwn_close_end(&s->control,0);
#endif
        if (s->progress) ID3D12Fence_Release(s->progress);
        if (s->changed) CloseHandle(s->changed);
        if (s->device) ID3D12Device_Release(s->device);
        ID3D12CommandQueue_Release(s->queue);
        HeapFree(GetProcessHeap(),0,s);
    }
    return (ULONG)remaining;
}

static HRESULT STDMETHODCALLTYPE device(IDXGISwapChain3 *p, REFIID iid, void **out)
{
    if (!out) return E_POINTER;
    *out=NULL;
    if (!iid) return E_INVALIDARG;
    return ID3D12Device_QueryInterface(local(p)->device,iid,out);
}

static HRESULT STDMETHODCALLTYPE buffer(IDXGISwapChain3 *p, UINT index, REFIID iid, void **out)
{
    if (!out) return E_POINTER;
    *out=NULL;
    if (!iid || index>=CWN_BUFFERS) return DXGI_ERROR_INVALID_CALL;
    struct chain *s=local(p);
    HRESULT hr=check(s);
    if (FAILED(hr)) return hr;
    return ID3D12Resource_QueryInterface(s->buffers[index],iid,out);
}

static HRESULT STDMETHODCALLTYPE present(IDXGISwapChain3 *p, UINT sync, UINT flags)
{
    struct chain *s=local(p);
    HRESULT hr=check(s);
    if (FAILED(hr)) return hr;
    if (sync>1 || (flags & ~(DXGI_PRESENT_TEST|DXGI_PRESENT_DO_NOT_WAIT)))
        return DXGI_ERROR_UNSUPPORTED;
    if (!IsWindow(s->hwnd)) return DXGI_ERROR_INVALID_CALL;
    if (flags & DXGI_PRESENT_TEST) return S_OK;
    bool no_wait=(flags & DXGI_PRESENT_DO_NOT_WAIT)!=0;
    if (no_wait && s->grant.phase!=CWN_OFFER_ASYNC) return DXGI_ERROR_UNSUPPORTED;
    if (s->serial>=UINT64_MAX-1) return DXGI_ERROR_INVALID_CALL;
    ULONGLONG start=GetTickCount64();
    hr=retire(s,start,no_wait);
    if (FAILED(hr)) return hr;
    hr=issue(s,(ID3D12Object *)s->buffers[s->next],
             request(s,CWN_PRESENT,s->next,sync),start);
    if (FAILED(hr)) return hr;
    ++s->serial;
    s->next=(s->next+1)%CWN_BUFFERS;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE present1(IDXGISwapChain3 *p, UINT sync, UINT flags,
                                          const DXGI_PRESENT_PARAMETERS *params)
{
    if (!params) return E_INVALIDARG;
    if (params->DirtyRectsCount || params->pScrollRect || params->pScrollOffset)
        return DXGI_ERROR_UNSUPPORTED;
    return present(p,sync,flags);
}

static HRESULT STDMETHODCALLTYPE resize(IDXGISwapChain3 *p, UINT count, UINT w, UINT h,
                                       DXGI_FORMAT format, UINT flags)
{
    struct chain *s=local(p);
    HRESULT hr=check(s);
    if (FAILED(hr)) return hr;
    if ((count && count!=CWN_BUFFERS) || !cw_resolve_extent(s->hwnd,&w,&h) || flags ||
        (format!=DXGI_FORMAT_UNKNOWN && format!=s->desc.Format)) return DXGI_ERROR_UNSUPPORTED;
    if (w!=s->grant.width || h!=s->grant.height) {
        uint32_t bit=cwn_extent_bit(w,h);
        if (!(s->grant.index & CWN_HELLO_REBIND) || !(s->grant.index & CWN_EXTENT_MASK & bit))
            return DXGI_ERROR_UNSUPPORTED;
    }
    if (s->epoch==UINT32_MAX) return DXGI_ERROR_INVALID_CALL;
    /* This is specific to Neptune's wrapper: Release returns the exact
     * public count, independent of the host's held references. */
    for (unsigned i=0; i<CWN_BUFFERS; ++i) {
        ID3D12Resource_AddRef(s->buffers[i]);
        if (ID3D12Resource_Release(s->buffers[i])!=1) return DXGI_ERROR_INVALID_CALL;
    }
    struct cwn_packet target=s->grant;
    target.width=w;
    target.height=h;
    ID3D12Resource *fresh[CWN_BUFFERS]={0};
    hr=allocate_buffers(s,&target,fresh);
    if (FAILED(hr)) return hr;
    hr=drain(s,CWN_RESIZE,&target);
    if (FAILED(hr)) {
        drop_buffers(fresh);
        return hr;
    }
    drop_buffers(s->buffers);
    memcpy(s->buffers,fresh,sizeof fresh);
    s->grant=target;
    s->desc.Width=w;
    s->desc.Height=h;
    ++s->epoch;
    return bind_buffers(s);
}

static HRESULT STDMETHODCALLTYPE resize1(IDXGISwapChain3 *p, UINT count, UINT w, UINT h,
        DXGI_FORMAT format, UINT flags, const UINT *masks, IUnknown *const *queues)
{
    if (count && count!=CWN_BUFFERS) return DXGI_ERROR_UNSUPPORTED;
    if (!count && (masks || queues)) return DXGI_ERROR_INVALID_CALL;
    for (UINT i=0; i<count; ++i)
        if ((masks && masks[i]>1) || (queues && queues[i]!=(IUnknown *)local(p)->queue))
            return DXGI_ERROR_UNSUPPORTED;
    return resize(p,count,w,h,format,flags);
}

HRESULT WINAPI CWCreateNeptuneSwapChainForHwnd(ID3D12CommandQueue *queue, HWND hwnd,
        const DXGI_SWAP_CHAIN_DESC1 *desc, IDXGISwapChain1 **out)
{
    return cw_create_window_for_grant(queue,hwnd,desc,NULL,out);
}

HRESULT cw_create_window_for_grant(ID3D12CommandQueue *queue, HWND hwnd,
        const DXGI_SWAP_CHAIN_DESC1 *desc, const struct cwn_packet *expected,
        IDXGISwapChain1 **out)
{
    if (!out) return E_POINTER;
    *out=NULL;
    DWORD pid=0;
    if (!queue || !desc || !hwnd || !GetWindowThreadProcessId(hwnd,&pid) ||
        pid!=GetCurrentProcessId()) return E_INVALIDARG;
    DXGI_SWAP_CHAIN_DESC1 d=*desc;
    if (!cw_resolve_extent(hwnd,&d.Width,&d.Height) || !cwn_valid_extent(d.Width,d.Height) ||
        d.BufferCount!=CWN_BUFFERS || d.Format!=DXGI_FORMAT_R8G8B8A8_UNORM || d.Stereo || d.Flags ||
        d.SampleDesc.Count!=1 || d.SampleDesc.Quality ||
        d.BufferUsage!=DXGI_USAGE_RENDER_TARGET_OUTPUT ||
        d.SwapEffect!=DXGI_SWAP_EFFECT_FLIP_DISCARD || d.Scaling!=DXGI_SCALING_STRETCH ||
        (d.AlphaMode!=DXGI_ALPHA_MODE_IGNORE && d.AlphaMode!=DXGI_ALPHA_MODE_UNSPECIFIED))
        return DXGI_ERROR_UNSUPPORTED;
    D3D12_COMMAND_QUEUE_DESC q=ID3D12CommandQueue_GetDesc(queue);
    if (q.Type!=D3D12_COMMAND_LIST_TYPE_DIRECT || q.NodeMask>1 || q.Flags)
        return DXGI_ERROR_UNSUPPORTED;
    struct chain *s=HeapAlloc(GetProcessHeap(),HEAP_ZERO_MEMORY,sizeof *s);
    if (!s) return E_OUTOFMEMORY;
    s->iface.lpVtbl=&methods;
    s->refs=1;
    s->hwnd=hwnd;
    s->thread=GetCurrentThreadId();
    s->desc=d;
    s->epoch=1;
    s->queue=queue;
    ID3D12CommandQueue_AddRef(queue);
    /* Keep grant.session zero until BIND: local cleanup must not send CLOSE
     * for a rejected or changed HELLO. */
    struct cwn_packet offer, latest;
    HRESULT hr;
    if (expected) offer=*expected;
    else {
        hr=receipt(s,&offer);
        if (FAILED(hr)) goto fail;
    }
    if (!cw_supports_offer(&offer) || d.Width!=offer.width || d.Height!=offer.height) {
        hr=expected ? DXGI_ERROR_INVALID_CALL : DXGI_ERROR_UNSUPPORTED;
        goto fail;
    }
#if defined(CW_NPT_START_GATE) && CW_NPT_START_GATE == 1
    if (!(offer.index & CWN_HELLO_CLOSE_EVENT)) {
        hr=DXGI_ERROR_UNSUPPORTED;
        goto fail;
    }
#endif
    hr=ID3D12CommandQueue_GetDevice(queue,&IID_ID3D12Device,(void **)&s->device);
    if (hr!=S_OK || !s->device) {
        if (SUCCEEDED(hr)) hr=E_UNEXPECTED;
        goto fail;
    }
    hr=allocate_buffers(s,&offer,s->buffers);
    if (FAILED(hr)) goto fail;
    if (cwn_uses_events(offer.phase)) {
        hr=ID3D12Device_CreateFence(s->device,0,D3D12_FENCE_FLAG_NONE,
                                    &IID_ID3D12Fence,(void **)&s->progress);
        if (hr!=S_OK || !s->progress) {
            if (SUCCEEDED(hr)) hr=E_UNEXPECTED;
            goto fail;
        }
        s->changed=CreateEventW(NULL,FALSE,FALSE,NULL);
        if (!s->changed) {
            hr=HRESULT_FROM_WIN32(GetLastError());
            goto fail;
        }
    }
    hr=receipt(s,&latest);
    if (FAILED(hr)) goto fail;
    if (memcmp(&offer,&latest,sizeof offer)) {
        hr=DXGI_ERROR_INVALID_CALL;
        goto fail;
    }
#ifdef CW_NPT_CLOSE_PORT
    if (offer.index & CWN_HELLO_CLOSE_EVENT) {
        hr=cwn_close_start(offer.session,offer.generation,&s->control,&s->close_wait);
        if (FAILED(hr)) goto fail;
    }
#endif
    s->grant=offer;
    hr=bind_buffers(s);
    if (FAILED(hr)) goto fail;
    *out=(IDXGISwapChain1 *)&s->iface;
    return S_OK;
fail:
#if defined(CW_NPT_START_GATE) && CW_NPT_START_GATE == 1
    cwn_close_abort();
#endif
    release(&s->iface);
    return hr;
}

/* Keep every inherited slot callable, with its actual COM signature. */
static HRESULT STDMETHODCALLTYPE private_bytes(IDXGISwapChain3 *p, REFGUID key, UINT n, const void *v)
{
    (void)p; (void)key; (void)n; (void)v;
    return DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE private_object(IDXGISwapChain3 *p, REFGUID key, const IUnknown *v)
{
    (void)p; (void)key; (void)v;
    return DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE get_private(IDXGISwapChain3 *p, REFGUID key, UINT *n, void *v)
{
    if (!n) return E_POINTER;
    if (key && IsEqualGUID(key,&close_handle_key) && local(p)->close_wait) {
        if (v && *n<sizeof(HANDLE)) {
            *n=sizeof(HANDLE);
            return DXGI_ERROR_MORE_DATA;
        }
        *n=sizeof(HANDLE);
        if (v) memcpy(v,&local(p)->close_wait,sizeof(HANDLE));
        return S_OK;
    }
    *n=0;
    return DXGI_ERROR_NOT_FOUND;
}

HANDLE WINAPI CWNeptuneCloseEvent(IDXGISwapChain3 *p)
{
    HANDLE event=NULL;
    UINT size=sizeof event;
    if (!p || IDXGISwapChain3_GetPrivateData(p,&close_handle_key,&size,&event)!=S_OK ||
        size!=sizeof event) return NULL;
    return event;
}

static HRESULT STDMETHODCALLTYPE no_object(IDXGISwapChain3 *p, REFIID iid, void **out)
{
    (void)p; (void)iid;
    if (!out) return E_POINTER;
    *out=NULL;
    return E_NOINTERFACE;
}

static HRESULT STDMETHODCALLTYPE fullscreen(IDXGISwapChain3 *p, BOOL full, IDXGIOutput *target)
{
    (void)p;
    return !full && !target ? S_OK : DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE get_fullscreen(IDXGISwapChain3 *p, BOOL *full, IDXGIOutput **target)
{
    (void)p;
    if (target) *target=NULL;
    if (full) *full=FALSE;
    return (target || full) ? S_OK : E_POINTER;
}

static HRESULT STDMETHODCALLTYPE get_desc(IDXGISwapChain3 *p, DXGI_SWAP_CHAIN_DESC *out)
{
    if (!out) return E_POINTER;
    struct chain *s=local(p);
    *out=(DXGI_SWAP_CHAIN_DESC){
        .BufferDesc={.Width=s->desc.Width,.Height=s->desc.Height,.Format=s->desc.Format},
        .SampleDesc=s->desc.SampleDesc,.BufferUsage=s->desc.BufferUsage,
        .BufferCount=s->desc.BufferCount,.OutputWindow=s->hwnd,.Windowed=TRUE,
        .SwapEffect=s->desc.SwapEffect,.Flags=s->desc.Flags};
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE resize_target(IDXGISwapChain3 *p, const DXGI_MODE_DESC *mode)
{
    (void)p; (void)mode;
    return DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE no_output(IDXGISwapChain3 *p, IDXGIOutput **out)
{
    (void)p;
    if (!out) return E_POINTER;
    *out=NULL;
    return DXGI_ERROR_NOT_FOUND;
}

static HRESULT STDMETHODCALLTYPE statistics(IDXGISwapChain3 *p, DXGI_FRAME_STATISTICS *out)
{
    (void)p;
    if (!out) return E_POINTER;
    *out=(DXGI_FRAME_STATISTICS){0};
    return DXGI_ERROR_FRAME_STATISTICS_DISJOINT;
}

static HRESULT STDMETHODCALLTYPE present_count(IDXGISwapChain3 *p, UINT *out)
{
    if (!out) return E_POINTER;
    *out=(UINT)local(p)->serial;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE get_desc1(IDXGISwapChain3 *p, DXGI_SWAP_CHAIN_DESC1 *out)
{
    if (!out) return E_POINTER;
    *out=local(p)->desc;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE fullscreen_desc(IDXGISwapChain3 *p, DXGI_SWAP_CHAIN_FULLSCREEN_DESC *out)
{
    (void)p;
    if (!out) return E_POINTER;
    *out=(DXGI_SWAP_CHAIN_FULLSCREEN_DESC){.Windowed=TRUE};
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE get_hwnd(IDXGISwapChain3 *p, HWND *out)
{
    if (!out) return E_POINTER;
    *out=local(p)->hwnd;
    return S_OK;
}

static BOOL STDMETHODCALLTYPE temporary_mono(IDXGISwapChain3 *p) { (void)p; return FALSE; }

static HRESULT STDMETHODCALLTYPE restriction(IDXGISwapChain3 *p, IDXGIOutput **out)
{
    (void)p;
    if (!out) return E_POINTER;
    *out=NULL;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE background(IDXGISwapChain3 *p, const DXGI_RGBA *color)
{
    (void)p; (void)color;
    return DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE get_background(IDXGISwapChain3 *p, DXGI_RGBA *color)
{
    (void)p;
    if (!color) return E_POINTER;
    *color=(DXGI_RGBA){0};
    return DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE rotate(IDXGISwapChain3 *p, DXGI_MODE_ROTATION rotation)
{
    (void)p;
    return rotation==DXGI_MODE_ROTATION_IDENTITY ? S_OK : DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE rotation(IDXGISwapChain3 *p, DXGI_MODE_ROTATION *out)
{
    (void)p;
    if (!out) return E_POINTER;
    *out=DXGI_MODE_ROTATION_IDENTITY;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE set_size(IDXGISwapChain3 *p, UINT w, UINT h)
{
    return w==local(p)->desc.Width && h==local(p)->desc.Height ? S_OK : DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE get_size(IDXGISwapChain3 *p, UINT *w, UINT *h)
{
    if (!w || !h) return E_POINTER;
    *w=local(p)->desc.Width;
    *h=local(p)->desc.Height;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE set_latency(IDXGISwapChain3 *p, UINT n)
{
    (void)p; (void)n;
    return DXGI_ERROR_INVALID_CALL; /* no FRAME_LATENCY_WAITABLE_OBJECT */
}

static HRESULT STDMETHODCALLTYPE get_latency(IDXGISwapChain3 *p, UINT *out)
{
    (void)p;
    if (!out) return E_POINTER;
    *out=0;
    return DXGI_ERROR_INVALID_CALL;
}

static HANDLE STDMETHODCALLTYPE waitable(IDXGISwapChain3 *p) { (void)p; return NULL; }

static HRESULT STDMETHODCALLTYPE set_matrix(IDXGISwapChain3 *p, const DXGI_MATRIX_3X2_F *m)
{
    (void)p; (void)m;
    return DXGI_ERROR_UNSUPPORTED;
}

static HRESULT STDMETHODCALLTYPE get_matrix(IDXGISwapChain3 *p, DXGI_MATRIX_3X2_F *out)
{
    (void)p;
    if (!out) return E_POINTER;
    *out=(DXGI_MATRIX_3X2_F){0};
    return DXGI_ERROR_UNSUPPORTED;
}

static UINT STDMETHODCALLTYPE current_index(IDXGISwapChain3 *p) { return local(p)->next; }

static HRESULT STDMETHODCALLTYPE color_support(IDXGISwapChain3 *p, DXGI_COLOR_SPACE_TYPE space, UINT *out)
{
    (void)p;
    if (!out) return E_POINTER;
    *out=space==DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709 ?
        DXGI_SWAP_CHAIN_COLOR_SPACE_SUPPORT_FLAG_PRESENT : 0;
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE set_color(IDXGISwapChain3 *p, DXGI_COLOR_SPACE_TYPE space)
{
    (void)p;
    return space==DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709 ? S_OK : DXGI_ERROR_UNSUPPORTED;
}

static const IDXGISwapChain3Vtbl methods={
    .QueryInterface=query, .AddRef=add_ref, .Release=release,
    .SetPrivateData=private_bytes, .SetPrivateDataInterface=private_object,
    .GetPrivateData=get_private, .GetParent=no_object, .GetDevice=device,
    .Present=present, .GetBuffer=buffer, .SetFullscreenState=fullscreen,
    .GetFullscreenState=get_fullscreen, .GetDesc=get_desc, .ResizeBuffers=resize,
    .ResizeTarget=resize_target, .GetContainingOutput=no_output, .GetFrameStatistics=statistics,
    .GetLastPresentCount=present_count, .GetDesc1=get_desc1, .GetFullscreenDesc=fullscreen_desc,
    .GetHwnd=get_hwnd, .GetCoreWindow=no_object, .Present1=present1,
    .IsTemporaryMonoSupported=temporary_mono, .GetRestrictToOutput=restriction,
    .SetBackgroundColor=background, .GetBackgroundColor=get_background,
    .SetRotation=rotate, .GetRotation=rotation, .SetSourceSize=set_size, .GetSourceSize=get_size,
    .SetMaximumFrameLatency=set_latency, .GetMaximumFrameLatency=get_latency,
    .GetFrameLatencyWaitableObject=waitable, .SetMatrixTransform=set_matrix,
    .GetMatrixTransform=get_matrix, .GetCurrentBackBufferIndex=current_index,
    .CheckColorSpaceSupport=color_support, .SetColorSpace1=set_color, .ResizeBuffers1=resize1
};
