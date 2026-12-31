#import <AppKit/AppKit.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#include <math.h>
#include <os/lock.h>
#include <pthread.h>
#include "session_owner.h"
#include "../../core/frame_credit.h"

enum { DisplaySlots=2, AttachAttempts=4 };

@interface CWNDisplay : NSObject {
@public
    __weak NSView *host;
    __weak NSWindow *staged;
    CADisplayLink *startup;
    CFTimeInterval attached;
    CAMetalLayer *layer;
    id<MTLRenderPipelineState> pipeline;
    dispatch_queue_t fetch, notifications;

    os_unfair_lock lock;
    pthread_t ring;
    struct cwn_notice pending;
    CWFrameLedger frames;
    uint64_t streamLimit;
    CFTimeInterval retryUntil;
    id<CAMetalDrawable> ready;
    bool fetching, closing, sealed, failed, stopping, rebind;
}
@end

/* All receipt predicates and subscription changes use the same lock.
 * The CWSI reader latch and the GPU status callback can arrive in either order. */
static bool drained(CWNDisplay *s)
{
    return cw_frame_drained(&s->frames) && !s->fetching && !s->ready;
}

void cwn_display_reserve_next(cwn_display *display, uint64_t fixed_frames)
{
    CWNDisplay *s=(__bridge CWNDisplay *)display;
    s->streamLimit=fixed_frames;
}

static void request_frame(CWNDisplay *s);

/* Under the ledger lock. One retry for the whole fetch, including attachment,
 * all priming attempts and resize. Never restart the guest's 5 s Present wait. */
static void begin_fetch(CWNDisplay *s)
{
    s->fetching=true;
    s->retryUntil=CACurrentMediaTime()+3.0;
}

/* Under the ledger lock. Both watch and receipt can be first; whichever
 * observes free credits starts at most one asynchronous drawable request. */
static bool available(CWNDisplay *s, enum cwn_edge edge)
{
    switch (edge) {
    case CWN_DRAWABLE: return !s->fetching && cw_frame_source_free(&s->frames) &&
                              cw_frame_credit(&s->frames);
    case CWN_READER:   return cw_frame_source_free(&s->frames);
    case CWN_FRAME: {
        uint32_t gate=cw_frame_gate_v1(&s->frames,s->streamLimit,s->fetching,s->ready!=nil);
        if (gate==CW_GATE_FETCH) {
            begin_fetch(s);
            request_frame(s);
        }
        return gate==CW_GATE_PRODUCE;
    }
    case CWN_SEAL:     return drained(s);
    }
    return false;
}

static void progress(CWNDisplay *s)
{
    struct cwn_notice n=s->pending;
    if (s->stopping || !n.fence || (!s->failed && !available(s,n.edge))) return;
    s->pending=(struct cwn_notice){0};
    dispatch_async(s->notifications,^{
        os_unfair_lock_lock(&s->lock);
        bool signal=!s->stopping;
        os_unfair_lock_unlock(&s->lock);
        if (!cwn_deliver(n,signal)) {
            os_unfair_lock_lock(&s->lock);
            s->failed=true;
            os_unfair_lock_unlock(&s->lock);
        }
    });
}

static int fail(CWNDisplay *s)
{
    os_unfair_lock_lock(&s->lock);
    if (!s->stopping && !s->sealed) s->failed=true;
    progress(s);
    os_unfair_lock_unlock(&s->lock);
    return -1;
}

static bool on_ring(CWNDisplay *s)
{
    if (!s->ring) s->ring=pthread_self();
    return pthread_equal(s->ring,pthread_self()) && !s->stopping && !s->sealed;
}

int cwn_display_watch(void *user, struct cwn_notice n)
{
    if (!user || pthread_main_np() || !n.fence || !n.ticket) return -1;
    CWNDisplay *s=(__bridge CWNDisplay *)user;
    os_unfair_lock_lock(&s->lock);
    bool ok=on_ring(s) && !s->pending.fence;
    if (n.edge==CWN_DRAWABLE)
        ok=ok && !s->closing && n.serial==s->frames.submitted+1;
    else
        ok=ok && n.serial==s->frames.submitted && (n.edge==CWN_SEAL ||
                (!s->closing && n.serial && (n.edge==CWN_READER || n.edge==CWN_FRAME)));
    if (ok) {
        s->pending=n;
        progress(s);
    }
    os_unfair_lock_unlock(&s->lock);
    return ok ? 0 : -1;
}

