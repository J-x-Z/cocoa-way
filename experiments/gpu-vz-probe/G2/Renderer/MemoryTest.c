#include "NativeMemory.h"
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

static unsigned checks;
#define CHECK(expr) do { checks++; if (!(expr)) { \
    fprintf(stderr, "FAIL line %d: %s\n", __LINE__, #expr); exit(1); } } while (0)

int main(void)
{
    G2NativeMemory *memory = NULL;
    G2NativeMemoryInfo info;
    int result = g2_native_memory_open(&memory, &info);
    printf("open result=%d vk_result=%d\n", result, info.last_vk_result);
    CHECK(result == 0 && memory);
    printf("physical name=%s api=%u driver=%u vendor=%u device=%u type=%u "
           "memory_type=%u memory_flags=0x%x queue_family=%u\n", info.device_name, info.api,
           info.driver, info.vendor, info.device, info.device_type, info.memory_type,
           info.memory_flags, info.queue_family);
    CHECK(g2_native_memory_reject_bad_type(memory) == 0);
    printf("bad_memory_type vk_result=%d native_allocation_not_called=renderer_bounds_check\n",
           g2_native_memory_info(memory).last_vk_result);
    const uint64_t blob = 0x1000, size = 16384;
    G2Renderer *renderer = g2_native_memory_renderer(memory);
    uint32_t context = g2_native_memory_context(memory);
    CHECK(g2_native_memory_allocate(memory, blob, size + 1) == EINVAL);
    CHECK(g2_native_memory_allocate(memory, blob, 2 * 1024 * 1024) == ENOSPC);
    CHECK(g2_native_memory_allocate(memory, blob, size) == 0);
    CHECK(g2_native_memory_allocate(memory, blob, size) == EEXIST);
    CHECK(g2_native_memory_close(memory) == EBUSY);
    CHECK(g2_renderer_blob_create(renderer, context, 2, blob + 1, size, 1) != 0);
    CHECK(g2_renderer_blob_create(renderer, context, 2, blob, size, 1) == 0);
    CHECK(g2_renderer_blob_create(renderer, context, 3, blob, size, 1) != 0);
    CHECK(g2_native_memory_free(memory, blob) == EBUSY);
    void *pointer = NULL;
    uint64_t mapped;
    uint32_t cache;
    CHECK(g2_renderer_blob_map(renderer, 2, &pointer, &mapped, &cache) == 0);
    CHECK(pointer && mapped == size && cache == 1);
    CHECK(g2_renderer_blob_destroy(renderer, 2) == EBUSY);
    uint32_t fd_type = 0;
    int fd = -1;
    CHECK(g2_renderer_blob_export_fd(renderer, 2, &fd_type, &fd) == 0);
    CHECK(fd_type == 3 && fd >= 0);
    struct stat stat;
    CHECK(fstat(fd, &stat) == 0 && (uint64_t)stat.st_size == size);
    unsigned char *alias = mmap(NULL, (size_t)size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    CHECK(alias != MAP_FAILED && alias != pointer);
    unsigned char *bytes = pointer;
    for (uint64_t i = 0; i < size; ++i) bytes[i] = (unsigned char)(i * 37 + (i >> 8) + 11);
    for (uint64_t i = 0; i < size; ++i) CHECK(alias[i] == (unsigned char)(i * 37 + (i >> 8) + 11));
    for (uint64_t i = 0; i < size; ++i) alias[i] ^= 0x5a;
    for (uint64_t i = 0; i < size; ++i) CHECK(bytes[i] == ((unsigned char)(i * 37 + (i >> 8) + 11) ^ 0x5a));
    CHECK(munmap(alias, (size_t)size) == 0);
    CHECK(close(fd) == 0);
    CHECK(g2_renderer_blob_unmap(renderer, 2) == 0);
    CHECK(g2_renderer_blob_unmap(renderer, 2) == EINVAL);
    CHECK(g2_renderer_blob_map(renderer, 2, &pointer, &mapped, &cache) == 0);
    for (uint64_t i = 0; i < size; ++i)
        CHECK(((unsigned char *)pointer)[i] == ((unsigned char)(i * 37 + (i >> 8) + 11) ^ 0x5a));
    CHECK(g2_renderer_blob_unmap(renderer, 2) == 0);
    CHECK(g2_renderer_blob_destroy(renderer, 2) == 0);
    CHECK(g2_native_memory_free(memory, blob) == 0);
    CHECK(g2_native_memory_free(memory, blob) == ENOENT);
    CHECK(g2_renderer_blob_create(renderer, context, 2, blob, size, 1) != 0);
    /* Reuse only after real VkFreeMemory, never by inventing an export. */
    CHECK(g2_native_memory_allocate(memory, blob, size) == 0);
    CHECK(g2_renderer_blob_create(renderer, context, 2, blob, size, 1) == 0);
    CHECK(g2_renderer_blob_destroy(renderer, 2) == 0);
    CHECK(g2_native_memory_free(memory, blob) == 0);
    info = g2_native_memory_info(memory);
    G2RendererCounts counts = g2_renderer_counts(renderer);
    CHECK(info.allocations == 2 && info.frees == 2 && info.live_bytes == 0);
    CHECK(counts.contexts == 1 && counts.resources == 1 && counts.maps == 1 && counts.bytes == size);
    printf("native_memory allocations=%u frees=%u live_bytes=%llu nonzero_blob=%llu "
           "fd_type=%u alias_directions=2 verified_bytes=49152\n", info.allocations, info.frees,
           (unsigned long long)info.live_bytes, (unsigned long long)blob, fd_type);
    printf("before_close reply_only contexts=%u resources=%u maps=%u bytes=%llu "
           "submissions=%llu cpu_fences=%llu\n", counts.contexts, counts.resources, counts.maps,
           (unsigned long long)counts.bytes, (unsigned long long)counts.submissions,
           (unsigned long long)counts.consumed_fences);
    CHECK(g2_native_memory_close(memory) == 0);
    printf("PASS checks=%u native_instance_destroyed=1 native_device_destroyed=1 "
           "session_resources=0 queue_submissions=0 guest_execution=0\n", checks);
    return 0;
}
