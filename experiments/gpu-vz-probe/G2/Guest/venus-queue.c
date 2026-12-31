#include "NativeMemory.h"
#include <errno.h>
#include <stdio.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static G2NativeMemory *memory;
static unsigned checks;
static void require(int valid, const char *operation)
{
    checks++;
    if (valid) return;
    G2NativeFillInfo fill = g2_native_fill_info(memory);
    fprintf(stderr, "G2_VENUS_GUEST_FAIL operation=%s vk=%d submitted=%u fence=%u retained=%u debt=%u\n",
            operation, fill.last_vk_result, fill.submissions, fill.fence_complete, fill.retained, fill.cleanup_debt);
    fflush(stderr);
    /* Do not explicitly release a GEM mapping before observed GPU completion.
     * The owned Guest/Host deadlines, not a user GPU reset, end a hung test. */
    if (fill.retained) sleep(180);
    exit(1);
}
int main(int argc, char **argv)
{
    const bool gated = argc == 2 && !strcmp(argv[1], "--gated");
    if (argc > 1 && !gated) return 2;
    setvbuf(stdout, NULL, _IONBF, 0);
    G2NativeMemoryInfo info;
    int status = gated ? g2_native_memory_open_gated(&memory, &info) : g2_native_memory_open(&memory, &info);
    printf("G2_VENUS_GUEST_OPEN status=%d device=%s api=%u driver=%u\n", status, info.device_name, info.api, info.driver);
    require(status == 0, "real_context_init_instance_device");
    G2Renderer *r = g2_native_memory_renderer(memory);
    require(g2_native_memory_allocate(memory, 0x1000, 16384) == 0, "standard_vkAllocateMemory");
    require(g2_renderer_blob_create(r, 1, 2, 0x1000, 16384, 1) == 0, "standard_nonzero_blob");
    void *pointer = NULL;
    uint64_t size = 0;
    uint32_t cache = 0;
    require(g2_renderer_blob_map(r, 2, &pointer, &size, &cache) == 0 && size == 16384, "real_GEM_host_visible_mmap");
    memset(pointer, 0xa5, size);
    require(g2_native_fill_prepare(memory, 0x1000, 2, 8192) == 0, "standard_buffer_requirements_bind");
    if (gated) {
        FILE *ready = fopen("/run/g2-venus/gate-ready", "wx");
        require(ready != NULL && fclose(ready) == 0, "owned_gate_ready");
        puts("G2_VENUS_GATE_PREPARED timeline_initial=0 wait=1");
    }
    require(g2_native_fill_submit(memory, 0x6c37a195) == 0, "standard_queue_submit_ring1");
    require(g2_native_fill_wait(memory, 0) == ETIMEDOUT, "unobserved_completion_retains");
    require(g2_native_fill_release_probe(memory) == 0, "mapped_GEM_cannot_retire_early");
    require(g2_native_fill_wait(memory, 3000) == 0, "actual_native_fence");
    const unsigned char pattern[4] = {0x95, 0xa1, 0x37, 0x6c};
    const unsigned char *bytes = pointer;
    for (size_t i = 0; i < size; ++i) require(bytes[i] == (i < 8192 ? pattern[i % 4] : 0xa5), "native_GPU_byte_readback");
    G2NativeFillInfo fill = g2_native_fill_info(memory);
    printf("G2_VENUS_GUEST_GPU_PASS submissions=%u fence=%u bytes=%llu filled=8192 native_resource=%u drm_cache_enum_unknown=%u\n",
        fill.submissions, fill.fence_complete, (unsigned long long)size, g2_renderer_blob_wire_id(r, 2), cache);
    require(g2_native_fill_cleanup(memory) == 0, "GPU_objects_after_fence");
    require(g2_renderer_blob_unmap(r, 2) == 0, "GEM_munmap");
    require(g2_renderer_blob_destroy(r, 2) == 0, "GEM_close");
    require(g2_native_memory_free(memory, 0x1000) == 0, "standard_vkFreeMemory");
    info = g2_native_memory_info(memory);
    require(info.allocations == 1 && info.frees == 1 && !info.live_bytes, "native_memory_drained");
    require(g2_native_memory_close(memory) == 0, "standard_device_instance_and_DRM_file_close");
    memory = NULL;
    printf("G2_VENUS_GUEST_PASS checks=%u allocations=1 frees=1 standard_id16=true private_id62=false\n", checks);
    return 0;
}