int cwn_display_pending(void *user, uint64_t serial)
{
    if (!user || pthread_main_np() || !serial) return -1;
    CWNDisplay *s=(__bridge CWNDisplay *)user;
    os_unfair_lock_lock(&s->lock);
    int rc=on_ring(s) && !s->failed && !s->closing && serial==s->frames.submitted
            ? !available(s,CWN_FRAME) : -1;
    os_unfair_lock_unlock(&s->lock);
    return rc;
}

int cwn_display_drain(void *user, uint64_t serial, bool closing)
{
    if (!user || pthread_main_np()) return -1;
    CWNDisplay *s=(__bridge CWNDisplay *)user;
    os_unfair_lock_lock(&s->lock);
    int rc=-1;
    if (on_ring(s) && !s->failed && serial==s->frames.submitted && (!s->closing || closing)) {
        s->closing=closing;
        rc=!drained(s);
        if (!rc) {
            s->sealed=closing;
            s->rebind=!closing;
        }
    }
    os_unfair_lock_unlock(&s->lock);
    return rc;
}

static bool active(CWNDisplay *s)
{
    os_unfair_lock_lock(&s->lock);
    bool ok=!s->failed && !s->stopping && !s->sealed;
    os_unfair_lock_unlock(&s->lock);
    return ok;
}

static id<MTLRenderPipelineState> make_pipeline(id<MTLDevice> device)
{
    NSString *source=@"#include <metal_stdlib>\nusing namespace metal;\n"
        "vertex float4 cover(uint i [[vertex_id]]) {"
        "  float2 p=float2((i<<1)&2,i&2); return float4(p*2.0f-1.0f,0.0f,1.0f); }\n"
        "fragment float4 pixel(float4 p [[position]],"
        "  texture2d<float,access::read> src [[texture(0)]]) { return src.read(uint2(p.xy)); }";
    id<MTLLibrary> lib=[device newLibraryWithSource:source options:nil error:NULL];
    MTLRenderPipelineDescriptor *d=[MTLRenderPipelineDescriptor new];
    d.vertexFunction=[lib newFunctionWithName:@"cover"];
    d.fragmentFunction=[lib newFunctionWithName:@"pixel"];
    d.colorAttachments[0].pixelFormat=MTLPixelFormatBGRA8Unorm;
    if (!d.vertexFunction || !d.fragmentFunction) return nil;
    return [device newRenderPipelineStateWithDescriptor:d error:NULL];
}

typedef void (^CWNFrameReady)(CWNDisplay *,id<CAMetalDrawable>);

static const CFTimeInterval DrawableWaitReserve=1.0;

/* While fetching, neither drain nor a new generation can pass. Consuming
 * retryUntil does not release the ticket or signal a waiting producer. */
static bool fetch_open_locked(CWNDisplay *s)
{
    return s->fetching && !s->ready && !s->failed && !s->stopping && !s->closing && !s->sealed;
}

static bool retry_current(CWNDisplay *s, CFTimeInterval deadline, CFTimeInterval reserve)
{
    os_unfair_lock_lock(&s->lock);
    bool current=fetch_open_locked(s) && !s->retryUntil;
    os_unfair_lock_unlock(&s->lock);
    return current && CACurrentMediaTime()+reserve<deadline;
}

/* Runs only on fetch. Keep the same ticket outstanding while Metal has no
 * drawable; a non-nil drawable failing any check is never retryable. */
