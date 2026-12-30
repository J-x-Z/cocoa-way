#import "world.h"
#import <Foundation/Foundation.h>
#include <math.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>

#if !__has_feature(objc_arc)
#error "Compile world.m with -fobjc-arc"
#endif

enum { MaxSlots = 64, VertexBytes = 20, CameraBytes = 64 };
_Static_assert(sizeof(float) == 4 && sizeof(NSUInteger) == 8, "64-bit Metal ABI");

__attribute__((visibility("hidden")))
@interface CWMetalWorld : NSObject {
@public
    id<MTLDevice> device;
    uint64_t generation;
    uint32_t slotCount, indexCount;
    _Atomic(uint64_t) busy;
    id<MTLBuffer> vertices, indices, cameras[MaxSlots];
    NSArray<id<MTLTexture>> *textures;
    id<MTLBuffer> materials;
    NSUInteger stride;
    id<MTLDepthStencilState> depth;
    id<MTLRenderPipelineState> pipeline;
}
@end
@implementation CWMetalWorld
@end

__attribute__((visibility("hidden")))
@interface CWMetalBatch : NSObject {
@public
    CWMetalWorld *world;
    CWWorldInfo info;
    CWWorldRun *original, *compact;
    id<MTLBuffer> packed;
    id<MTLIndirectCommandBuffer> indirect[MaxSlots];
    // Non-owning, deduplicated list for useResources. The world owns the textures.
    __unsafe_unretained id<MTLResource> *sampled;
    NSUInteger sampledCount;
}
@end
@implementation CWMetalBatch
- (void)dealloc {
    free(original);
    free(compact);
    free(sampled);
}
@end

static MTLPixelFormat pixelFormat(CWWorldFormat format) {
    switch (format) {
        case CW_WORLD_RGBA8: return MTLPixelFormatRGBA8Unorm;
        case CW_WORLD_BGRA8: return MTLPixelFormatBGRA8Unorm;
        default: return MTLPixelFormatInvalid;
    }
}

static bool validTexture(const CWWorldTexture *t) {
    if (!t->pixels || !t->width || !t->height || t->width > 16384 || t->height > 16384 ||
        pixelFormat(t->format) == MTLPixelFormatInvalid) return false;
    size_t row = (size_t)t->width * 4;
    return t->row_bytes >= row && t->length >= row &&
           t->height - 1 <= (t->length - row) / t->row_bytes;
}

static id<MTLTexture> uploadTexture(id<MTLDevice> device, const CWWorldTexture *t) {
    MTLTextureDescriptor *desc = [MTLTextureDescriptor
        texture2DDescriptorWithPixelFormat:pixelFormat(t->format) width:t->width
        height:t->height mipmapped:NO];
    desc.usage = MTLTextureUsageShaderRead;
    if ([device supportsFamily:MTLGPUFamilyApple7]) desc.storageMode = MTLStorageModeShared;
    if (desc.storageMode == MTLStorageModePrivate) return nil;
    id<MTLTexture> texture = [device newTextureWithDescriptor:desc];
    if (!texture) return nil;
    // Padded DX12-style rows are directly uploadable. For odd or oversized
    // pitches, pass only the active span of each row without a staging copy.
    size_t row = (size_t)t->width * 4;
    if (t->row_bytes % 4 == 0 && t->row_bytes <= 16384u * 4) {
        [texture replaceRegion:MTLRegionMake2D(0, 0, t->width, t->height) mipmapLevel:0
                     withBytes:t->pixels bytesPerRow:t->row_bytes];
    } else {
        for (uint32_t y = 0; y < t->height; ++y)
            [texture replaceRegion:MTLRegionMake2D(0, y, t->width, 1) mipmapLevel:0
                         withBytes:(const uint8_t *)t->pixels + y * t->row_bytes bytesPerRow:row];
    }
    return texture;
}

