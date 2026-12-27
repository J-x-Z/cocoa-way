#include "NativeMemory.h"
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <vn_protocol_driver_defines.h>

static unsigned checks;
static void require(int good, const char *label)
{
    if (!good) { fprintf(stderr, "RESET_NATIVE_FAIL %s\n", label); exit(1); }
    checks++;
}
int main(void)
{
    setvbuf(stdout, NULL, _IONBF, 0);
    G2NativeMemory *m = NULL;
    G2NativeMemoryInfo info;
    int status = g2_native_memory_open_gated(&m, &info);
    printf("RESET_NATIVE_OPEN status=%d vk=%d device=%s\n", status, info.last_vk_result, info.device_name);
    require(status == 0, "actual timeline feature/device/semaphore");
    G2Renderer *r = g2_native_memory_renderer(m);
    require(g2_native_memory_allocate(m, 0x1000, 16384) == 0, "real bounded allocation");
    require(g2_renderer_blob_create(r, 1, 2, 0x1000, 16384, 1) == 0, "real nonzero blob");
    void *pointer = NULL;
    uint64_t bytes = 0;
    uint32_t cache = 0;
    require(g2_renderer_blob_map(r, 2, &pointer, &bytes, &cache) == 0, "actual mapping");
    require(g2_native_fill_prepare(m, 0x1000, 2, 8192) == 0, "prepare GPU fill");
    require(g2_native_fill_submit(m, 0x6c37a195) == 0, "real waiting queue submit");
    /* A standard reply seek has no GPU work of its own. The new ring-1 fence
     * covers the real queue submission above, which is still semaphore-gated. */
    uint32_t stream[4] = {VK_COMMAND_TYPE_vkSeekReplyCommandStreamMESA_EXT, 0, 0, 0};
    uint64_t token = 0;
    require(g2_renderer_gpu_begin(r, 1, stream, sizeof(stream), &token) == 0 && token != 0, "split ring-1 begin");
    for (unsigned i = 0; i < 3; ++i) require(g2_renderer_gpu_poll(r, 1, token) == EAGAIN, "real unsignaled fence, not zero-poll fixture");
    require(g2_native_fill_release_probe(m) == 0 && g2_renderer_counts(r).pins == 1, "actual pinned cleanup rejection");
    require(g2_native_signal_gate(r, 1) == 0, "standard timeline signal");
    status = EAGAIN;
    for (unsigned i = 0; i < 2000 && status == EAGAIN; ++i) {
        status = g2_renderer_gpu_poll(r, 1, token);
        if (status == EAGAIN) { const struct timespec pause = {.tv_nsec = 1000000}; nanosleep(&pause, NULL); }
    }
    require(status == 0, "actual native ring-1 completion");
    require(g2_renderer_gpu_poll(r, 1, token) == ENOENT, "token settles exactly once");
    const uint64_t previous = token;
    require(g2_renderer_gpu_begin(r, 1, NULL, 0, &token) == 0 && token > previous,
            "empty stream schedules its own GPU fence");
    require(g2_renderer_gpu_poll(r, 1, previous) == ENOENT, "no reuse of last fence completion");
    for (unsigned i = 0; i < 2000; ++i) {
        status = g2_renderer_gpu_poll(r, 1, token);
        if (status != EAGAIN) break;
        const struct timespec pause = {.tv_nsec = 1000000}; nanosleep(&pause, NULL);
    }
    require(status == 0, "fence-only submission retires on real GPU");
    require(g2_native_fill_wait(m, 3000) == 0, "independent actual VkFence");
    const unsigned char pattern[4] = {0x95, 0xa1, 0x37, 0x6c};
    for (unsigned i = 0; i < 8192; ++i) require(((unsigned char *)pointer)[i] == pattern[i % 4], "GPU byte readback");
    require(g2_native_fill_cleanup(m) == 0, "GPU objects/pins after completion");
    require(g2_renderer_blob_unmap(r, 2) == 0 && g2_renderer_blob_destroy(r, 2) == 0, "unmap and unref");
    require(g2_native_memory_free(m, 0x1000) == 0 && g2_native_memory_close(m) == 0, "native zero cleanup");
    printf("RESET_NATIVE_PASS checks=%u real_not_ready=3 actual_fences=3 allocations=1 frees=1 vz_reset=false\n", checks);
    return 0;
}
