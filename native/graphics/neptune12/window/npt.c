/* Per-context private-property transport. In particular, do not wrap
 * ExecuteCommandLists or recognize a swapchain by texture dimensions. */
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "receiver.h"
#include "npt_context.h"
#include "npt_com.h"
#include "npt_overrides.h"
#include "neptune-protocol/npt_protocol_defs.h"
#include "neptune-protocol/npt_protocol_host_id3d12object.h"
#include "neptune-protocol/npt_protocol_host_toplevel.h"
#include "neptune-protocol/npt_protocol_host_id3d12device.h"

_Static_assert(NPT_PROTOCOL_WIRE_VERSION==2 && CWN_D3D12_LAYOUT_OK, "NPT2 D3D12 ABI");

typedef struct npt_dispatch_context Dispatch;
struct cwn_renderer {
    struct npt_dispatch_toplevel_overrides top;
    struct npt_dispatch_id3d12device_overrides device_ops;
    HRESULT (*before_queue)(Dispatch *, struct npt_command_ID3D12Device_CreateCommandQueue *,
                            PFN_ID3D12Device_CreateCommandQueue);
    struct cwn_adapter adapter;
    atomic_bool opened;
    cwsi_context *device;
    void *direct;
    bool closed;
};

struct cwn_host {
    struct npt_dispatch_id3d12object_overrides properties;
    struct npt_context *ctx;
    _Atomic(Dispatch *) ring;
    atomic_bool ready;
    pthread_t thread;
    struct cwn_receiver receiver;
    struct cwn_renderer *renderer;
};

static const GUID command=CWN_COMMAND_GUID, receipt=CWN_RECEIPT_GUID, arm=CWN_ARM_GUID;

static bool same_thread(struct cwn_host *h)
{
    return atomic_load_explicit(&h->ready,memory_order_acquire) &&
           !atomic_load_explicit(&h->ctx->multi_ring,memory_order_acquire) &&
           h->ctx->ctx_id==h->receiver.context && pthread_equal(h->thread,pthread_self());
}

static struct cwn_receiver *get_receiver(Dispatch *d, bool opening)
{
    struct cwn_host *h=(struct cwn_host *)d->id3d12object_dispatch_overrides;
    if (npt_context_from_dispatch(d)!=h->ctx) return NULL;
    Dispatch *empty=NULL;
    if (opening && atomic_compare_exchange_strong(&h->ring,&empty,d)) {
        h->thread=pthread_self();
        atomic_store_explicit(&h->ready,true,memory_order_release);
    }
    if (atomic_load_explicit(&h->ring,memory_order_acquire)!=d || !same_thread(h)) return NULL;
    return &h->receiver;
}

static bool matches(const GUID *a, const GUID *b)
{
    return a && !memcmp(a,b,sizeof *b);
}

static HRESULT get_data(Dispatch *d, struct npt_command_ID3D12Object_GetPrivateData *a,
                        PFN_ID3D12Object_GetPrivateData original)
{
    if (matches(a->guid,&arm)) return NPT_E_INVALIDARG;
    if (!matches(a->guid,&receipt) && !matches(a->guid,&command))
        return original(a->_self,a->guid,a->pDataSize,a->pData);
    if (!a->pDataSize) return NPT_E_INVALIDARG;
    UINT size=*a->pDataSize;
    *a->pDataSize=0;
    if (!matches(a->guid,&receipt) || !a->pData || size!=CWN_BYTES || a->_cap_pData!=CWN_BYTES)
        return NPT_E_INVALIDARG;
    struct cwn_receiver *r=get_receiver(d,true);
    if (!r || r->in_call) return NPT_E_FAIL;
    r->in_call=true;
    int rc=cwn_read(r,a->_self);
    r->in_call=false;
    if (rc<0) return NPT_E_FAIL;
    memcpy(a->pData,&r->reply,CWN_BYTES);
    *a->pDataSize=CWN_BYTES;
    return 0;
}

/* The ring owner may have already snapshotted and restricted this packet. */
static HRESULT set_snapshot(struct cwn_receiver *r, void *object, bool watch,
                            const struct cwn_packet *packet)
{
    if (r->in_call) return NPT_E_INVALIDARG;
    r->in_call=true;
    int rc=watch ? cwn_watch(r,object,packet) : cwn_write(r,object,packet);
    r->in_call=false;
    return rc ? NPT_E_INVALIDARG : 0;
}

static HRESULT set_data(Dispatch *d, struct npt_command_ID3D12Object_SetPrivateData *a,
                        PFN_ID3D12Object_SetPrivateData original)
{
    bool watch=matches(a->guid,&arm);
    if (!watch && !matches(a->guid,&command) && !matches(a->guid,&receipt))
        return original(a->_self,a->guid,a->DataSize,a->pData);
    if ((!watch && !matches(a->guid,&command)) || !a->pData || a->DataSize!=CWN_BYTES)
        return NPT_E_INVALIDARG;
    struct cwn_receiver *r=get_receiver(d,false);
    if (!r || r->in_call) return NPT_E_INVALIDARG;
    struct cwn_packet packet;
    memcpy(&packet,a->pData,sizeof packet);
    return set_snapshot(r,a->_self,watch,&packet);
}

