#ifndef CW_METAL_WORLD_H
#define CW_METAL_WORLD_H

#include <stddef.h>
#include <stdint.h>
#include "../core/world_plan.h"

#ifdef __OBJC__
#import <Metal/Metal.h>
typedef id<MTLDevice> CWWorldDevice;
typedef id<MTLLibrary> CWWorldLibrary;
typedef id<MTLCommandBuffer> CWWorldCommands;
typedef id<MTLRenderCommandEncoder> CWWorldEncoder;
#else
/* Borrowed Metal objects, not retained by the caller on behalf of this API. */
typedef void *CWWorldDevice, *CWWorldLibrary, *CWWorldCommands, *CWWorldEncoder;
#endif

#ifdef __cplusplus
extern "C" {
#endif

typedef struct CWWorld CWWorld;
typedef struct CWWorldBatch CWWorldBatch;

typedef enum { CW_WORLD_RGBA8 = 1, CW_WORLD_BGRA8 = 2 } CWWorldFormat;
typedef enum {
    CW_WORLD_ORIGINAL = 0, CW_WORLD_COMPACT = 1, CW_WORLD_ICB = 2
} CWWorldPath;
typedef enum {
    CW_WORLD_OK = 0, CW_WORLD_INVALID, CW_WORLD_RESOURCE, CW_WORLD_PIPELINE,
    CW_WORLD_BUSY, CW_WORLD_STALE, CW_WORLD_GPU_ERROR
} CWWorldStatus;

/* Linear UNORM, top row first, 1..16384 per axis. row_bytes >= 4*width;
 * length covers at least the last active byte, not necessarily final padding. */
typedef struct {
    const void *pixels;
    size_t length, row_bytes;
    uint32_t width, height;
    CWWorldFormat format;
} CWWorldTexture;

typedef struct {
    uint64_t generation;          /* Nonzero; change for any new resource namespace. */
    const void *vertices;         /* vertex_count packed float32 xyzuv records (20 B). */
    const uint32_t *indices;
    const CWWorldTexture *textures;
    uint32_t vertex_count, index_count, texture_count;
    uint32_t slot_count;          /* 1..64; shared by all batches of this world. */
    CWWorldFormat color_format;   /* Attachment 0, single sample, plus Depth32Float. */
} CWWorldScene;

/* Original IB elements, not byte offsets. Ordered disjoint triangle lists;
 * one instance, zero base vertex and base instance. Gaps are invisible. */
typedef CWIndexRun CWWorldRun;
typedef struct {
    CWWorldPath available;        /* Highest prepared path; lower paths remain valid. */
    uint32_t original_draws, compact_draws, visible_indices;
} CWWorldInfo;

/* All source arrays are immutable and borrowed only for the call. Use the
 * library built from world.metal. One world per device/generation, one batch
 * per view. Outputs are owned (+1); a batch retains its world. No submission.
 * prepare takes ORIGINAL ranges and merges consecutive equal materials only
 * after removing gaps. compact_draws is the planned count even on fallback.
 * ICB is optional (Apple7+, at most 16384 commands across this batch's slots).
 * Preparation may downgrade ICB -> compact -> original; check available. */
CWWorldStatus cw_world_create(CWWorldDevice device, CWWorldLibrary library,
                              const CWWorldScene *scene, CWWorld **out);
CWWorldStatus cw_world_prepare(CWWorld *world, const CWWorldRun *runs,
                               uint32_t run_count, CWWorldPath maximum,
                               CWWorldBatch **out, CWWorldInfo *info);
void cw_world_release(CWWorld *world);
void cw_world_batch_release(CWWorldBatch *batch);

typedef void (*CWWorldCompletion)(void *context, uint32_t slot, CWWorldStatus result);

/* Caller owns an open encoder on commands, viewport/scissor, attachments,
 * clears (opaque black, depth 1), endEncoding, commit and presentation.
 * Pass a 64-byte camera (four float4 rows: right, up, depth, forward).
 * Rebind render state after this pass. Caller exclusively assigns a free slot.
 *
 * OK records min(requested, available) in *actual, retains its resources and
 * requires caller to commit. Slot is reusable just before completion runs on
 * Metal's completion thread (OK or GPU_ERROR), NOT at scheduled/present time.
 * Keep context live until then. Non-OK records nothing and has no callback.
 * No fallback on invalid/stale input, in-flight slot or GPU execution errors.
 * info, actual and completion may be NULL. Never race release with an API call. */
CWWorldStatus cw_world_encode(CWWorldBatch *batch, uint64_t generation, uint32_t slot,
                              CWWorldPath requested, const void *camera64,
                              CWWorldCommands commands, CWWorldEncoder encoder,
                              CWWorldPath *actual, CWWorldCompletion completion, void *context);

#ifdef __cplusplus
}
#endif
#endif
