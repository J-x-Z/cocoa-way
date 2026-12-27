// Trusted fixture only. The host, never the guest, encodes all Metal work.
#import <Metal/Metal.h>
#include "Host.h"
#include "Session.h"
#include <dispatch/dispatch.h>
#include <inttypes.h>
#include <math.h>
#include <stdio.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "%d: %s\n", __LINE__, #x); return 1; } } while (0)

// Strong ownership spans cw_hvf_session, including hv_vm_unmap and VM teardown.
static id<MTLBuffer> shared[2];
static unsigned depth = 1;
typedef struct {
    Staging staged;
    uint64_t stage, submit, gpu, wait;
} Sample;

static uint64_t now(void) {
    return clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW);
}

static int completed(id<MTLCommandBuffer> cmd) {
    if (cmd.status == MTLCommandBufferStatusCompleted) return 1;
    fprintf(stderr, "Metal: %s\n", cmd.error.localizedDescription.UTF8String ?: "incomplete");
    return 0;
}

static int produce(const CWBoard *b, Handoff grant, uint64_t *start, uint64_t *step) {
    *start = now();
    hv_return_t rc = hv_vcpu_run(b->cpu);
    *step = now() - *start;
    CHECK(rc == HV_SUCCESS && b->trap->reason == HV_EXIT_REASON_EXCEPTION);
    uint64_t esr = b->trap->exception.syndrome;
    CHECK((esr >> 26) == 0x16 && (esr & 0xffff) == READY);
    CHECK(authorized(b->ram, &grant));
    return 0;
}

static void encodeUpdate(id<MTLBlitCommandEncoder> blit, id<MTLBuffer> src, id<MTLTexture> texture,
                         Handoff d) {
    [blit copyFromBuffer:src sourceOffset:d.offset sourceBytesPerRow:STRIDE sourceBytesPerImage:0
              sourceSize:MTLSizeMake(d.w, d.h, 1) toTexture:texture destinationSlice:0
        destinationLevel:0 destinationOrigin:MTLOriginMake(d.x, d.y, 0)];
}

static void snapshot(id<MTLBlitCommandEncoder> blit, id<MTLTexture> texture,
                     id<MTLBuffer> readback, size_t offset) {
    [blit copyFromTexture:texture sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0)
               sourceSize:MTLSizeMake(WIDTH, HEIGHT, 1) toBuffer:readback
        destinationOffset:offset destinationBytesPerRow:STRIDE destinationBytesPerImage:0];
}

static int upload(id<MTLCommandQueue> queue, id<MTLBuffer> src, id<MTLTexture> texture,
                  Handoff d, Sample *s) {
    if (src != shared[0]) {
        uint64_t start = now();
        s->staged = stage(src.contents, shared[0].contents, d);
        s->stage = now() - start;
    }
    uint64_t start = now();
    id<MTLCommandBuffer> cmd = [queue commandBuffer];
    id<MTLBlitCommandEncoder> blit = [cmd blitCommandEncoder];
    CHECK(blit);
    encodeUpdate(blit, src, texture, d);
    [blit endEncoding];
    [cmd commit];
    uint64_t committed = now();
    [cmd waitUntilCompleted];
    s->wait = now() - committed;
    s->submit = committed - start;
    CHECK(completed(cmd));
    double begin = cmd.GPUStartTime, end = cmd.GPUEndTime;
    if (begin > 0 && end > begin && isfinite(end)) s->gpu = llround((end - begin) * 1e9);
    return 0;
}

// A separate, untimed test command reads both private textures in full.
static int verify(id<MTLCommandQueue> queue, id<MTLTexture> const textures[2],
                  id<MTLBuffer> readback, uint32_t generation) {
    id<MTLCommandBuffer> cmd = [queue commandBuffer];
    id<MTLBlitCommandEncoder> blit = [cmd blitCommandEncoder];
    CHECK(blit);
    for (int i = 0; i < 2; ++i) snapshot(blit, textures[i], readback, i * CAPACITY);
    [blit endEncoding];
    [cmd commit];
    [cmd waitUntilCompleted];
    CHECK(completed(cmd));
    for (int i = 0; i < 2; ++i) {
        const uint32_t *pixels = (const uint32_t *)readback.contents + i * WIDTH * HEIGHT;
        if (!matches(pixels, generation)) {
            fprintf(stderr, "readback mismatch: generation %u path %d\n", generation, i);
            return 1;
        }
    }
    return 0;
}

static void emit(const char *name, Sample s) {
    printf(",\"%s\":{\"staged_bytes\":%zu,\"copy_calls\":%u,\"stage_ns\":%" PRIu64 ",\"submit_ns\":%" PRIu64
           ",\"gpu_ns\":%" PRIu64 ",\"wait_ns\":%" PRIu64 "}", name, s.staged.bytes, s.staged.calls,
           s.stage, s.submit, s.gpu, s.wait);
}