static bool makeMaterials(CWMetalWorld *w, id<MTLFunction> fragment) {
    id<MTLArgumentEncoder> writer = [fragment newArgumentEncoderWithBufferIndex:0];
    NSUInteger n = writer.encodedLength, alignment = MAX(writer.alignment, 256u);
    if (!n || (alignment & (alignment - 1)) || n > NSUIntegerMax - (alignment - 1)) return false;
    NSUInteger stride = (n + alignment - 1) & ~(alignment - 1);
    if (w->textures.count > w->device.maxBufferLength / stride) return false;
    id<MTLBuffer> materials = [w->device newBufferWithLength:stride * w->textures.count
                                                    options:MTLResourceStorageModeShared];
    if (!materials) return false;
    for (NSUInteger i = 0; i < w->textures.count; ++i) {
        [writer setArgumentBuffer:materials offset:stride * i];
        [writer setTexture:w->textures[i] atIndex:0];
    }
    w->materials = materials;
    w->stride = stride;
    return true;
}

static bool makePipeline(CWMetalWorld *w, id<MTLLibrary> library, MTLPixelFormat color) {
    MTLDepthStencilDescriptor *z = [MTLDepthStencilDescriptor new];
    z.depthCompareFunction = MTLCompareFunctionLess;
    z.depthWriteEnabled = YES;
    w->depth = [w->device newDepthStencilStateWithDescriptor:z];
    MTLRenderPipelineDescriptor *p = [MTLRenderPipelineDescriptor new];
    p.vertexFunction = [library newFunctionWithName:@"cw_world_vertex"];
    if (!w->depth || !p.vertexFunction) return false;
    p.colorAttachments[0].pixelFormat = color;
    p.depthAttachmentPixelFormat = MTLPixelFormatDepth32Float;
    if ([w->device supportsFamily:MTLGPUFamilyApple7]) {
        p.fragmentFunction = [library newFunctionWithName:@"cw_world_fragment"];
        if (p.fragmentFunction) {
            p.supportIndirectCommandBuffers = YES;
            id<MTLRenderPipelineState> pipeline =
                [w->device newRenderPipelineStateWithDescriptor:p error:NULL];
            if (pipeline && makeMaterials(w, p.fragmentFunction)) {
                w->pipeline = pipeline;
                return true;
            }
        }
    }
    p.supportIndirectCommandBuffers = NO;
    p.fragmentFunction = [library newFunctionWithName:@"cw_world_texture"];
    if (!p.fragmentFunction) return false;
    w->pipeline = [w->device newRenderPipelineStateWithDescriptor:p error:NULL];
    return w->pipeline != nil;
}

CWWorldStatus cw_world_create(CWWorldDevice device, CWWorldLibrary library,
                              const CWWorldScene *s, CWWorld **out) {
    if (!out) return CW_WORLD_INVALID;
    *out = NULL;
    if (!device || library.device != device || !s || !s->generation ||
        !s->vertices || !s->indices || !s->textures || !s->vertex_count ||
        !s->index_count || s->index_count % 3 || !s->texture_count ||
        !s->slot_count || s->slot_count > MaxSlots ||
        pixelFormat(s->color_format) == MTLPixelFormatInvalid ||
        s->vertex_count > device.maxBufferLength / VertexBytes ||
        s->index_count > device.maxBufferLength / sizeof(uint32_t)) return CW_WORLD_INVALID;
    for (size_t i = 0; i < s->vertex_count; ++i) {
        float fields[5];
        memcpy(fields, (const uint8_t *)s->vertices + i * VertexBytes, sizeof(fields));
        for (unsigned j = 0; j < 5; ++j)
            if (!isfinite(fields[j])) return CW_WORLD_INVALID;
    }
    for (uint32_t i = 0; i < s->index_count; ++i)
        if (s->indices[i] >= s->vertex_count) return CW_WORLD_INVALID;
    for (uint32_t i = 0; i < s->texture_count; ++i)
        if (!validTexture(&s->textures[i])) return CW_WORLD_INVALID;

    @autoreleasepool {
        CWMetalWorld *w = [CWMetalWorld new];
        if (!w) return CW_WORLD_RESOURCE;
        w->device = device;
        w->generation = s->generation;
        w->slotCount = s->slot_count;
        w->indexCount = s->index_count;
        atomic_init(&w->busy, 0);
        w->vertices = [device newBufferWithBytes:s->vertices length:(size_t)s->vertex_count * VertexBytes
                                         options:MTLResourceStorageModeShared];
        w->indices = [device newBufferWithBytes:s->indices length:(size_t)s->index_count * sizeof(uint32_t)
                                        options:MTLResourceStorageModeShared];
        if (!w->vertices || !w->indices) return CW_WORLD_RESOURCE;
        for (uint32_t i = 0; i < w->slotCount; ++i) {
            w->cameras[i] = [device newBufferWithLength:CameraBytes options:MTLResourceStorageModeShared];
            if (!w->cameras[i]) return CW_WORLD_RESOURCE;
        }
        NSMutableArray *textures = [[NSMutableArray alloc] initWithCapacity:s->texture_count];
        if (!textures) return CW_WORLD_RESOURCE;
        for (uint32_t i = 0; i < s->texture_count; ++i) {
            id<MTLTexture> texture = uploadTexture(device, &s->textures[i]);
            if (!texture) return CW_WORLD_RESOURCE;
            [textures addObject:texture];
        }
        w->textures = textures;
        if (!makePipeline(w, library, pixelFormat(s->color_format))) return CW_WORLD_PIPELINE;
        *out = (__bridge_retained void *)w;
        return CW_WORLD_OK;
    }
}