static void next_frame(CWNDisplay *s, CFTimeInterval deadline, CWNFrameReady deliver)
{
    if (!active(s)) return;
    CAMetalLayer *layer=s->layer;
    if (deadline && !retry_current(s,deadline,DrawableWaitReserve)) {
        deliver(s,nil);
        return;
    }
    id<CAMetalDrawable> frame=[layer nextDrawable];
    if (!frame && !deadline && layer.allowsNextDrawableTimeout && s->pipeline.device &&
        layer.device==s->pipeline.device && layer.pixelFormat==MTLPixelFormatBGRA8Unorm &&
        layer.drawableSize.width>0 && layer.drawableSize.height>0) {
        os_unfair_lock_lock(&s->lock);
        CFTimeInterval until=s->retryUntil;
        bool retry=fetch_open_locked(s) && CACurrentMediaTime()+DrawableWaitReserve<until;
        if (retry) s->retryUntil=0;
        os_unfair_lock_unlock(&s->lock);
        if (retry) {
            __weak CWNDisplay *weak=s;
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW,16*NSEC_PER_MSEC),s->fetch,^{
                @autoreleasepool {
                    CWNDisplay *live=weak;
                    if (live) next_frame(live,until,deliver);
                }
            });
            return;
        }
    }
    id<MTLTexture> t=frame.texture;
    if (!frame || frame.layer!=s->layer || t.device!=s->pipeline.device ||
        t.width!=s->layer.drawableSize.width || t.height!=s->layer.drawableSize.height ||
        t.pixelFormat!=MTLPixelFormatBGRA8Unorm || t.sampleCount!=1 ||
        (deadline && !retry_current(s,deadline,0))) frame=nil;
    deliver(s,frame);
}

static void fetch_frame(CWNDisplay *s, CWNFrameReady deliver)
{
    dispatch_async(s->fetch,^{ @autoreleasepool {
        next_frame(s,0,deliver);
    }});
}

static void request_frame(CWNDisplay *display)
{
    fetch_frame(display,^(CWNDisplay *s,id<CAMetalDrawable> frame) {
        os_unfair_lock_lock(&s->lock);
        if (!s->stopping) {
            if (!frame || !fetch_open_locked(s)) s->failed=true;
            else s->ready=frame;
            s->fetching=false;
            progress(s);
        }
        os_unfair_lock_unlock(&s->lock);
    });
}

/* Only after a full drain. The ring keeps the fetch ticket while the
 * main thread changes the backing size of the same layer and NSWindow.
 * No borrowed texture or device crosses the asynchronous handoff. */
static void resize_frame(CWNDisplay *s, CGSize size)
{
    dispatch_async(dispatch_get_main_queue(),^{
        if (!active(s)) return;
        NSView *view=s->host;
        if (!view.window.visible || !view.layer || s->layer.superlayer!=view.layer) {
            fail(s);
            return;
        }
        [CATransaction begin];
        [CATransaction setDisableActions:YES];
        s->layer.drawableSize=size;
        [CATransaction setCompletionBlock:^{
            if (active(s)) request_frame(s);
        }];
        [CATransaction commit];
    });
}

/* Prime only the new layer, never the borrowed CWSI queue or source. No
 * application drawable is replayed, even if its presentedTime is zero. */
static void prime(CWNDisplay *display, id<MTLCommandQueue> previous, unsigned remaining)
{
    fetch_frame(display,^(CWNDisplay *s,id<CAMetalDrawable> bg) {
        if (!active(s)) return;
        if (!bg) { fail(s); return; }
        id<MTLCommandQueue> queue=previous ?: [s->pipeline.device newCommandQueueWithMaxCommandBufferCount:1];
        id<MTLCommandBuffer> cb=[queue commandBuffer];
        if (!cb) { fail(s); return; }
        MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
        pass.colorAttachments[0].texture=bg.texture;
        pass.colorAttachments[0].loadAction=MTLLoadActionClear;
        pass.colorAttachments[0].clearColor=MTLClearColorMake(0,0,0,1);
        pass.colorAttachments[0].storeAction=MTLStoreActionStore;
        id<MTLRenderCommandEncoder> enc=[cb renderCommandEncoderWithDescriptor:pass];
        if (!enc) { fail(s); return; }
        [enc endEncoding];

        /* Only this attempt's two callbacks share these fields. A late GPU
         * error must not follow a successful handoff to the first source. */
        __weak CWNDisplay *weak=s;
        __block bool completed=false;
        __block double presented=-1;
        void (^finish)(bool,double)=^(bool gpu, double time) {
            CWNDisplay *live=weak;
            if (!live) return;
            if (!isfinite(time) || time<0) { fail(live); return; }
            os_unfair_lock_lock(&live->lock);
            if (gpu) completed=true;
            else presented=time;
            double t=completed ? presented : -1;
            os_unfair_lock_unlock(&live->lock);
            if (t<0) return;
            /* Some virtual displays return 0 even with a visible, changing
             * window. Only the GPU and drawable return are startup gates.
             * Never substitute a callback time for a positive timestamp. */
            if (t>0 || remaining==1) request_frame(live);
            else prime(live,queue,remaining-1);
        };
        [cb addCompletedHandler:^(id<MTLCommandBuffer> done) {
            finish(true,done.status==MTLCommandBufferStatusCompleted && !done.error ? 0 : -1);
        }];
        uint64_t drawable=bg.drawableID;
        [bg addPresentedHandler:^(id<MTLDrawable> shown) {
            finish(false,shown.drawableID==drawable ? shown.presentedTime : -1);
        }];
        [cb presentDrawable:bg];
        [cb commit];
    });
}