static int contrast(const CWBoard *b, id<MTLCommandQueue> queue, MTLTextureDescriptor *desc) {
    id<MTLDevice> device = queue.device;
    id<MTLBuffer> copy = [device newBufferWithLength:CAPACITY options:MTLResourceStorageModeShared];
    id<MTLBuffer> readback = [device newBufferWithLength:2 * CAPACITY options:MTLResourceStorageModeShared];
    id<MTLTexture> textures[] = {[device newTextureWithDescriptor:desc], [device newTextureWithDescriptor:desc]};
    CHECK(copy && readback && textures[0] && textures[1]);

    for (uint32_t g = 1; g <= PAIRS * 2; ++g) @autoreleasepool {
        Handoff grant = update(g);
        // In this contrast no writer resumes until both uploads and
        // the verification command have finished. Any failure ends the trial.
        uint64_t start, step;
        CHECK(!produce(b, grant, &start, &step));

        Sample samples[2] = {0};
        unsigned first = ((g - 1) / 2) & 1;
        for (unsigned j = 0; j < 2; ++j) {
            unsigned i = first ^ j;
            CHECK(!upload(queue, i ? copy : shared[0], textures[i], grant, &samples[i]));
        }
        CHECK(!verify(queue, textures, readback, g));
        printf("{\"generation\":%u,\"updated_bytes\":%u,\"guest_step_ns\":%" PRIu64 ",\"first\":%u",
               g, grant.w * grant.h * 4, step, first);
        emit("no_copy", samples[0]);
        emit("cpu_copy", samples[1]);
        puts("}");
    }
    return 0;
}

static int (*run)(const CWBoard *, id<MTLCommandQueue>, MTLTextureDescriptor *) = contrast;

#ifdef ENABLE_PIPELINE
typedef struct {
    uint64_t begin, step, submitted, notified, released, blocked;
    bool waited, drain;
} Flight;

typedef struct {
    Credits credits;
    dispatch_group_t fences[2];
    Flight samples[2 * PAIRS];
} Trial;

static int batch(const CWBoard *b, Trial *trial, id<MTLCommandQueue> queue,
                 id<MTLTexture> texture, id<MTLBuffer> sink, unsigned last) {
    Credits *c = &trial->credits;
    unsigned first = c->issued + 1;
    for (unsigned g = first; g <= last + depth; ++g) @autoreleasepool {
        Handoff d = slot_update(g, depth);
        dispatch_group_t fence = trial->fences[d.slot - SLOT];
        if (g >= first + depth) {
            // Retire in issue order on this thread. A fence belongs to one
            // generation until its completion handler has left the group.
            Flight *old = &trial->samples[g - depth - 1];
            old->drain = g > last;
            if (dispatch_group_wait(fence, DISPATCH_TIME_NOW)) {
                uint64_t start = now();
                dispatch_group_wait(fence, DISPATCH_TIME_FOREVER);
                old->blocked = now() - start;
                old->waited = true;
            }
            if (!old->notified || !retire(c, d.slot, g - depth)) {
                fprintf(stderr, "failed retirement: slot %u generation %u\n", d.slot, g - depth);
                return 1;
            }
            old->released = now();
        }
        if (g > last) continue;
        CHECK(reserve(c, d));
        Flight *s = &trial->samples[g - 1];
        CHECK(!produce(b, d, &s->begin, &s->step));

        id<MTLCommandBuffer> cmd = [queue commandBuffer];
        id<MTLBlitCommandEncoder> blit = [cmd blitCommandEncoder];
        CHECK(blit);
        encodeUpdate(blit, shared[d.slot - SLOT], texture, d);
        // The next command may change the same texture. Snapshot this exact
        // generation in queue order, never into a reusable upload slot.
        snapshot(blit, texture, sink, (size_t)(g - 1) * CAPACITY);
        [blit endEncoding];
        dispatch_group_enter(fence);
        [cmd addCompletedHandler:^(id<MTLCommandBuffer> done) {
            if (completed(done)) s->notified = now();
            dispatch_group_leave(fence);
        }];
        [cmd commit];
        s->submitted = now();
    }
    CHECK(c->retired == last && c->issued == last);
    return 0;
}