void cw_world_release(CWWorld *world) {
    (void)(__bridge_transfer CWMetalWorld *)(void *)world;
}

void cw_world_batch_release(CWWorldBatch *batch) {
    (void)(__bridge_transfer CWMetalBatch *)(void *)batch;
}


static bool collectTextures(CWMetalBatch *b) {
    NSUInteger n = b->world->textures.count;
    b->sampled = (__unsafe_unretained id<MTLResource> *)
        calloc(MIN(n, b->info.compact_draws), sizeof(*b->sampled));
    if (!b->sampled) return false;
    uint8_t *seen = calloc(n, 1);
    if (!seen) return false;
    for (uint32_t i = 0; i < b->info.original_draws; ++i) {
        uint32_t m = b->original[i].material;
        if (!seen[m]) {
            seen[m] = 1;
            b->sampled[b->sampledCount++] = b->world->textures[m];
        }
    }
    free(seen);
    return true;
}

// A material group can span several *disjoint* original slices. Never
// upload the gap, and never gather into a second intermediate buffer.
static bool packRuns(CWMetalBatch *b, const uint32_t *offsets) {
    CWMetalWorld *w = b->world;
    id<MTLBuffer> ib = [w->device newBufferWithLength:b->info.visible_indices * sizeof(uint32_t)
                                              options:MTLResourceStorageModeShared];
    if (!ib) return false;
    const uint32_t *src = w->indices.contents;
    uint32_t *dst = ib.contents;
    for (uint32_t i = 0; i < b->info.original_draws; ++i) {
        CWWorldRun r = b->original[i];
        memcpy(dst + offsets[i], src + r.first, r.count * sizeof(*dst));
    }
    b->packed = ib;
    return true;
}

static id<MTLIndirectCommandBuffer> recordSlot(CWMetalBatch *b, uint32_t slot,
                                              MTLIndirectCommandBufferDescriptor *desc) {
    CWMetalWorld *w = b->world;
    id<MTLIndirectCommandBuffer> icb =
        [w->device newIndirectCommandBufferWithDescriptor:desc maxCommandCount:b->info.compact_draws
                                                  options:MTLResourceStorageModeShared];
    if (!icb) return nil;
    for (uint32_t i = 0; i < b->info.compact_draws; ++i) {
        CWWorldRun r = b->compact[i];
        id<MTLIndirectRenderCommand> cmd = [icb indirectRenderCommandAtIndex:i];
        if (!cmd) return nil;
        [cmd setVertexBuffer:w->vertices offset:0 atIndex:0];
        [cmd setVertexBuffer:w->cameras[slot] offset:0 atIndex:1];
        [cmd setFragmentBuffer:w->materials offset:w->stride * r.material atIndex:0];
        [cmd drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:r.count
                        indexType:MTLIndexTypeUInt32 indexBuffer:b->packed
                indexBufferOffset:r.first * sizeof(uint32_t)
                    instanceCount:1 baseVertex:0 baseInstance:0];
    }
    return icb;
}

