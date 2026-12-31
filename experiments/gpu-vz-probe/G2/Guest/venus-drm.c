#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "Shim.h"
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <unistd.h>
#include <drm.h>
#include <virtgpu_drm.h>
#include <venus_hw.h>
#include <vn_protocol_driver_defines.h>

/* Linux transport for the SAME standard producer as the native host test.
 * Logical handles are never assumed equal to kernel-assigned resource/GEM IDs. */
struct gem {
    uint32_t logical, wire, handle;
    uint64_t blob, size;
    void *map;
    unsigned pins;
};
struct G2Renderer {
    int fd;
    bool context, poisoned;
    G2RendererCounts counts;
    struct gem gems[16];
};
static G2Renderer *owner;
static struct gem *lookup(G2Renderer *r, uint32_t id)
{
    if (!r || r != owner || !id) return NULL;
    for (unsigned i = 0; i < 16; ++i) if (r->gems[i].logical == id) return &r->gems[i];
    return NULL;
}
static int call(int fd, unsigned long request, void *data)
{
    int result;
    do { result = ioctl(fd, request, data); } while (result < 0 && errno == EINTR);
    return result == 0 ? 0 : errno;
}
int g2_renderer_capset_bytes(G2Renderer *r, uint32_t id, uint32_t version,
                             void *bytes, size_t capacity, uint32_t *size)
{
    if (!r || r != owner || id != 4 || version || !bytes || !size || capacity < 160) return EINVAL;
    struct drm_virtgpu_get_caps caps = {.cap_set_id = id, .cap_set_ver = version,
        .addr = (uintptr_t)bytes, .size = 160};
    int result = call(r->fd, DRM_IOCTL_VIRTGPU_GET_CAPS, &caps);
    if (!result) *size = 160;
    return result;
}
int g2_renderer_open(G2Renderer **out, uint32_t wire, G2RendererCaps *caps)
{
    if (!out || !caps || wire != 1) return EINVAL;
    *out = NULL; memset(caps, 0, sizeof(*caps));
    if (owner) return EBUSY;
    G2Renderer *r = calloc(1, sizeof(*r));
    if (!r) return ENOMEM;
    r->fd = -1;
    for (unsigned i = 128; i < 144; ++i) {
        char path[64]; snprintf(path, sizeof(path), "/dev/dri/renderD%u", i);
        int fd = open(path, O_RDWR | O_CLOEXEC);
        if (fd < 0) continue;
        const uint64_t required[] = {VIRTGPU_PARAM_3D_FEATURES, VIRTGPU_PARAM_RESOURCE_BLOB,
            VIRTGPU_PARAM_HOST_VISIBLE, VIRTGPU_PARAM_CONTEXT_INIT};
        bool valid = true;
        for (unsigned p = 0; p < sizeof(required) / sizeof(required[0]); ++p) {
            uint64_t value = 0;
            struct drm_virtgpu_getparam get = {.param = required[p], .value = (uintptr_t)&value};
            if (call(fd, DRM_IOCTL_VIRTGPU_GETPARAM, &get) || value != 1) { valid = false; break; }
        }
        if (valid) { r->fd = fd; break; }
        close(fd);
    }
    if (r->fd < 0) { free(r); return ENODEV; }
    owner = r;
    struct virgl_renderer_capset_venus actual = {0};
    uint32_t bytes = 0;
    int result = g2_renderer_capset_bytes(r, 4, 0, &actual, sizeof(actual), &bytes);
    if (!result && (bytes != 160 || actual.wire_format_version != 1 ||
        actual.vk_ext_command_serialization_spec_version != 1 ||
        actual.vk_mesa_venus_protocol_spec_version != 4 || !actual.supports_blob_id_0)) result = ENOTSUP;
    if (result) { close(r->fd); owner = NULL; free(r); return result; }
    *caps = (G2RendererCaps){.id = 4, .size = bytes, .wire = actual.wire_format_version,
        .xml = actual.vk_xml_version, .serialization = actual.vk_ext_command_serialization_spec_version,
        .venus = actual.vk_mesa_venus_protocol_spec_version, .blob_zero = actual.supports_blob_id_0,
        .wait_syncs = actual.allow_vk_wait_syncs, .timelines = actual.supports_multiple_timelines,
        .guest_vram = actual.use_guest_vram};
    memcpy(caps->protocol_extensions, actual.vk_extension_mask1, sizeof(caps->protocol_extensions));
    *out = r; return 0;
}
int g2_renderer_context_create(G2Renderer *r, uint32_t id, uint32_t capset)
{
    if (r != owner || !r || id != 1 || capset != 4 || r->context || r->poisoned) return EINVAL;
    const struct drm_virtgpu_context_set_param params[] = {
        {.param = VIRTGPU_CONTEXT_PARAM_CAPSET_ID, .value = 4},
        {.param = VIRTGPU_CONTEXT_PARAM_NUM_RINGS, .value = 2},
    };
    struct drm_virtgpu_context_init context = {.num_params = 2, .ctx_set_params = (uintptr_t)params};
    int result = call(r->fd, DRM_IOCTL_VIRTGPU_CONTEXT_INIT, &context);
    if (!result) { r->context = true; r->counts.contexts = 1; }
    return result;
}
int g2_renderer_context_destroy(G2Renderer *r, uint32_t id)
{
    if (!r || r != owner || !r->context || id != 1) return EINVAL;
    if (r->counts.resources || r->counts.pins) return EBUSY;
    /* DRM owns the real wire context; closing this file emits CTX_DESTROY. */
    r->context = false; r->counts.contexts = 0; return 0;
}
int g2_renderer_close(G2Renderer *r)
{
    if (!r || r != owner) return EINVAL;
    if (r->context || r->counts.resources || r->counts.maps || r->counts.pins) return EBUSY;
    int result = close(r->fd) ? errno : 0;
    owner = NULL; free(r); return result;
}
G2RendererCounts g2_renderer_counts(G2Renderer *r) { return r && r == owner ? r->counts : (G2RendererCounts){0}; }
int g2_renderer_blob_create(G2Renderer *r, uint32_t context, uint32_t id,
                            uint64_t blob, uint64_t bytes, uint32_t flags)
{
    if (!r || r != owner || !r->context || r->poisoned || context != 1 || !id || !bytes || bytes % 16384) return EINVAL;
    if (flags != 1) return ENOTSUP;
    if (lookup(r, id)) return EEXIST;
    if (bytes > 1024 * 1024 || r->counts.bytes > 1024 * 1024 - bytes) return ENOSPC;
    for (unsigned i = 0; i < 16; ++i) {
        if (r->gems[i].logical) continue;
        struct drm_virtgpu_resource_create_blob create = {.blob_mem = VIRTGPU_BLOB_MEM_HOST3D,
            .blob_flags = VIRTGPU_BLOB_FLAG_USE_MAPPABLE, .size = bytes, .blob_id = blob};
        int result = call(r->fd, DRM_IOCTL_VIRTGPU_RESOURCE_CREATE_BLOB, &create);
        if (result) return result;
        r->gems[i] = (struct gem){.logical = id, .wire = create.res_handle, .handle = create.bo_handle,
            .blob = blob, .size = bytes};
        r->counts.resources++; r->counts.bytes += bytes; return 0;
    }
    return ENOSPC;
}
uint32_t g2_renderer_blob_wire_id(G2Renderer *r, uint32_t id)
{ struct gem *g = lookup(r, id); return g ? g->wire : 0; }
int g2_renderer_blob_map(G2Renderer *r, uint32_t id, void **pointer, uint64_t *bytes, uint32_t *cache)
{
    if (!pointer || !bytes || !cache) return EINVAL;
    *pointer = NULL; *bytes = 0; *cache = 0;
    struct gem *g = lookup(r, id);
    if (!g || g->map) return EINVAL;
    struct drm_virtgpu_map map = {.handle = g->handle};
    int result = call(r->fd, DRM_IOCTL_VIRTGPU_MAP, &map);
    if (result) return result;
    void *p = mmap(NULL, g->size, PROT_READ | PROT_WRITE, MAP_SHARED, r->fd, (off_t)map.offset);
    if (p == MAP_FAILED) return errno;
    g->map = p; r->counts.maps++; *pointer = p; *bytes = g->size;
    /* DRM mmap applies the Host's MAP_INFO policy. Its UAPI does not return
     * that cache enum to userspace; leave cache=unknown, never invent CACHED. */
    return 0;
}
int g2_renderer_blob_unmap(G2Renderer *r, uint32_t id)
{
    struct gem *g = lookup(r, id);
    if (!g || !g->map) return EINVAL;
    if (g->pins) return EBUSY;
    if (munmap(g->map, g->size)) return errno;
    g->map = NULL; r->counts.maps--; return 0;
}
int g2_renderer_blob_destroy(G2Renderer *r, uint32_t id)
{
    struct gem *g = lookup(r, id);
    if (!g) return ENOENT;
    if (g->map || g->pins) return EBUSY;
    struct drm_gem_close close_gem = {.handle = g->handle};
    int result = call(r->fd, DRM_IOCTL_GEM_CLOSE, &close_gem);
    if (!result) { r->counts.resources--; r->counts.bytes -= g->size; memset(g, 0, sizeof(*g)); }
    return result;
}
int g2_renderer_blob_references(G2Renderer *r, uint32_t context, uint64_t blob)
{
    if (!r || r != owner || context != 1) return 0;
    for (unsigned i = 0; i < 16; ++i) if (r->gems[i].logical && r->gems[i].blob == blob) return 1;
    return 0;
}
int g2_renderer_blob_pin(G2Renderer *r, uint32_t id, uint32_t context, uint64_t blob)
{
    struct gem *g = lookup(r, id);
    if (!g || context != 1 || g->blob != blob || !g->map || g->pins) return EINVAL;
    g->pins++; r->counts.pins++; return 0;
}
int g2_renderer_blob_unpin(G2Renderer *r, uint32_t id)
{
    struct gem *g = lookup(r, id);
    if (!g || !g->pins) return EINVAL;
    g->pins--; r->counts.pins--; return 0;
}
int g2_renderer_blob_export_fd(G2Renderer *r, uint32_t id, uint32_t *type, int *fd)
{ (void)r; (void)id; if (type) *type = 0; if (fd) *fd = -1; return ENOTSUP; }
int g2_renderer_attach(G2Renderer *r, uint32_t context, uint32_t id, int attach)
{ (void)r; (void)context; (void)id; (void)attach; return ENOTSUP; }
int g2_renderer_submit_ring(G2Renderer *r, uint32_t context, void *stream, size_t bytes, uint32_t ring)
{
    if (!r || r != owner || !r->context || r->poisoned || context != 1 || !stream ||
        !bytes || bytes > 65536 || bytes % 4 || ring > 1) return EINVAL;
    uint32_t handles[16], count = 0;
    for (unsigned i = 0; i < 16; ++i) if (r->gems[i].logical) handles[count++] = r->gems[i].handle;
    struct drm_virtgpu_execbuffer exec = {.flags = VIRTGPU_EXECBUF_FENCE_FD_OUT | VIRTGPU_EXECBUF_RING_IDX,
        .size = (uint32_t)bytes, .command = (uintptr_t)stream, .bo_handles = (uintptr_t)handles,
        .num_bo_handles = count, .fence_fd = -1, .ring_idx = ring};
    int result = call(r->fd, DRM_IOCTL_VIRTGPU_EXECBUFFER, &exec);
    if (result) { r->poisoned = true; return result; }
    struct pollfd pollfd = {.fd = exec.fence_fd, .events = POLLIN};
    int ready = poll(&pollfd, 1, 3000);
    result = ready == 1 && (pollfd.revents & POLLIN) && !(pollfd.revents & (POLLERR | POLLNVAL)) ? 0 : ETIMEDOUT;
    if (exec.fence_fd >= 0) close(exec.fence_fd);
    if (result) r->poisoned = true;
    else { r->counts.submissions++; r->counts.consumed_fences++; }
    return result;
}
int g2_renderer_submit(G2Renderer *r, uint32_t context, void *stream, size_t bytes)
{
    uint32_t command = UINT32_MAX, first = UINT32_MAX;
    /* The shared producer prefixes one standard SeekReply command (16 bytes). */
    if (stream && bytes >= 4) { memcpy(&first, stream, sizeof(first)); command = first; }
    if (first == VK_COMMAND_TYPE_vkSeekReplyCommandStreamMESA_EXT && bytes >= 24)
        memcpy(&command, (unsigned char *)stream + 16, sizeof(command));
    uint32_t ring = command == VK_COMMAND_TYPE_vkQueueSubmit_EXT || command == VK_COMMAND_TYPE_vkQueueSubmit2_EXT ? 1 : 0;
    return g2_renderer_submit_ring(r, context, stream, bytes, ring);
}