static int runPipeline(const CWBoard *b, id<MTLCommandQueue> queue, MTLTextureDescriptor *desc) {
    id<MTLTexture> texture = [queue.device newTextureWithDescriptor:desc];
    id<MTLBuffer> sink = [queue.device newBufferWithLength:2 * PAIRS * CAPACITY
                                                 options:MTLResourceStorageModeShared];
    CHECK(texture && sink);
    Trial trial = {.credits = {.depth = depth}};
    for (unsigned i = 0; i < depth; ++i) trial.fences[i] = dispatch_group_create();
    int status = batch(b, &trial, queue, texture, sink, 2 * WARM);
    if (!status) status = batch(b, &trial, queue, texture, sink, 2 * PAIRS);
    // Even an early failure must not let callbacks outlive the stack or mapping.
    for (unsigned i = 0; i < depth; ++i) dispatch_group_wait(trial.fences[i], DISPATCH_TIME_FOREVER);
    if (status) return status;

    const uint32_t *pixels = sink.contents;
    for (unsigned g = 1; g <= 2 * PAIRS; ++g) {
        Handoff d = slot_update(g, depth);
        Flight s = trial.samples[g - 1];
        uint64_t start = now();
        if (!matches(pixels + (g - 1) * WIDTH * HEIGHT, g)) {
            fprintf(stderr, "pipeline readback mismatch: depth %u generation %u\n", depth, g);
            return 1;
        }
        uint64_t check = now() - start;
        printf("{\"depth\":%u,\"slot\":%u,\"generation\":%u,\"updated_bytes\":%u,"
               "\"begin_ns\":%" PRIu64 ",\"guest_step_ns\":%" PRIu64 ",\"submitted_ns\":%" PRIu64
               ",\"notified_ns\":%" PRIu64 ",\"released_ns\":%" PRIu64 ",\"blocked_ns\":%" PRIu64
               ",\"waited\":%d,\"drain\":%d,\"check_ns\":%" PRIu64 "}\n",
               depth, d.slot, g, d.w * d.h * 4, s.begin, s.step, s.submitted, s.notified,
               s.released, s.blocked, s.waited, s.drain, check);
    }
    return 0;
}
#endif

static int worker(const CWBoard *b) {
    CHECK(sizeof(SurfaceMailbox) <= b->bytes && CAPACITY % b->bytes == 0 && PIXELS_IPA % b->bytes == 0);
    ((SurfaceMailbox *)b->ram)->depth = depth;
    id<MTLDevice> device = shared[0].device;
    id<MTLCommandQueue> queue = [device newCommandQueue];
    CHECK(queue);
    MTLTextureDescriptor *desc = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm
                                                                                width:WIDTH height:HEIGHT mipmapped:NO];
    desc.storageMode = MTLStorageModePrivate;
    unsigned mapped = 0;
    int status = 1;
    for (; mapped < depth; ++mapped) {
        if (hv_vm_map(shared[mapped].contents, PIXELS_IPA + mapped * CAPACITY, CAPACITY,
                      HV_MEMORY_READ | HV_MEMORY_WRITE) != HV_SUCCESS) {
            fprintf(stderr, "hv_vm_map failed for slot %u\n", mapped + SLOT);
            break;
        }
    }
    if (mapped == depth) status = run(b, queue, desc);
    while (mapped) {
        --mapped;
        if (hv_vm_unmap(PIXELS_IPA + mapped * CAPACITY, CAPACITY) != HV_SUCCESS) {
            fprintf(stderr, "hv_vm_unmap failed for slot %u\n", mapped + SLOT);
            status = 1;
        }
    }
    return status;
}

int main(int argc, char **argv) {
    @autoreleasepool {
        CHECK(argc >= 2 && !strcmp(argv[1], "--live"));
#ifdef ENABLE_PIPELINE
        if (argc != 2) {
            CHECK(argc == 4 && !strcmp(argv[2], "--pipeline"));
            CHECK(!strcmp(argv[3], "1") || !strcmp(argv[3], "2"));
            run = runPipeline;
            depth = argv[3][0] - '0';
        }
#else
        CHECK(argc == 2);
#endif
        id<MTLDevice> device = MTLCreateSystemDefaultDevice();
        CHECK(device && device.hasUnifiedMemory && CAPACITY % getpagesize() == 0);
        for (unsigned i = 0; i < depth; ++i) {
            void *mem = mmap(NULL, CAPACITY, PROT_READ | PROT_WRITE, MAP_ANON | MAP_PRIVATE, -1, 0);
            CHECK(mem != MAP_FAILED);
            shared[i] = [device newBufferWithBytesNoCopy:mem length:CAPACITY options:MTLResourceStorageModeShared
                                           deallocator:^(void *p, NSUInteger n) { munmap(p, n); }];
            CHECK(shared[i] && shared[i].contents == mem && shared[i].length == CAPACITY);
        }
        int status = cw_hvf_session(worker);
        for (unsigned i = 0; i < depth; ++i) shared[i] = nil;
        return status;
    }
}