static bool recordSlots(CWMetalBatch *b) {
    CWMetalWorld *w = b->world;
    // Bound optional pre-recording across all slots. Larger plans stay direct.
    if (!w->materials || b->info.compact_draws > 16384u / w->slotCount) return false;
    MTLIndirectCommandBufferDescriptor *desc = [MTLIndirectCommandBufferDescriptor new];
    if (!desc) return false;
    desc.commandTypes = MTLIndirectCommandTypeDrawIndexed;
    desc.inheritPipelineState = YES;
    desc.inheritBuffers = NO;
    desc.maxVertexBufferBindCount = 2;
    desc.maxFragmentBufferBindCount = 1;
    for (uint32_t slot = 0; slot < w->slotCount; ++slot) {
        b->indirect[slot] = recordSlot(b, slot, desc);
        if (!b->indirect[slot]) {
            for (uint32_t i = 0; i < slot; ++i) b->indirect[i] = nil;
            return false;
        }
    }
    return true;
}

CWWorldStatus cw_world_prepare(CWWorld *world, const CWWorldRun *runs,
                               uint32_t run_count, CWWorldPath maximum,
                               CWWorldBatch **out, CWWorldInfo *info) {
    if (!out) return CW_WORLD_INVALID;
    *out = NULL;
    if (info) *info = (CWWorldInfo){0};
    CWMetalWorld *w = (__bridge CWMetalWorld *)(void *)world;
    if (!w || (unsigned)maximum > CW_WORLD_ICB || !runs || !run_count ||
        run_count > w->indexCount / 3)
        return CW_WORLD_INVALID;
    @autoreleasepool {
        CWMetalBatch *b = [CWMetalBatch new];
        if (!b) return CW_WORLD_RESOURCE;
        b->world = w;
        size_t bytes = sizeof(*runs) * run_count;
        b->original = malloc(bytes);
        if (!b->original) return CW_WORLD_RESOURCE;
        memcpy(b->original, runs, bytes);
        uint32_t *offsets = NULL;
        if (maximum >= CW_WORLD_COMPACT) {
            b->compact = malloc(bytes);
            if (b->compact) offsets = malloc((run_count + 1) * sizeof(*offsets));
        }
        b->info.original_draws = run_count;
        b->info.compact_draws = cw_plan_index_runs(b->original, run_count, w->indexCount,
            (uint32_t)w->textures.count, offsets, offsets ? b->compact : NULL, &b->info.visible_indices);
        bool valid = b->info.compact_draws != 0;
        if (valid && offsets && packRuns(b, offsets))
            b->info.available = CW_WORLD_COMPACT;
        free(offsets);
        if (!valid) return CW_WORLD_INVALID;
        if (b->info.available == CW_WORLD_ORIGINAL) {
            free(b->compact);
            b->compact = NULL;
        }
        if (w->materials && !collectTextures(b)) return CW_WORLD_RESOURCE;
        if (b->info.available == CW_WORLD_COMPACT &&
            maximum == CW_WORLD_ICB && recordSlots(b)) b->info.available = CW_WORLD_ICB;
        if (info) *info = b->info;
        *out = (__bridge_retained void *)b;
        return CW_WORLD_OK;
    }
}