@implementation CWNDisplay
- (instancetype)init
{
    if ((self=[super init])) {
        lock=OS_UNFAIR_LOCK_INIT;
        fetch=dispatch_queue_create("cw.neptune.drawable",DISPATCH_QUEUE_SERIAL);
        notifications=dispatch_queue_create("cw.neptune.credit",DISPATCH_QUEUE_SERIAL);
    }
    return self;
}
- (void)windowClosing:(NSNotification *)note
{
    (void)note;
    [startup invalidate];
    startup=nil;
    fail(self);
}
- (void)attachedFrame:(CADisplayLink *)link
{
    if (link!=startup) return;
    NSWindow *window=host.window;
    if (!window || !layer.superlayer || !active(self)) {
        [link invalidate];
        startup=nil;
        fail(self);
        return;
    }
    if (link.timestamp<attached || !(window.occlusionState&NSWindowOcclusionStateVisible)) return;
    [link invalidate];
    startup=nil;
    prime(self,nil,AttachAttempts);
}
@end

static cwn_display *create_display(void *view, bool staged)
{
    if (!view || !pthread_main_np()) return NULL;
    NSView *host=(__bridge NSView *)view;
    if (!host.window || host.window.visible==staged || !host.layer ||
        CGRectIsEmpty(host.layer.bounds)) return NULL;
    CWNDisplay *s=[CWNDisplay new];
    if (!s) return NULL;
    s->host=host;
    if (staged) s->staged=host.window;
    [NSNotificationCenter.defaultCenter addObserver:s selector:@selector(windowClosing:)
            name:NSWindowWillCloseNotification object:host.window];
    return (__bridge_retained cwn_display *)s;
}

cwn_display *cwn_display_create(void *view) { return create_display(view,false); }
cwn_display *cwn_display_stage(void *view) { return create_display(view,true); }

/* Pass only value types across the lease boundary. Acquire an independent
 * reference to the exact device, never the default GPU. */
