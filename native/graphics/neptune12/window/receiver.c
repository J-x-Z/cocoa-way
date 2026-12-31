/* CWN1 uses a private copy target unless the host explicitly builds for
 * a fixed cooperative producer with exclusive back-buffer ownership. */
#define COBJMACROS
#define WIDL_C_INLINE_WRAPPERS
#define VK_NO_PROTOTYPES
#include <vkd3d.h>
#include <stdlib.h>
#include <string.h>
#include "receiver.h"
#include "../../core/cwn_request.h"
#if CW_NEPTUNE_BORROW_RT
_Static_assert(CWN_BUFFERS==2,"borrowed source pair");
#endif

_Static_assert(CWN_D3D12_LAYOUT_OK, "vkd3d D3D12 ABI");
_Static_assert((int)CWSI_WIDTH==(int)CWN_WIDTH && (int)CWSI_HEIGHT==(int)CWN_HEIGHT &&
               (int)DXGI_FORMAT_R8G8B8A8_UNORM==(int)CWN_RGBA, "CWN1 scanout");

enum transfer { IDLE, COPYING, OFFERING, READING, DISPLAYING };
struct cwn_pipe {
    cwsi_context *ctx;
    cwsi_image *image;
    cwsi_view view;
    uint64_t image_generation;
    ID3D12CommandQueue *direct;
    ID3D12Resource *source[CWN_BUFFERS];
#if CW_NEPTUNE_BORROW_RT
    bool borrow;
#endif
    struct cwn_source_counts counts;
    ID3D12Fence *tail, *progress;
    uint64_t ticket;
    bool drain_started;
    ID3D12CommandAllocator *allocator;
    ID3D12GraphicsCommandList *list;
    enum transfer transfer;
    uint32_t epoch;
    unsigned bound, next;
};

static int fault(struct cwn_receiver *r, HRESULT hr)
{
    r->reply.phase=CWN_FAILED;
    r->reply.error=(uint32_t)(FAILED(hr) ? hr : E_FAIL);
    return -1;
}

static bool authorized(struct cwn_receiver *r)
{
    return r->pipe && r->pipe->ctx==r->sink.authorize(r->authority,r->context,r->pipe->direct);
}

bool cwn_deliver(struct cwn_notice n, bool signal)
{
    ID3D12Fence *f=n.fence;
    if (!f || !n.ticket) return false;
    bool ok=!signal || (ID3D12Fence_GetCompletedValue(f)==n.ticket-1 &&
                        ID3D12Fence_Signal(f,n.ticket)==S_OK);
    ID3D12Fence_Release(f);
    return ok;
}

/* Only for a view that has not been accepted by the consumer. */
static int reject_view(struct cwn_receiver *r)
{
    struct cwn_pipe *p=r->pipe;
    cwsi_cancel_read(p->image,&p->view);
    p->view=(cwsi_view){0};
    return fault(r,E_FAIL);
}

static int acquire_source(struct cwn_receiver *r)
{
    struct cwn_pipe *p=r->pipe;
    uint64_t n=r->reply.serial;
    int rc=cwsi_acquire(p->image,n,&p->view);
    if (rc==CWSI_AGAIN) return 1;
    if (rc!=CWSI_OK) return fault(r,E_FAIL);
    if (p->view.owner!=p->image || p->view.serial!=n || !p->view.generation ||
        (p->image_generation && p->view.generation!=p->image_generation))
        return reject_view(r);
    p->image_generation=p->view.generation;
    p->transfer=OFFERING;
    return 0;
}

/* A watch is valid only for the exact receipt the guest just inspected.
 * The separate fence never authorizes reuse or advances the receipt. */
