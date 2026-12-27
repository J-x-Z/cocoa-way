#ifndef G2_NATIVE_MEMORY_H
#define G2_NATIVE_MEMORY_H

#include "Shim.h"

typedef struct G2SlotVK G2SlotVK;
G2SlotVK *g2_slot_vk_open(void *pages, size_t size);
int g2_slot_vk_run(G2SlotVK *slot);
void g2_slot_vk_close(G2SlotVK *slot);

typedef struct G2NativeMemory G2NativeMemory;
typedef struct {
    char device_name[256];
    uint32_t api, driver, vendor, device, device_type;
    uint32_t memory_type, memory_flags, queue_family;
    uint32_t allocations, frees;
    uint64_t live_bytes;
    int32_t last_vk_result;
} G2NativeMemoryInfo;

/* Real standard Venus producer. Queue work is explicit and default-off. */
int g2_native_memory_open(G2NativeMemory **out, G2NativeMemoryInfo *info);
int g2_native_memory_open_gated(G2NativeMemory **out, G2NativeMemoryInfo *info);
/* Owned reset-lab drain only: standard Vulkan signal, no Guest wire opcode. */
int g2_native_signal_gate(G2Renderer *renderer, uint32_t context);
int g2_native_memory_close(G2NativeMemory *memory);
G2Renderer *g2_native_memory_renderer(G2NativeMemory *memory);
uint32_t g2_native_memory_context(G2NativeMemory *memory);
G2NativeMemoryInfo g2_native_memory_info(G2NativeMemory *memory);
int g2_native_memory_allocate(G2NativeMemory *memory, uint64_t blob, uint64_t size);
int g2_native_memory_free(G2NativeMemory *memory, uint64_t blob);
/* Safe renderer-side rejection, checked before any native invalid allocation. */
int g2_native_memory_reject_bad_type(G2NativeMemory *memory);

typedef struct {
    uint64_t requirement_size, requirement_alignment;
    uint32_t memory_bits, external_features, compatible_handles;
    uint32_t submissions, fence_complete, retained, cleanup_debt;
    uint32_t stage, live_objects;
    int32_t last_vk_result;
} G2NativeFillInfo;
int g2_native_fill_prepare(G2NativeMemory *memory, uint64_t blob, uint32_t resource, uint64_t bytes);
int g2_native_fill_submit(G2NativeMemory *memory, uint32_t pattern);
int g2_native_fill_wait(G2NativeMemory *memory, uint32_t milliseconds);
int g2_native_fill_cleanup(G2NativeMemory *memory);
G2NativeFillInfo g2_native_fill_info(G2NativeMemory *memory);
/* Directed zero-poll deadline: no GPU reset, no assumed completion. */
int g2_native_fill_release_probe(G2NativeMemory *memory);

#endif
