#include "Shim.h"

#include <errno.h>
#include <libproc.h>
#include <mach-o/dyld.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <vn_protocol_driver_defines.h>

static unsigned checks;
#define CHECK(expr) do { checks++; if (!(expr)) { \
    fprintf(stderr, "FAIL line %d: %s\n", __LINE__, #expr); exit(1); } } while (0)

/* Independent bounded producer for three standard Venus wire-format-1 commands.
 * Command IDs come from the pinned protocol generator, not private ID62. */
struct stream { unsigned char bytes[128]; size_t used; };
static void u32(struct stream *s, uint32_t value)
{
    CHECK(s->used <= sizeof(s->bytes) - 4);
    for (unsigned i = 0; i < 4; ++i) s->bytes[s->used++] = (unsigned char)(value >> (i * 8));
}
static void u64(struct stream *s, uint64_t value)
{
    u32(s, (uint32_t)value); u32(s, (uint32_t)(value >> 32));
}
static void command(struct stream *s, VkCommandTypeEXT type, uint32_t flags)
{
    u32(s, (uint32_t)type); u32(s, flags);
}
static uint32_t read32(const unsigned char *bytes)
{
    uint32_t value = 0;
    for (unsigned i = 0; i < 4; ++i) value |= (uint32_t)bytes[i] << (i * 8);
    return value;
}
static unsigned fd_count(void)
{
    int bytes = proc_pidinfo(getpid(), PROC_PIDLISTFDS, 0, NULL, 0);
    CHECK(bytes > 0);
    struct proc_fdinfo *fds = malloc((size_t)bytes + 1024);
    CHECK(fds != NULL);
    int result = proc_pidinfo(getpid(), PROC_PIDLISTFDS, 0, fds, bytes + 1024);
    CHECK(result >= 0);
    free(fds);
    return (unsigned)result / sizeof(struct proc_fdinfo);
}
static unsigned thread_count(void)
{
    struct proc_taskinfo info;
    CHECK(proc_pidinfo(getpid(), PROC_PIDTASKINFO, 0, &info, sizeof(info)) == sizeof(info));
    return (unsigned)info.pti_threadnum;
}

int main(void)
{
    const unsigned initial_fds = fd_count(), initial_threads = thread_count();
    G2Renderer *r = NULL;
    G2RendererCaps caps;
    CHECK(g2_renderer_open(&r, 2, &caps) == ENOTSUP && !r);
    CHECK(g2_renderer_open(&r, 1, &caps) == 0 && r);
    printf("capset id=%u version=%u bytes=%u wire=%u xml=%u serialization=%u venus=%u "
           "blob_zero=%u wait_syncs=%u timelines=%u guest_vram=%u\n",
           caps.id, caps.version, caps.size, caps.wire, caps.xml, caps.serialization,
           caps.venus, caps.blob_zero, caps.wait_syncs, caps.timelines, caps.guest_vram);
    printf("protocol_extension_mask=");
    for (unsigned i = 0; i < 32; ++i) printf("%08x", caps.protocol_extensions[i]);
    putchar('\n');
    CHECK(caps.id == 4 && caps.wire == 1 && caps.blob_zero == 1);
    G2Renderer *second = NULL;
    G2RendererCaps other;
    CHECK(g2_renderer_open(&second, 1, &other) == EBUSY && !second);
    CHECK(g2_renderer_context_create(r, 0, 4) == EINVAL);
    CHECK(g2_renderer_context_create(r, 1, 1) == ENOTSUP);
    CHECK(g2_renderer_context_create(r, 1, 4) == 0);
    CHECK(g2_renderer_context_create(r, 1, 4) == EEXIST);
    CHECK(g2_renderer_context_create(r, 2, 4) == 0);
    CHECK(g2_renderer_context_destroy(r, 2) == 0);
    CHECK(g2_renderer_context_destroy(r, 2) == ENOENT);
    CHECK(g2_renderer_close(r) == EBUSY);
    uint64_t size = (uint64_t)getpagesize();
    CHECK(size == 16384);
    CHECK(g2_renderer_blob_create(r, 99, 1, 0, size, 1) == ENOENT);
    CHECK(g2_renderer_blob_create(r, 1, 1, 0, size + 1, 1) == EINVAL);
    CHECK(g2_renderer_blob_create(r, 1, 1, 0, size, 3) == ENOTSUP);
    CHECK(g2_renderer_blob_create(r, 1, 1, 0, 2 * 1024 * 1024, 1) == ENOSPC);
    CHECK(g2_renderer_blob_create(r, 1, 1, 0, size, 1) == 0);
    CHECK(g2_renderer_blob_create(r, 1, 1, 0, size, 1) == EEXIST);
    CHECK(g2_renderer_blob_create(r, 1, 2, 0xbad, size, 1) != 0);
    CHECK(g2_renderer_counts(r).resources == 1 && g2_renderer_counts(r).bytes == size);
    CHECK(g2_renderer_context_destroy(r, 1) == EBUSY);
    void *pointer = NULL;
    uint64_t mapped = 0;
    uint32_t cache = 0;
    CHECK(g2_renderer_blob_map(r, 1, &pointer, &mapped, &cache) == 0);
    CHECK(pointer && mapped == size && cache == 1);
    unsigned char *reply = pointer;
    memset(reply, 0xa5, (size_t)size);
    CHECK(g2_renderer_blob_destroy(r, 1) == EBUSY);
    void *duplicate = NULL;
    CHECK(g2_renderer_blob_map(r, 1, &duplicate, &mapped, &cache) == EBUSY && !duplicate);
    CHECK(g2_renderer_submit(r, 99, reply, 4) == ENOENT);
    CHECK(g2_renderer_submit(r, 1, reply, 3) == EINVAL);

    struct stream select = {0};
    command(&select, VK_COMMAND_TYPE_vkSetReplyCommandStreamMESA_EXT, 0);
    u64(&select, 1);                  /* non-null stream description */
    u32(&select, 1);                  /* renderer resource ID */
    u64(&select, 0); u64(&select, size);
    CHECK(select.used == 36);
    CHECK(g2_renderer_submit(r, 1, select.bytes, select.used) == 0);
    struct stream query = {0};
    command(&query, VK_COMMAND_TYPE_vkSeekReplyCommandStreamMESA_EXT, 0);
    u64(&query, 64);
    command(&query, VK_COMMAND_TYPE_vkEnumerateInstanceVersion_EXT, VK_COMMAND_GENERATE_REPLY_BIT_EXT);
    u64(&query, 1);                  /* non-null output pointer, not a host address */
    CHECK(query.used == 32);
    CHECK(g2_renderer_submit(r, 1, query.bytes, query.used) == 0);
    CHECK(read32(reply + 64) == VK_COMMAND_TYPE_vkEnumerateInstanceVersion_EXT);
    CHECK(read32(reply + 68) == VK_SUCCESS);
    CHECK(read32(reply + 72) == 1 && read32(reply + 76) == 0);
    uint32_t version = read32(reply + 80);
    CHECK(VK_API_VERSION_MAJOR(version) == 1 && VK_API_VERSION_MINOR(version) >= 1);
    for (size_t i = 0; i < (size_t)size; ++i)
        if (i < 64 || i >= 84) CHECK(reply[i] == 0xa5);
    printf("venus_reply api=%u.%u.%u bytes=20 offset=64 sentinel_bytes=%llu\n",
           VK_API_VERSION_MAJOR(version), VK_API_VERSION_MINOR(version),
           VK_API_VERSION_PATCH(version), (unsigned long long)size - 20);
    bool molten = false;
    for (uint32_t i = 0; i < _dyld_image_count(); ++i) {
        const char *path = _dyld_get_image_name(i);
        if (path && strstr(path, "libMoltenVK.dylib")) {
            CHECK(!molten); molten = true;
            printf("loaded_provider=%s\n", path);
        }
    }
    CHECK(molten);

    CHECK(g2_renderer_blob_unmap(r, 1) == 0);
    CHECK(g2_renderer_blob_unmap(r, 1) == EINVAL);
    CHECK(g2_renderer_blob_map(r, 1, &pointer, &mapped, &cache) == 0);
    CHECK(read32((unsigned char *)pointer + 80) == version);
    CHECK(g2_renderer_blob_unmap(r, 1) == 0);
    CHECK(g2_renderer_blob_destroy(r, 1) == 0);
    CHECK(g2_renderer_blob_destroy(r, 1) == ENOENT);
    CHECK(g2_renderer_context_destroy(r, 1) == 0);
    /* Reuse IDs only after complete renderer retirement, not fake context fixtures. */
    CHECK(g2_renderer_context_create(r, 1, 4) == 0);
    CHECK(g2_renderer_blob_create(r, 1, 1, 0, size, 1) == 0);
    CHECK(g2_renderer_blob_destroy(r, 1) == 0);
    CHECK(g2_renderer_context_destroy(r, 1) == 0);
    G2RendererCounts counts = g2_renderer_counts(r);
    CHECK(!counts.contexts && !counts.resources && !counts.maps && !counts.bytes);
    CHECK(counts.submissions == 2 && counts.consumed_fences == 2);
    CHECK(g2_renderer_close(r) == 0);
    struct timespec begin, now;
    CHECK(clock_gettime(CLOCK_MONOTONIC, &begin) == 0);
    unsigned final_fds, final_threads;
    double settle;
    do {
        final_fds = fd_count(); final_threads = thread_count();
        CHECK(clock_gettime(CLOCK_MONOTONIC, &now) == 0);
        settle = (double)(now.tv_sec - begin.tv_sec) + (double)(now.tv_nsec - begin.tv_nsec) / 1e9;
        if ((final_fds == initial_fds && final_threads == initial_threads) || settle >= 3) break;
        const struct timespec pause = {.tv_nsec = 1000000};
        nanosleep(&pause, NULL);
    } while (true);
    printf("cleanup contexts=%u resources=%u maps=%u bytes=%llu submissions=%llu "
           "cpu_fences=%llu fds=%u/%u threads=%u/%u settle_seconds=%.6f\n", counts.contexts,
           counts.resources, counts.maps, (unsigned long long)counts.bytes,
           (unsigned long long)counts.submissions, (unsigned long long)counts.consumed_fences,
           initial_fds, final_fds, initial_threads, final_threads, settle);
    CHECK(final_fds == initial_fds && final_threads == initial_threads);
    printf("PASS checks=%u vk_instances=0 vk_devices=0 gpu_submissions=0 guest_execution=0\n", checks);
    return 0;
}