int cwn_watch(struct cwn_receiver *r, void *object, const struct cwn_packet *packet)
{
    struct cwn_pipe *p=r->pipe;
    if (!p || !object || !r->sink.watch || !authorized(r) ||
        r->reply.phase==CWN_FAILED || p->ticket>=UINT64_MAX-1) return -1;
    struct cwn_packet want=r->reply;
    want.retired=p->ticket+1;
    if (memcmp(&want,packet,sizeof want)) return fault(r,E_INVALIDARG);
    enum cwn_edge edge;
    if ((p->transfer==COPYING || p->transfer==OFFERING) && want.phase==CWN_COPYING)
        edge=CWN_DRAWABLE;
    else if ((p->transfer==READING || p->transfer==DISPLAYING) && want.phase==CWN_QUEUED)
        edge=r->sink.display_pending && want.sync ? CWN_FRAME : CWN_READER;
    else if (p->transfer==IDLE && p->tail && want.phase==CWN_DRAINING)
        edge=CWN_SEAL;
    else return fault(r,E_INVALIDARG);

    if (!p->progress) {
        ID3D12Fence *f=NULL;
        ID3D12Device *d=NULL;
        if (ID3D12Object_QueryInterface((ID3D12Object *)object,&IID_ID3D12Fence,
                                        (void **)&f)!=S_OK || !f)
            return fault(r,E_NOINTERFACE);
        bool ok=(void *)f==object && ID3D12Fence_GetDevice(f,&IID_ID3D12Device,
                  (void **)&d)==S_OK && d && d==cwsi_device(p->ctx);
        if (d) ID3D12Device_Release(d);
        if (!ok) {
            ID3D12Fence_Release(f);
            return fault(r,E_INVALIDARG);
        }
        p->progress=f;
    }
    if (object!=p->progress || ID3D12Fence_GetCompletedValue(p->progress)!=p->ticket)
        return fault(r,E_INVALIDARG);
    /* The producer may have finished since the guest read COPYING. Hold
     * that view for the next read and arm drawable credit, not a second
     * queue signal. The display checks readiness as it registers the watch. */
    if (p->transfer==COPYING && acquire_source(r)<0) return -1;
    ++p->ticket;
    if (p->transfer==COPYING || (edge==CWN_SEAL && !p->drain_started)) {
        /* The copy or terminal DIRECT fence has already been enqueued.
         * Append a marker instead of blocking the NPT dispatch thread. */
        if (ID3D12CommandQueue_Signal(p->direct,p->progress,p->ticket)!=S_OK)
            return fault(r,E_FAIL);
    } else {
        struct cwn_notice n={edge,want.serial,p->ticket,p->progress};
        ID3D12Fence_AddRef(p->progress);
        if (r->sink.watch(r->sink.user,n)) {
            cwn_deliver(n,false);
            if (p->transfer==OFFERING) return reject_view(r);
            return fault(r,E_FAIL);
        }
    }
    return 0;
}

static int open_pipe(struct cwn_receiver *r, ID3D12Object *object)
{
    ID3D12CommandQueue *q=NULL;
    if (r->reply.op!=CWN_HELLO || r->reply.phase==CWN_FAILED || !object ||
        ID3D12Object_QueryInterface(object,&IID_ID3D12CommandQueue,(void **)&q)!=S_OK || !q)
        return -1;
    D3D12_COMMAND_QUEUE_DESC desc=ID3D12CommandQueue_GetDesc(q);
    if ((void *)q!=(void *)object || desc.Type!=D3D12_COMMAND_LIST_TYPE_DIRECT ||
        desc.NodeMask>1 || desc.Flags) goto reject;
    cwsi_context *ctx=r->sink.authorize(r->authority,r->context,q);
    ID3D12Device *dev=NULL;
    if (!ctx || ID3D12CommandQueue_GetDevice(q,&IID_ID3D12Device,(void **)&dev)!=S_OK || !dev)
        goto reject;
    bool match=dev==cwsi_device(ctx) &&
               cwsi_matches_extent(ctx,r->reply.width,r->reply.height);
    ID3D12Device_Release(dev);
    if (!match) goto reject;
    struct cwn_pipe *p=calloc(1,sizeof *p);
    if (!p) goto reject;
    if (r->sources.resize_modes &&
        cwsi_grant_modes(ctx,r->sources.resize_modes)!=CWSI_OK) {
        free(p);
        goto reject;
    }
    p->ctx=ctx;
    p->direct=q;
    p->epoch=1;
    r->pipe=p;
    return 0;
reject:
    ID3D12CommandQueue_Release(q);
    return -1;
}

