#ifndef G2_RENDERER_SHIM_H
#define G2_RENDERER_SHIM_H

#include <stddef.h>
#include <stdint.h>
#include "../dispatch.h"

/* Explicit host lab API. Not installed in G2Provider or exposed to a Guest. */
typedef struct G2Renderer G2Renderer;
typedef struct {
    uint32_t id, version, size, wire, xml, serialization, venus;
    uint32_t blob_zero, wait_syncs, timelines, guest_vram;
    uint32_t protocol_extensions[32];
} G2RendererCaps;
typedef struct {
    unsigned contexts, resources, maps, pins;
    uint64_t bytes, submissions, consumed_fences;
    uint64_t wake_checks, wake_timeouts, sleep_retries, sync_holds;
    uint64_t refused_slots, refused_bytes, refused_size;
} G2RendererCounts;

/* All calls except the internal fence callback require one serial owner. */
int g2_renderer_open(G2Renderer **out, uint32_t wire_version, G2RendererCaps *caps);
/* Before contexts only; the stock ICD needs two transport SHM allocations. */
int g2_renderer_set_budget(G2Renderer *renderer, uint64_t bytes);
int g2_renderer_close(G2Renderer *renderer);
G2RendererCounts g2_renderer_counts(G2Renderer *renderer);
int g2_renderer_poisoned(G2Renderer *renderer);
int g2_renderer_context_create(G2Renderer *renderer, uint32_t context, uint32_t capset);
int g2_renderer_context_destroy(G2Renderer *renderer, uint32_t context);
/* This waits for CPU consumption on ring 0, NOT for GPU completion. */
int g2_renderer_submit(G2Renderer *renderer, uint32_t context, void *stream, size_t bytes);
int g2_renderer_blob_create(G2Renderer *renderer, uint32_t context, uint32_t resource,
                            uint64_t blob, uint64_t bytes, uint32_t flags);
int g2_renderer_blob_map(G2Renderer *renderer, uint32_t resource, void **pointer,
                         uint64_t *bytes, uint32_t *cache, CWGPUHold *hold);
int g2_renderer_blob_unmap(G2Renderer *renderer, uint32_t resource);
int g2_renderer_blob_destroy(G2Renderer *renderer, uint32_t resource);
int g2_renderer_blob_references(G2Renderer *renderer, uint32_t context, uint64_t blob);
/* Duplicated native fd; caller must close it. No cross-device support implied. */
int g2_renderer_blob_export_fd(G2Renderer *renderer, uint32_t resource, uint32_t *type, int *fd);
int g2_renderer_blob_pin(G2Renderer *renderer, uint32_t resource, uint32_t context, uint64_t blob);
int g2_renderer_blob_unpin(G2Renderer *renderer, uint32_t resource);
uint32_t g2_renderer_blob_wire_id(G2Renderer *renderer, uint32_t resource);
int g2_renderer_capset_bytes(G2Renderer *renderer, uint32_t id, uint32_t version,
                             void *bytes, size_t capacity, uint32_t *size);
int g2_renderer_attach(G2Renderer *renderer, uint32_t context, uint32_t resource, int attach);
int g2_renderer_submit_ring(G2Renderer *renderer, uint32_t context, void *stream, size_t bytes, uint32_t ring);
int g2_renderer_submit_pinned(G2Renderer *renderer, uint32_t context, void *stream,
                              size_t bytes, const CWGPUHold *holds, size_t count, int *acquired);
/* Serial-owner split completion: EAGAIN retains all caller-owned page pins.
 * A token is consumed exactly once, only after the real ring-1 fence callback. */
int g2_renderer_gpu_begin(G2Renderer *renderer, uint32_t context, void *stream, size_t bytes, uint64_t *token);
int g2_renderer_gpu_poll(G2Renderer *renderer, uint32_t context, uint64_t token);
int g2_renderer_gpu_status(G2Renderer *renderer, uint32_t context, uint64_t token);

#endif