static void drawDirect(CWMetalBatch *b, uint32_t slot, bool compact, CWWorldEncoder encoder) {
    CWMetalWorld *w = b->world;
    const CWWorldRun *runs = compact ? b->compact : b->original;
    const uint32_t n = compact ? b->info.compact_draws : b->info.original_draws;
    id<MTLBuffer> ib = compact ? b->packed : w->indices;
    [encoder setVertexBuffer:w->vertices offset:0 atIndex:0];
    [encoder setVertexBuffer:w->cameras[slot] offset:0 atIndex:1];
    for (uint32_t i = 0; i < n; ++i) {
        CWWorldRun r = runs[i];
        if (!i || r.material != runs[i - 1].material) {
            if (!w->materials)
                [encoder setFragmentTexture:w->textures[r.material] atIndex:0];
            else if (!i)
                [encoder setFragmentBuffer:w->materials offset:w->stride * r.material atIndex:0];
            else
                [encoder setFragmentBufferOffset:w->stride * r.material atIndex:0];
        }
        [encoder drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:r.count
                             indexType:MTLIndexTypeUInt32 indexBuffer:ib
                     indexBufferOffset:r.first * sizeof(uint32_t)];
    }
}

static void drawIndirect(CWMetalBatch *b, uint32_t slot, CWWorldEncoder encoder) {
    CWMetalWorld *w = b->world;
    // These buffers are referenced by commands inside the ICB, not bound on
    // the parent encoder. Textures inside the material table need residency too.
    __unsafe_unretained id<MTLResource> geometry[] = {w->vertices, b->packed, w->cameras[slot]};
    [encoder useResources:geometry count:3 usage:MTLResourceUsageRead stages:MTLRenderStageVertex];
    [encoder useResource:w->materials usage:MTLResourceUsageRead stages:MTLRenderStageFragment];
    [encoder executeCommandsInBuffer:b->indirect[slot] withRange:NSMakeRange(0, b->info.compact_draws)];
}

CWWorldStatus cw_world_encode(CWWorldBatch *batch, uint64_t generation, uint32_t slot,
                              CWWorldPath requested, const void *camera64,
                              CWWorldCommands commands, CWWorldEncoder encoder,
                              CWWorldPath *actual, CWWorldCompletion completion, void *context) {
    CWMetalBatch *b = (__bridge CWMetalBatch *)(void *)batch;
    if (!b || !camera64 || (unsigned)requested > CW_WORLD_ICB) return CW_WORLD_INVALID;
    CWMetalWorld *w = b->world;
    if (generation != w->generation) return CW_WORLD_STALE;
    if (slot >= w->slotCount || commands.device != w->device || encoder.device != w->device ||
        commands.status >= MTLCommandBufferStatusCommitted) return CW_WORLD_INVALID;
    float camera[16];
    memcpy(camera, camera64, sizeof(camera));
    for (unsigned i = 0; i < 16; ++i)
        if (!isfinite(camera[i])) return CW_WORLD_INVALID;

    const CWWorldPath path = MIN(requested, b->info.available);
    const uint64_t bit = UINT64_C(1) << slot;
    if (atomic_fetch_or_explicit(&w->busy, bit, memory_order_acquire) & bit) return CW_WORLD_BUSY;
    memcpy(w->cameras[slot].contents, camera, sizeof(camera));
    // Capture the batch, not just the world. This also covers command buffers
    // created with unretained references. No resource holds a reference to CB.
    [commands addCompletedHandler:^(id<MTLCommandBuffer> finished) {
        CWWorldStatus result = finished.status == MTLCommandBufferStatusCompleted
                             ? CW_WORLD_OK : CW_WORLD_GPU_ERROR;
        atomic_fetch_and_explicit(&b->world->busy, ~bit, memory_order_release);
        if (completion) completion(context, slot, result);
    }];

    [encoder setRenderPipelineState:w->pipeline];
    [encoder setDepthStencilState:w->depth];
    [encoder setDepthBias:0 slopeScale:0 clamp:0];
    [encoder setDepthClipMode:MTLDepthClipModeClip];
    [encoder setCullMode:MTLCullModeNone];
    [encoder setTriangleFillMode:MTLTriangleFillModeFill];
    if (w->materials)
        [encoder useResources:b->sampled count:b->sampledCount
                        usage:MTLResourceUsageRead stages:MTLRenderStageFragment];
    if (path == CW_WORLD_ICB) drawIndirect(b, slot, encoder);
    else drawDirect(b, slot, path == CW_WORLD_COMPACT, encoder);
    if (actual) *actual = path;
    return CW_WORLD_OK;
}