static HRESULT bind_source(struct cwn_pipe *p, ID3D12Object *object)
{
    ID3D12Resource *src=NULL;
    if (ID3D12Object_QueryInterface(object,&IID_ID3D12Resource,(void **)&src)!=S_OK || !src)
        return E_NOINTERFACE;
    ID3D12Device *device=NULL;
    if ((void *)src!=(void *)object || src==p->source[0] ||
        ID3D12Resource_GetDevice(src,&IID_ID3D12Device,(void **)&device)!=S_OK || !device)
        goto reject;
    bool match=device==cwsi_device(p->ctx);
    ID3D12Device_Release(device);
    D3D12_HEAP_PROPERTIES heap;
    D3D12_HEAP_FLAGS flags;
    D3D12_RESOURCE_DESC desc=ID3D12Resource_GetDesc(src);
    if (!match || ID3D12Resource_GetHeapProperties(src,&heap,&flags)!=S_OK ||
        heap.Type!=D3D12_HEAP_TYPE_DEFAULT || heap.CreationNodeMask!=1 ||
        heap.VisibleNodeMask!=1 || flags!=D3D12_HEAP_FLAG_NONE ||
        desc.Dimension!=D3D12_RESOURCE_DIMENSION_TEXTURE2D ||
        !cwsi_matches_extent(p->ctx,desc.Width,desc.Height) ||
        desc.DepthOrArraySize!=1 || desc.MipLevels!=1 ||
        desc.Format!=DXGI_FORMAT_R8G8B8A8_UNORM ||
        desc.SampleDesc.Count!=1 || desc.SampleDesc.Quality ||
        desc.Layout!=D3D12_TEXTURE_LAYOUT_UNKNOWN ||
        desc.Flags!=D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET) goto reject;
    p->source[p->bound++]=src; /* QI reference survives guest Release. */
    return S_OK;
reject:
    ID3D12Resource_Release(src);
    return E_INVALIDARG;
}

static D3D12_RESOURCE_BARRIER transition(ID3D12Resource *resource,
        D3D12_RESOURCE_STATES before, D3D12_RESOURCE_STATES after)
{
    return (D3D12_RESOURCE_BARRIER){.Type=D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        .Transition={.pResource=resource,.Subresource=D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                     .StateBefore=before,.StateAfter=after}};
}

static HRESULT record_copy(struct cwn_pipe *p, ID3D12Resource *from, ID3D12Resource *to)
{
    ID3D12Device *device=cwsi_device(p->ctx);
    HRESULT hr;
    if (!p->list) {
        hr=ID3D12Device_CreateCommandAllocator(device,D3D12_COMMAND_LIST_TYPE_DIRECT,
                &IID_ID3D12CommandAllocator,(void **)&p->allocator);
        if (hr!=S_OK || !p->allocator) return FAILED(hr) ? hr : E_FAIL;
        hr=ID3D12Device_CreateCommandList(device,0,D3D12_COMMAND_LIST_TYPE_DIRECT,p->allocator,
                NULL,&IID_ID3D12GraphicsCommandList,(void **)&p->list);
    } else {
        /* We only get here after the previous D3D fence AND reader retired. */
        hr=ID3D12CommandAllocator_Reset(p->allocator);
        if (hr!=S_OK) return hr;
        hr=ID3D12GraphicsCommandList_Reset(p->list,p->allocator,NULL);
    }
    if (hr!=S_OK || !p->list) return FAILED(hr) ? hr : E_FAIL;
    D3D12_RESOURCE_BARRIER enter[]={
        transition(from,D3D12_RESOURCE_STATE_PRESENT,D3D12_RESOURCE_STATE_COPY_SOURCE),
        transition(to,D3D12_RESOURCE_STATE_COMMON,D3D12_RESOURCE_STATE_COPY_DEST)};
    D3D12_RESOURCE_BARRIER leave[]={
        transition(from,D3D12_RESOURCE_STATE_COPY_SOURCE,D3D12_RESOURCE_STATE_PRESENT),
        transition(to,D3D12_RESOURCE_STATE_COPY_DEST,D3D12_RESOURCE_STATE_COMMON)};
    ID3D12GraphicsCommandList_ResourceBarrier(p->list,2,enter);
    ID3D12GraphicsCommandList_CopyResource(p->list,to,from);
    ID3D12GraphicsCommandList_ResourceBarrier(p->list,2,leave);
    return ID3D12GraphicsCommandList_Close(p->list);
}

static int copy_source(struct cwn_receiver *r,uint64_t n)
{
    struct cwn_pipe *p=r->pipe;
    ID3D12Resource *to=NULL;
    if (cwsi_begin(p->image,n,&to)!=CWSI_OK || !to) return fault(r,E_FAIL);
    HRESULT hr=record_copy(p,p->source[p->next],to);
    if (hr!=S_OK) {
        cwsi_discard_recording(p->image,n);
        return fault(r,hr);
    }
    ID3D12CommandList *list=(ID3D12CommandList *)p->list;
    ID3D12CommandQueue_ExecuteCommandLists(p->direct,1,&list);
    return 0;
}