struct cwn_host *cwn_install(struct npt_context *ctx, uint32_t approved_context,
        uint64_t session, uint64_t generation, const struct cwn_consumer *consumer)
{
    return cwn_install_with_sources(ctx,approved_context,session,generation,consumer,NULL);
}

struct cwn_host *cwn_install_with_sources(struct npt_context *ctx, uint32_t approved_context,
        uint64_t session, uint64_t generation, const struct cwn_consumer *consumer,
        const struct cwn_source_policy *sources)
{
    if (!ctx || !approved_context || ctx->ctx_id!=approved_context || !session || !generation ||
        !consumer || !consumer->authorize || !consumer->offer || !consumer->drain ||
        !cwn_policy_valid(sources) || (sources && sources->terminal && !consumer->watch) ||
        (consumer->watch && consumer->wake) || (consumer->display_pending && !consumer->watch) ||
        ctx->on_worker_thread || ctx->dispatch.id3d12object_dispatch_overrides ||
        atomic_load_explicit(&ctx->multi_ring,memory_order_acquire)) return NULL;
    struct cwn_host *h=calloc(1,sizeof *h);
    if (!h) return NULL;
    h->ctx=ctx;
    atomic_init(&h->ring,NULL);
    atomic_init(&h->ready,false);
    h->receiver.sink=*consumer;
    h->receiver.authority=consumer->user;
    if (sources) h->receiver.sources=*sources;
    if (!h->receiver.sources.user) h->receiver.sources.user=consumer->user;
    h->receiver.context=approved_context;
    h->receiver.reply=cwn_packet_for(session,generation,1,CWN_HELLO,0,
        h->receiver.sources.factory_rebind ? CWN_HELLO_REBIND | h->receiver.sources.resize_modes : 0,0);
    if (sources && sources->terminal) h->receiver.reply.index|=CWN_HELLO_CLOSE_EVENT;
    if (sources && sources->width) {
        h->receiver.reply.width=sources->width;
        h->receiver.reply.height=sources->height;
    }
    h->receiver.reply.phase=consumer->display_pending ? CWN_OFFER_PACED :
                            consumer->watch ? CWN_OFFER_EVENT :
                            consumer->wake ? CWN_OFFER_ASYNC : CWN_OFFER;
    h->properties.GetPrivateData=get_data;
    h->properties.SetPrivateData=set_data;
    ctx->dispatch.id3d12object_dispatch_overrides=&h->properties;
    return h;
}

/* Device ownership is per approved context. The generated NPT dispatch
 * structs stay here, on the other side of the vkd3d compilation boundary. */
static HRESULT renderer_device(Dispatch *d, struct npt_command_D3D12CreateDevice *a)
{
    struct cwn_host *h=(struct cwn_host *)d->id3d12object_dispatch_overrides;
    if (a->ppDevice) *a->ppDevice=NULL;
    if (!h || !h->renderer || npt_context_from_dispatch(d)!=h->ctx ||
        !a->ppDevice || !a->_guest_id_ppDevice || a->pAdapter ||
        a->MinimumFeatureLevel!=D3D_FEATURE_LEVEL_11_0 ||
        !matches(a->riid,&NPT_IID_ID3D12Device)) return NPT_E_INVALIDARG;
    struct cwn_renderer *r=h->renderer;
    if (d->toplevel_dispatch_overrides!=&r->top ||
        atomic_exchange(&r->opened,true) || get_receiver(d,true)!=&h->receiver)
        return NPT_E_INVALIDARG;

    void *parent=NULL;
    uint64_t luid=0;
    int rc=r->adapter.acquire(r->adapter.user,&parent,&luid);
    /* A null parent would select cwsi_open's probe-only device. */
    if (!rc) rc=parent && luid ? cwsi_open_extent(parent,luid,h->receiver.reply.width,
        h->receiver.reply.height,&r->device) : CWSI_INVALID;
    if (parent) r->adapter.drop(parent);
    if (rc || !r->device || !same_thread(h) || !(*a->ppDevice=cwsi_device(r->device)))
        return NPT_E_FAIL;
    npt_com_add_ref(*a->ppDevice);
    return 0;
}