static void attach(CWNDisplay *s, uint64_t registry, CGSize size)
{
    dispatch_async(s->fetch,^{ @autoreleasepool {
        if (!active(s)) return;
        for (id<MTLDevice> device in MTLCopyAllDevices()) {
            if (device.registryID==registry) {
                s->pipeline=make_pipeline(device);
                break;
            }
        }
        if (!s->pipeline) { fail(s); return; }
        dispatch_async(dispatch_get_main_queue(),^{
            if (!active(s)) return;
            NSView *view=s->host;
            NSWindow *staged=s->staged;
            if (!view.layer || (staged ? staged!=view.window : !view.window.visible)) {
                fail(s);
                return;
            }
            CAMetalLayer *layer=[CAMetalLayer layer];
            layer.device=s->pipeline.device;
            layer.pixelFormat=MTLPixelFormatBGRA8Unorm;
            layer.framebufferOnly=YES;
            layer.opaque=YES;
            layer.displaySyncEnabled=YES;
            layer.maximumDrawableCount=DisplaySlots;
            layer.presentsWithTransaction=NO;
            layer.allowsNextDrawableTimeout=YES;
            layer.frame=view.layer.bounds;
            layer.autoresizingMask=kCALayerWidthSizable|kCALayerHeightSizable;
            layer.contentsGravity=kCAGravityResizeAspect;
            layer.drawableSize=size;
            [CATransaction begin];
            [CATransaction setDisableActions:YES];
            [view.layer addSublayer:layer];
            s->layer=layer;
            if (staged) {
                s->staged=nil;
                [staged orderFrontRegardless];
            }
            [CATransaction setCompletionBlock:^{
                dispatch_async(dispatch_get_main_queue(),^{
                    if (!active(s)) return;
                    s->attached=CACurrentMediaTime();
                    s->startup=[s->host.window displayLinkWithTarget:s selector:@selector(attachedFrame:)];
                    if (!s->startup) { fail(s); return; }
                    [s->startup addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
                });
            }];
            [CATransaction commit];
        });
    }});
}

static void source_returned(void *retained, uint64_t serial)
{
    CWNDisplay *s=(__bridge_transfer CWNDisplay *)retained;
    os_unfair_lock_lock(&s->lock);
    if (!s->stopping) {
        if (!cw_frame_apply_v1(&s->frames,CW_FRAME_SOURCE,s->frames.generation,serial))
            s->failed=true;
        progress(s);
    }
    os_unfair_lock_unlock(&s->lock);
}

static int encode(CWNDisplay *s, cwsi_image *image, const cwsi_view *v, id<CAMetalDrawable> frame)
{
    id<MTLTexture> source=(__bridge id<MTLTexture>)v->texture;
    id<MTLCommandQueue> queue=(__bridge id<MTLCommandQueue>)v->queue;
    if (s->pipeline.device!=queue.device || frame.texture.width!=source.width ||
        frame.texture.height!=source.height || frame.texture==source) return fail(s);
    id<MTLCommandBuffer> cb=[queue commandBuffer];
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture=frame.texture;
    pass.colorAttachments[0].loadAction=MTLLoadActionDontCare;
    pass.colorAttachments[0].storeAction=MTLStoreActionStore;
    id<MTLRenderCommandEncoder> enc=[cb renderCommandEncoderWithDescriptor:pass];
    if (!enc) return fail(s);
    [enc setRenderPipelineState:s->pipeline];
    [enc setFragmentTexture:source atIndex:0];
    [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [enc endEncoding];

    /* Reserve before commit. CA can return either slot first, independently
     * of the one in-flight GPU reader; serial parity is not a slot index. */
    uint64_t n=v->serial, generation=v->generation, drawable=frame.drawableID;
    os_unfair_lock_lock(&s->lock);
    if (s->failed || s->stopping || !cw_frame_apply_v1(&s->frames,CW_FRAME_RESERVE,generation,n)) {
        os_unfair_lock_unlock(&s->lock);
        return -1;
    }
    os_unfair_lock_unlock(&s->lock);

    [cb addCompletedHandler:^(id<MTLCommandBuffer> done) {
        bool ok=done.status==MTLCommandBufferStatusCompleted && !done.error;
        os_unfair_lock_lock(&s->lock);
        if (!s->stopping) {
            if (!ok || !cw_frame_apply_v1(&s->frames,CW_FRAME_GPU,generation,n)) s->failed=true;
            progress(s);
        }
        os_unfair_lock_unlock(&s->lock);
    }];
    __weak CWNDisplay *weak=s;
    [frame addPresentedHandler:^(id<MTLDrawable> shown) {
        CWNDisplay *live=weak;
        if (!live) return;
        double time=shown.presentedTime;
        bool ok=shown.drawableID==drawable && isfinite(time) && time>=0;
        os_unfair_lock_lock(&live->lock);
        if (!live->stopping) {
            uint32_t event=time>0 ? CW_FRAME_SHOWN : CW_FRAME_DISCARDED;
            if (!ok || !cw_frame_apply_v1(&live->frames,event,generation,n)) live->failed=true;
            progress(live);
        }
        os_unfair_lock_unlock(&live->lock);
    }];
    [cb presentDrawable:frame];
    void *retained=(__bridge_retained void *)s;
    if (cwsi_commit_notify(image,v,(__bridge void *)cb,source_returned,retained)==CWSI_OK)
        return 0; /* The receiver must never cancel an accepted lease. */
    (void)(__bridge_transfer CWNDisplay *)retained;
    os_unfair_lock_lock(&s->lock);
    (void)cw_frame_apply_v1(&s->frames,CW_FRAME_ABORT,generation,n);
    s->failed=true;
    progress(s);
    os_unfair_lock_unlock(&s->lock);
    return -1;
}

int cwn_display_offer(void *user, cwsi_image *image, const cwsi_view *v, unsigned sync)
{
    if (!user || pthread_main_np() || !image || !v || v->owner!=image || sync>1 ||
        !v->generation || !v->serial || v->serial==UINT64_MAX) return -1;
    @autoreleasepool {
        CWNDisplay *s=(__bridge CWNDisplay *)user;
        id<MTLDevice> device=(__bridge id<MTLDevice>)v->device;
        id<MTLTexture> src=(__bridge id<MTLTexture>)v->texture;
        id<MTLCommandQueue> queue=(__bridge id<MTLCommandQueue>)v->queue;
        if (!device || queue.device!=device || src.device!=device ||
            src.textureType!=MTLTextureType2D || src.pixelFormat!=MTLPixelFormatRGBA8Unorm ||
            src.storageMode!=MTLStorageModePrivate || !(src.usage&MTLTextureUsageShaderRead) ||
            src.sampleCount!=1 || src.arrayLength!=1 || src.mipmapLevelCount!=1) return fail(s);

        id<CAMetalDrawable> frame=nil;
        bool start=false, fetch=false, resize=false;
        os_unfair_lock_lock(&s->lock);
        bool changed=s->frames.generation && s->frames.generation!=v->generation;
        if (!on_ring(s) || s->closing || s->failed || v->serial!=s->frames.submitted+1 ||
            (changed && (!s->rebind || !drained(s) || v->generation<s->frames.generation ||
                         device!=s->pipeline.device))) {
            os_unfair_lock_unlock(&s->lock);
            return -1;
        }
        /* Only a successful resize drain permits a new BIND generation.
         * Serials and display counts belong to the chain, not a texture. */
        s->rebind=false;
        if (available(s,CWN_DRAWABLE)) {
            frame=s->ready;
            if (frame) s->ready=nil;
            else {
                start=!s->frames.generation;
                resize=changed && (src.width!=s->layer.drawableSize.width ||
                                   src.height!=s->layer.drawableSize.height);
                s->frames.generation=v->generation;
                begin_fetch(s);
                fetch=true;
            }
        }
        os_unfair_lock_unlock(&s->lock);
        if (frame) return encode(s,image,v,frame);
        if (start) attach(s,device.registryID,CGSizeMake(src.width,src.height));
        else if (resize) resize_frame(s,CGSizeMake(src.width,src.height));
        else if (fetch) request_frame(s);
        return 1;
    }
}

bool cwn_display_stop(cwn_display **display, struct cwn_display_counts *counts)
{
    if (!display || !*display || pthread_main_np()) return false;
    CWNDisplay *s=(__bridge_transfer CWNDisplay *)*display;
    *display=NULL;
    os_unfair_lock_lock(&s->lock);
    s->stopping=true;
    struct cwn_notice cancelled=s->pending;
    s->pending=(struct cwn_notice){0};
    os_unfair_lock_unlock(&s->lock);
    if (cancelled.fence) cwn_deliver(cancelled,false);
    dispatch_sync(s->notifications,^{});
    os_unfair_lock_lock(&s->lock);
    bool clean=s->sealed && !s->failed && drained(s);
    if (counts) *counts=(struct cwn_display_counts){
        .submitted=s->frames.submitted, .gpu_completed=s->frames.gpu_completed,
        .ca_returned=s->frames.display_returned, .ca_positive=s->frames.display_positive
    };
    os_unfair_lock_unlock(&s->lock);
    dispatch_async(dispatch_get_main_queue(),^{
        [NSNotificationCenter.defaultCenter removeObserver:s];
        [s->startup invalidate];
        s->startup=nil;
        [s->layer removeFromSuperlayer];
    });
    return clean;
}