static int submit(struct cwn_receiver *r)
{
    struct cwn_pipe *p=r->pipe;
    uint64_t n=r->reply.serial;
    if (!p->image) {
#if CW_NEPTUNE_BORROW_RT
        if (r->sources.allow_pair && r->sources.allow_pair(r->sources.user,r->context,
                r->reply.session,r->reply.generation,p->epoch,p->direct)) {
            int rc=cwsi_image_pair(p->ctx,p->direct,p->source,&p->image);
            if (rc!=CWSI_OK && rc!=CWSI_UNSUPPORTED) return fault(r,E_FAIL);
            p->borrow=rc==CWSI_OK;
        }
#endif
        if (!p->image && cwsi_image_create(p->ctx,p->direct,&p->image)!=CWSI_OK)
            return fault(r,E_FAIL);
    }
#if CW_NEPTUNE_BORROW_RT
    if (p->borrow) {
        if (cwsi_begin_source(p->image,n,p->next,p->source[p->next])!=CWSI_OK)
            return fault(r,E_FAIL);
    } else
#endif
    {
        if (copy_source(r,n)) return -1;
    }
    /* Same private queue fence for both paths. The guest's app fence is
     * issued after Present and is neither required nor sufficient here. */
    p->transfer=COPYING;
    if (cwsi_signal(p->image,n)!=CWSI_OK) return fault(r,E_FAIL);
    p->next=(p->next+1)%CWN_BUFFERS;
    r->reply.phase=CWN_COPYING;
    if (r->sink.wake) {
        /* A receipt may retire an image before the scheduled pump runs.
         * That wake belongs to the pipe, not the old frame. */
        if (!r->pump_armed) {
            if (r->sink.wake(r->sink.user)) return fault(r,E_FAIL);
            r->pump_armed=true;
        }
        r->reply.phase=CWN_QUEUED;
    }
    return 0;
}

int cwn_progress(struct cwn_receiver *r)
{
    struct cwn_pipe *p=r->pipe;
    if (r->reply.phase==CWN_FAILED) return -1;
    if (!p || p->transfer==IDLE) return 0;
    if (!authorized(r)) return fault(r,E_ABORT);
    uint64_t n=r->reply.serial;
    if (p->transfer==COPYING) {
        int rc=acquire_source(r);
        if (rc) return rc;
    } else if (p->transfer==OFFERING &&
               FAILED(ID3D12Device_GetDeviceRemovedReason(cwsi_device(p->ctx)))) {
        /* A view acquired on a previous ring call has waited for credit. */
        return reject_view(r);
    }
    if (p->transfer==OFFERING) {
        int rc=r->sink.offer(r->sink.user,p->image,&p->view,r->reply.sync);
        if (rc==1) return 1;
        if (rc) return reject_view(r);
        p->view=(cwsi_view){0};
        p->transfer=READING;
        r->reply.phase=CWN_QUEUED;
    }
    if (p->transfer==READING) {
        int rc=cwsi_poll(p->image,n);
        if (rc==CWSI_AGAIN) return 1;
        if (rc!=CWSI_OK) return fault(r,E_FAIL);
        /* No further references to the source, even if display lags. */
        p->transfer=DISPLAYING;
    }
    if (r->sink.display_pending && r->reply.sync) {
        int rc=r->sink.display_pending(r->sink.user,n);
        if (rc==1) return 1;
        if (rc) return fault(r,E_FAIL);
    }
#if CW_NEPTUNE_BORROW_RT
    if (p->borrow) p->counts.borrowed[r->reply.index]++;
    else
#endif
        p->counts.copied++;
    p->transfer=IDLE;
    r->reply.retired=n;
    r->reply.phase=CWN_RELEASED;
    return 0;
}

static int signal_tail(struct cwn_receiver *r)
{
    struct cwn_pipe *p=r->pipe;
    if (!p->tail) {
        HRESULT hr=ID3D12Device_CreateFence(cwsi_device(p->ctx),0,D3D12_FENCE_FLAG_NONE,
                &IID_ID3D12Fence,(void **)&p->tail);
        if (hr!=S_OK || !p->tail) return fault(r,hr);
    }
    /* A client may have submitted work without presenting it. */
    HRESULT hr=ID3D12CommandQueue_Signal(p->direct,p->tail,p->epoch);
    if (hr!=S_OK) return fault(r,hr);
    p->drain_started=false;
    r->reply.phase=CWN_DRAINING;
    return 0;
}