static HRESULT renderer_queue(Dispatch *d, struct npt_command_ID3D12Device_CreateCommandQueue *a,
                              PFN_ID3D12Device_CreateCommandQueue call)
{
    struct cwn_host *h=(struct cwn_host *)d->id3d12object_dispatch_overrides;
    if (!h || !h->renderer || get_receiver(d,false)!=&h->receiver) return NPT_E_INVALIDARG;
    struct cwn_renderer *r=h->renderer;
    if (d->id3d12device_dispatch_overrides!=&r->device_ops || !r->device || r->closed ||
        a->_self!=cwsi_device(r->device) || !a->pDesc || !a->riid || !call)
        return NPT_E_INVALIDARG;
    HRESULT hr=r->before_queue ? r->before_queue(d,a,call)
                               : call(a->_self,a->pDesc,a->riid,a->ppCommandQueue);
    a->ret=hr;
    /* Other valid queues are ordinary D3D objects. Never move the grant
     * from the first eligible DIRECT queue, even before the first HELLO. */
    if (!hr && !r->direct && a->_guest_id_ppCommandQueue && a->ppCommandQueue &&
        *a->ppCommandQueue && matches(a->riid,&NPT_IID_ID3D12CommandQueue) &&
        a->pDesc->Type==D3D12_COMMAND_LIST_TYPE_DIRECT && !a->pDesc->NodeMask &&
        !a->pDesc->Flags && !a->pDesc->Priority) {
        r->direct=*a->ppCommandQueue;
        npt_com_add_ref(r->direct);
    }
    return hr;
}

static cwsi_context *renderer_authorize(void *user, uint32_t context, void *direct)
{
    struct cwn_host *h=user;
    struct cwn_renderer *r=h->renderer;
    return context==h->receiver.context && direct && direct==r->direct &&
           !r->closed && same_thread(h) ? r->device : NULL;
}

static int renderer_close(void *user, cwsi_context *device)
{
    struct cwn_host *h=user;
    struct cwn_renderer *r=h->renderer;
    if (!same_thread(h) || !r->direct || !device || device!=r->device || r->closed) return -1;
    npt_com_release(r->direct);
    r->direct=NULL;
    if (cwsi_close(&r->device)!=CWSI_OK) return -1;
    r->closed=true;
    return 0;
}

struct cwn_host *cwn_renderer_attach(struct npt_context *ctx, uint32_t approved_context,
        uint64_t session, uint64_t generation, const struct cwn_adapter *adapter,
        const struct cwn_consumer *window, const struct cwn_source_policy *sources)
{
    if (!ctx || !adapter || !adapter->acquire || !adapter->drop ||
        !window || !window->user || !window->watch || !window->display_pending ||
        window->authorize || window->closed || window->wake) return NULL;
    Dispatch *d=&ctx->dispatch;
    if (npt_context_from_dispatch(d)!=ctx || !d->toplevel_dispatch_overrides ||
        !d->toplevel_dispatch_overrides->D3D12CreateDevice ||
        !d->id3d12device_dispatch_overrides || d->id3d12graphicscommandlist_dispatch_overrides ||
        !d->id3d12commandqueue_dispatch_overrides ||
        d->id3d12commandqueue_dispatch_overrides->ExecuteCommandLists) return NULL;

    struct cwn_renderer *r=calloc(1,sizeof *r);
    if (!r) return NULL;
    atomic_init(&r->opened,false);
    r->adapter=*adapter;
    r->top=*d->toplevel_dispatch_overrides;
    r->top.D3D12CreateDevice=renderer_device;
    r->device_ops=*d->id3d12device_dispatch_overrides;
    r->before_queue=r->device_ops.CreateCommandQueue;
    r->device_ops.CreateCommandQueue=renderer_queue;
    struct cwn_consumer sink=*window;
    sink.authorize=renderer_authorize;
    sink.closed=renderer_close;
    struct cwn_host *h=cwn_install_with_sources(ctx,approved_context,session,generation,&sink,sources);
    if (!h) { free(r); return NULL; }
    h->renderer=r;
    h->receiver.authority=h;
    d->toplevel_dispatch_overrides=&r->top;
    d->id3d12device_dispatch_overrides=&r->device_ops;
    return h;
}

int cwn_pump(struct cwn_host *h)
{
    if (!h || !atomic_load_explicit(&h->ring,memory_order_acquire) || !same_thread(h)) return -1;
    struct cwn_receiver *r=&h->receiver;
    if (r->in_call) return -1;
    r->in_call=true;
    int rc=cwn_progress(r);
    r->in_call=false;
    if (rc!=1) r->pump_armed=false;
    return rc;
}

bool cwn_after_destroy(struct cwn_host **host, struct cwn_packet *last)
{
    return cwn_after_destroy_counts(host,last,NULL);
}

bool cwn_after_destroy_counts(struct cwn_host **host, struct cwn_packet *last,
                              struct cwn_source_counts *totals)
{
    if (!host || !*host) return false;
    struct cwn_host *h=*host;
    struct cwn_packet p=h->receiver.reply;
    if (last) *last=p;
    if (totals) *totals=h->receiver.totals;
    bool clean=!h->receiver.pipe && p.op==CWN_CLOSE && p.phase==CWN_DRAINED && !p.error &&
        p.epoch && p.epoch==h->receiver.drained_epochs && p.serial==p.retired &&
        p.serial==h->receiver.drained_serial;
    /* A failed pipe can own outstanding DMA. The worker must be retired,
     * not recycled; its destruction thread cannot release ring-owned CWSI. */
    if (h->renderer) {
        struct cwn_renderer *r=h->renderer;
        clean=clean && r->closed && !r->device && !r->direct;
        free(r);
    }
    free(h);
    *host=NULL;
    return clean;
}