static int finish_tail(struct cwn_receiver *r)
{
    struct cwn_pipe *p=r->pipe;
    uint64_t done=ID3D12Fence_GetCompletedValue(p->tail);
    if (done<p->epoch) return 1;
    if (done!=p->epoch || ID3D12Device_GetDeviceRemovedReason(cwsi_device(p->ctx))!=S_OK)
        return fault(r,E_FAIL);
    bool closing=r->reply.op==CWN_CLOSE;
    p->drain_started=true;
    int rc=r->sink.drain(r->sink.user,r->reply.serial,closing);
    if (rc==1) return 1;
    if (rc) return fault(r,E_FAIL);
    const uint32_t epoch=p->epoch;
    const struct cwn_source_counts released=p->counts;
    if (r->reply.epoch!=epoch || r->reply.serial!=r->reply.retired ||
        !cw_cwn_retire_v1(r->drained_serial,r->reply.serial,r->drained_epochs,epoch,
                          released.borrowed[0],released.borrowed[1],released.copied))
        return fault(r,E_FAIL);
    if (p->list) ID3D12GraphicsCommandList_Release(p->list);
    if (p->allocator) ID3D12CommandAllocator_Release(p->allocator);
    p->list=NULL;
    p->allocator=NULL;
    const bool resize=!closing && !cwsi_matches_extent(p->ctx,r->reply.width,r->reply.height);
    /* A changed extent invalidates even the private copy target. A new
     * borrowed epoch must also earn a fresh grant after copy fallback. */
    bool discard=closing || resize;
#if CW_NEPTUNE_BORROW_RT
    discard=discard || p->borrow || r->sources.allow_pair;
    p->borrow=false;
#endif
    if (discard && p->image) {
        if (cwsi_image_destroy(&p->image)!=CWSI_OK) return fault(r,E_FAIL);
        p->image_generation=0;
    }
    for (unsigned i=0; i<p->bound; ++i) {
        ID3D12Resource_Release(p->source[i]);
        p->source[i]=NULL;
    }
    p->bound=p->next=0;
    if (closing) {
        cwsi_context *ctx=p->ctx;
        if (p->progress) ID3D12Fence_Release(p->progress);
        ID3D12Fence_Release(p->tail);
        ID3D12CommandQueue_Release(p->direct);
        free(p);
        r->pipe=NULL;
        if (r->sink.closed && r->sink.closed(r->authority,ctx)) return fault(r,E_FAIL);
    } else {
        if (resize && cwsi_select_extent(p->ctx,r->reply.width,r->reply.height)!=CWSI_OK)
            return fault(r,E_FAIL);
        p->counts=(struct cwn_source_counts){0};
        ++p->epoch;
    }
    /* Publish only after the last potentially failing handoff. The epoch
     * check bounds each sum by the cumulative, non-wrapping serial. */
    r->drained_epochs=epoch;
    r->drained_serial=r->reply.serial;
    r->totals.copied+=released.copied;
    for (unsigned i=0;i<CWN_BUFFERS;++i) r->totals.borrowed[i]+=released.borrowed[i];
    r->reply.phase=CWN_DRAINED;
    if (r->sources.drained) r->sources.drained(r->sources.user,epoch,&released);
    if (closing && r->sources.terminal) r->sources.terminal(r->sources.terminal_cookie);
    return 0;
}

int cwn_write(struct cwn_receiver *r, void *receiver, const struct cwn_packet *msg)
{
    struct cwn_pipe *p=r->pipe;
    if (!p || !receiver || p->transfer!=IDLE || !authorized(r)) return fault(r,E_INVALIDARG);
    uint32_t op=cw_cwn_plan_modes_v1(&r->reply,msg,p->epoch,p->bound,p->next,
                                      r->sources.fixed_frames,r->sources.resize_modes);
    if (!op || (op==CWN_PRESENT && receiver!=p->source[p->next]) ||
        ((op==CWN_RESIZE || op==CWN_CLOSE) && receiver!=p->direct))
        return fault(r,E_INVALIDARG);
    uint64_t n=r->reply.serial;
    r->reply=*msg;
    r->reply.retired=n;
    if (op==CWN_PRESENT) return submit(r);
    if (op==CWN_BIND) {
        HRESULT hr=bind_source(p,receiver);
        if (hr!=S_OK) return fault(r,hr);
        r->reply.phase=CWN_BOUND;
        return 0;
    }
    return signal_tail(r);
}

int cwn_read(struct cwn_receiver *r, void *queue)
{
    if (!r->pipe) return open_pipe(r,queue);
    if (queue!=r->pipe->direct) return -1;
    if (r->reply.phase==CWN_FAILED) return 0;
    if (r->pipe->transfer!=IDLE) cwn_progress(r);
    else if (!authorized(r)) fault(r,E_ABORT);
    else if (r->reply.phase==CWN_DRAINING) finish_tail(r);
    return 0; /* Always return a correlated error packet on a backend fault. */
}
