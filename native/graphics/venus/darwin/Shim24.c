#include "Shim.h"
#include "../../core/venus_context.h"

#include <errno.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <virglrenderer.h>
#include <venus_hw.h>
#if defined(CW_GAME_SLOT) && CW_GAME_SLOT == 1
#include <fcntl.h>
#include <libproc.h>
#include <sys/stat.h>
#define G2_GAME_SLOT 1
enum { GAME_SLOT_BYTES = CW_VENUS_FRAME_BYTES };
#else
#define G2_GAME_SLOT 0
#endif
#if defined(CW_VENUS_WAKE) && defined(G2_TIMELINE)
#error "Select one renderer wake implementation"
#endif
#ifdef G2_TIMELINE
#include "Timeline.h"
#define wait_hint(counts, context, ring, deadline, now) g2_ticket_wait(ring)
#else
#define g2_ticket_init() ((void)0)
#define g2_ticket_done(ring) ((void)0)
#define g2_ticket_report() ((void)0)
#ifdef CW_VENUS_WAKE
#include "VenusWake.h"
#define g2_ticket_arm(context, ring, token) cw_venus_arm_v1(context, ring)
static bool wait_hint(G2RendererCounts *counts, uint32_t context, uint32_t ring,
                      struct timespec deadline, struct timespec now)
{
    // Keep the owner's monotonic deadline. Even a missed hint must let
    // virgl poll periodically to detect a disconnected render server.
    const long remaining = (deadline.tv_sec - now.tv_sec) * 1000000000L
                         + deadline.tv_nsec - now.tv_nsec;
    if (remaining <= 0) return true;
    int err = cw_venus_wait_v1(context, ring, remaining < 20000000 ? remaining : 20000000);
    ++counts->wake_checks;
    if (err == ETIMEDOUT) ++counts->wake_timeouts;
    return !err || err == ETIMEDOUT;
}
#else
#define g2_ticket_arm(context, ring, token) ((void)0)
#define wait_hint(counts, context, ring, deadline, now) 0
#endif
#endif

enum { MAX_CONTEXTS = CW_VENUS_DRAW_CONTEXTS + G2_GAME_SLOT, MAX_RESOURCES = 16,
       GAME_RESOURCES = CW_VENUS_GAME_RESOURCES, VENUS_CAPSET = 4 };
static const uint64_t budget = 1024 * 1024;
static const uint64_t graphics_budget = 16 * 1024 * 1024;
static const uint64_t hd_budget = 18 * 1024 * 1024;
static const uint64_t zink_budget = 22 * 1024 * 1024;
static const uint64_t pe_scene_budget = 32 * 1024 * 1024;
static const uint64_t pe_window_budget = 40 * 1024 * 1024;
static const uint64_t wayland_720_budget = 24 * 1024 * 1024;
static const uint64_t wayland_1080_budget = 42 * 1024 * 1024;
static const uint64_t bridge_720_budget = 28 * 1024 * 1024;
static const uint64_t bridge_1080_budget = 58 * 1024 * 1024;
static const uint64_t app_1080_budget = 90 * 1024 * 1024;
static const uint64_t game_budget = CW_VENUS_GAME_BYTES;

static bool graphics_profile(uint64_t bytes)
{
    return bytes == graphics_budget || bytes == hd_budget || bytes == zink_budget ||
           bytes == wayland_720_budget || bytes == wayland_1080_budget ||
           bytes == bridge_720_budget || bytes == bridge_1080_budget || bytes == app_1080_budget ||
           bytes == pe_scene_budget || bytes == pe_window_budget || bytes == game_budget;
}
_Static_assert(GAME_RESOURCES <= 64, "sync mapping kernel capacity");
struct G2Renderer {
    uint64_t budget;
    struct virgl_renderer_callbacks callbacks;
    uint32_t contexts[MAX_CONTEXTS];
    CWGPUPage resources[GAME_RESOURCES];
    uint32_t map_generation;
    pthread_mutex_t mutex;
    uint64_t next_fence, completed, fences;
    uint32_t waiting_context;
    uint32_t gpu_context;
    uint64_t gpu_next, gpu_completed;
    bool poisoned, gpu_pending;
#if G2_GAME_SLOT
    enum { SLOT_FRESH, SLOT_BOUND, SLOT_SPENT } slot;
    uint32_t display_owner;
#endif
    G2RendererCounts counts;
};
/* virglrenderer's public API is process-global. Never take over another owner. */
static G2Renderer *owner;

static bool owns(G2Renderer *r) { return r && r == owner; }
static bool has_context(G2Renderer *r, uint32_t id)
{
    if (!owns(r) || !id) return false;
    for (unsigned i = 0; i < MAX_CONTEXTS; ++i)
        if (r->contexts[i] == id) return true;
    return false;
}
static CWGPUPage *lookup(G2Renderer *r, uint32_t id)
{
    if (!owns(r) || !id) return NULL;
    for (unsigned i = 0; i < (r->budget == game_budget ? GAME_RESOURCES : MAX_RESOURCES); ++i)
        if (r->resources[i].id == id) return &r->resources[i];
    return NULL;
}
static void consumed(void *cookie, uint32_t context, uint32_t ring, uint64_t fence)
{
    G2Renderer *r = cookie;
    pthread_mutex_lock(&r->mutex);
    if (!ring && context == r->waiting_context && fence == r->next_fence &&
        fence > r->completed) {
        r->completed = fence;
        r->fences++;
    }
    if (ring == 1 && context == r->gpu_context && fence == r->gpu_next)
        r->gpu_completed = fence;
    pthread_mutex_unlock(&r->mutex);
}

int g2_renderer_open(G2Renderer **out, uint32_t wire, G2RendererCaps *caps)
{
    if (!out || !caps) return EINVAL;
    *out = NULL;
    memset(caps, 0, sizeof(*caps));
    if (owner) return EBUSY;
    G2Renderer *r = calloc(1, sizeof(*r));
    if (!r) return ENOMEM;
    r->budget = budget;
    int ret = pthread_mutex_init(&r->mutex, NULL);
    if (ret) { free(r); return ret; }
    r->callbacks.version = 3;
    r->callbacks.write_context_fence = consumed;
    /* Darwin lacks eventfd. ASYNC_FENCE_CB without THREAD_SYNC would silently
     * leave callbacks undelivered; use the public shared-timeline poll API. */
    const int flags = VIRGL_RENDERER_NO_VIRGL | VIRGL_RENDERER_VENUS |
        VIRGL_RENDERER_RENDER_SERVER | VIRGL_RENDERER_USE_EXTERNAL_BLOB;
    g2_ticket_init();
    ret = virgl_renderer_init(r, flags, &r->callbacks);
    if (!ret) {
        uint32_t version = 0, size = 0;
        virgl_renderer_get_cap_set(VENUS_CAPSET, &version, &size);
        struct virgl_renderer_capset_venus actual = {0};
        if (size != sizeof(actual) || version != 0) ret = ENOTSUP;
        else {
            virgl_renderer_fill_caps(VENUS_CAPSET, version, &actual);
            *caps = (G2RendererCaps){
                .id = VENUS_CAPSET, .version = version, .size = size,
                .wire = actual.wire_format_version, .xml = actual.vk_xml_version,
                .serialization = actual.vk_ext_command_serialization_spec_version,
                .venus = actual.vk_mesa_venus_protocol_spec_version,
                .blob_zero = actual.supports_blob_id_0,
                .wait_syncs = actual.allow_vk_wait_syncs,
                .timelines = actual.supports_multiple_timelines,
                .guest_vram = actual.use_guest_vram,
            };
            memcpy(caps->protocol_extensions, actual.vk_extension_mask1,
                   sizeof(caps->protocol_extensions));
            if (wire != 1 || actual.wire_format_version != wire ||
                actual.vk_ext_command_serialization_spec_version != 1 ||
                actual.vk_mesa_venus_protocol_spec_version != 4 ||
                !actual.supports_blob_id_0 || !(actual.vk_extension_mask1[0] & 1))
                ret = ENOTSUP;
        }
        if (ret) virgl_renderer_cleanup(r);
    }
    if (ret) {
        pthread_mutex_destroy(&r->mutex);
        free(r);
        return ret;
    }
    owner = r;
    *out = r;
    return 0;
}

int g2_renderer_set_budget(G2Renderer *r, uint64_t bytes)
{
    if (!owns(r) || (bytes != budget && bytes != 2 * budget && !graphics_profile(bytes))) return EINVAL;
    if (r->counts.contexts || r->counts.resources || r->counts.maps || r->counts.pins) return EBUSY;
    r->budget = bytes;
    return 0;
}

int g2_renderer_close(G2Renderer *r)
{
    if (!owns(r)) return EINVAL;
    if (r->counts.maps || r->counts.resources || r->counts.contexts || r->counts.pins || r->gpu_pending) return EBUSY;
    /* cleanup joins server/worker/sync threads before releasing the cookie. */
    virgl_renderer_cleanup(r);
    g2_ticket_report();
    pthread_mutex_destroy(&r->mutex);
    owner = NULL;
    free(r);
    return 0;
}

int g2_renderer_poisoned(G2Renderer *r)
{
    return owns(r) && r->poisoned;
}

G2RendererCounts g2_renderer_counts(G2Renderer *r)
{
    if (!owns(r)) return (G2RendererCounts){0};
    pthread_mutex_lock(&r->mutex);
    G2RendererCounts counts = r->counts;
    counts.consumed_fences = r->fences;
    pthread_mutex_unlock(&r->mutex);
    return counts;
}

int g2_renderer_context_create(G2Renderer *r, uint32_t id, uint32_t capset)
{
    if (!owns(r) || !id) return EINVAL;
    if (r->poisoned) return EIO;
    if (capset != VENUS_CAPSET) return ENOTSUP;
    if (has_context(r, id)) return EEXIST;
#if G2_GAME_SLOT
    if (!cw_venus_context_room(r->counts.contexts, r->display_owner != 0)) return ENOSPC;
#endif
    for (unsigned i = 0; i < MAX_CONTEXTS; ++i) {
        if (r->contexts[i]) continue;
        const char name[] = "g2-real-renderer-lab";
        int ret = virgl_renderer_context_create_with_flags(id, capset, sizeof(name) - 1, name);
        if (ret) return ret;
        r->contexts[i] = id;
        r->counts.contexts++;
        return 0;
    }
    return ENOSPC;
}
int g2_renderer_context_destroy(G2Renderer *r, uint32_t id)
{
    if (!has_context(r, id)) return ENOENT;
    if (r->gpu_pending && r->gpu_context == id) return EBUSY;
    for (unsigned i = 0; i < (r->budget == game_budget ? GAME_RESOURCES : MAX_RESOURCES); ++i)
        if (r->resources[i].id && r->resources[i].context == id) return EBUSY;
    virgl_renderer_context_destroy(id);
#if G2_GAME_SLOT
    if (r->display_owner == id) r->display_owner = 0;
    r->slot = SLOT_SPENT;
#endif
    for (unsigned i = 0; i < MAX_CONTEXTS; ++i)
        if (r->contexts[i] == id) r->contexts[i] = 0;
    r->counts.contexts--;
    return 0;
}

/* Darwin has no fence eventfd here. Only back off while a fence is live:
 * short control commands should not each cost a full millisecond. */
static void wait_for_fence(const G2Renderer *r, unsigned *step)
{
    static const long delays_ns[] = {50000, 150000, 400000, 1000000};
    const unsigned last = sizeof(delays_ns) / sizeof(delays_ns[0]) - 1;
    const struct timespec pause = {.tv_nsec = delays_ns[graphics_profile(r->budget) ? *step : last]};
    if (*step < last) ++*step;
    nanosleep(&pause, NULL);
}

int g2_renderer_submit(G2Renderer *r, uint32_t context, void *stream, size_t bytes)
{
    if (!has_context(r, context)) return ENOENT;
#if G2_GAME_SLOT
    if (context == r->display_owner) return EINVAL;
#endif
    if (!stream || !bytes || bytes > 65536 || bytes % 4) return EINVAL;
    if (r->poisoned || r->next_fence == UINT64_MAX) return EIO;
    pthread_mutex_lock(&r->mutex);
    const uint64_t fence = ++r->next_fence;
    r->waiting_context = context;
    pthread_mutex_unlock(&r->mutex);
    g2_ticket_arm(context, 0, fence);
    int ret = virgl_renderer_submit_cmd(stream, (int)context, (int)(bytes / 4));
    if (!ret) ret = virgl_renderer_context_create_fence(context, 0, 0, fence);
    struct timespec deadline;
    clock_gettime(CLOCK_MONOTONIC, &deadline);
    /* A cold game pipeline can spend more than 6 s compiling on Venus's
     * CPU ring. Keep GPU completion and the smaller profiles at 3 s. */
    deadline.tv_sec += r->budget == game_budget ? 10 : 3;
    unsigned step = 0;
    while (!ret) {
        virgl_renderer_context_poll(context);
        pthread_mutex_lock(&r->mutex);
        const bool completed = r->completed >= fence;
        pthread_mutex_unlock(&r->mutex);
        if (completed) {
            g2_ticket_done(0);
            break;
        }
        struct timespec now;
        clock_gettime(CLOCK_MONOTONIC, &now);
        if (now.tv_sec > deadline.tv_sec ||
            (now.tv_sec == deadline.tv_sec && now.tv_nsec >= deadline.tv_nsec)) {
            ret = ETIMEDOUT;
            break;
        }
        if (!wait_hint(&r->counts, context, 0, deadline, now)) {
            ++r->counts.sleep_retries;
            wait_for_fence(r, &step);
        }
    }
    if (ret) r->poisoned = true;
    else r->counts.submissions++;
    return ret;
}

int g2_renderer_blob_create(G2Renderer *r, uint32_t context, uint32_t id,
                            uint64_t blob, uint64_t bytes, uint32_t flags)
{
    if (!has_context(r, context)) return ENOENT;
    if (r->poisoned) return EIO;
    if (!id || !bytes || bytes % (uint64_t)getpagesize()) return EINVAL;
    if (flags != VIRGL_RENDERER_BLOB_FLAG_USE_MAPPABLE) return ENOTSUP;
    if (lookup(r, id)) return EEXIST;
    uint64_t per_blob = r->budget == game_budget && blob ? CW_VENUS_DEVICE_BYTES :
                        graphics_profile(r->budget) ? 8 * budget : budget;
#if G2_GAME_SLOT
    if (context == r->display_owner) return EINVAL;
    const bool slot = r->budget == game_budget && !blob && bytes == GAME_SLOT_BYTES;
    if (slot) {
        if (r->slot != SLOT_FRESH || r->counts.contexts != 1 || r->counts.resources ||
            r->counts.bytes || r->counts.maps || r->counts.pins || r->counts.submissions ||
            r->gpu_pending) return ENOSPC;
        per_blob = GAME_SLOT_BYTES;
    }
#endif
    if (bytes > per_blob) {
        r->counts.refused_size++;
        return ENOSPC;
    }
    if (!cw_venus_room(r->counts.bytes, bytes, r->budget)) {
        r->counts.refused_bytes++;
        return ENOSPC;
    }
    /* Mesa replaces the command pool before dropping the previous mapping.
     * Reserve only that one full-size zero-id allocation, not extra images. */
    if ((r->budget == bridge_1080_budget || r->budget == app_1080_budget ||
         r->budget == zink_budget || r->budget == pe_window_budget)
        && r->counts.bytes + bytes > r->budget - per_blob
        && (blob != 0 || bytes != per_blob)) return ENOSPC;
    for (unsigned i = 0; i < (r->budget == game_budget ? GAME_RESOURCES : MAX_RESOURCES); ++i) {
        if (r->resources[i].id) continue;
        const struct virgl_renderer_resource_create_blob_args args = {
            .res_handle = id, .ctx_id = context,
            .blob_mem = VIRGL_RENDERER_BLOB_MEM_HOST3D, .blob_flags = flags,
            .blob_id = blob, .size = bytes,
        };
        int ret = virgl_renderer_resource_create_blob(&args);
        if (ret) return ret;
#if G2_GAME_SLOT
        /* Only the first allocation, never a reused resource number. */
        r->slot = slot ? SLOT_BOUND : SLOT_SPENT;
        if (slot) r->display_owner = context;
#endif
        r->resources[i] = (CWGPUPage){.id = id, .context = context, .size = bytes, .blob = blob};
        r->counts.resources++;
        r->counts.bytes += bytes;
        return 0;
    }
    r->counts.refused_slots++;
    return ENOSPC;
}
int g2_renderer_blob_map(G2Renderer *r, uint32_t id, void **pointer,
                         uint64_t *bytes, uint32_t *cache, CWGPUHold *hold)
{
    if (!pointer || !bytes || !cache || !hold) return EINVAL;
    *pointer = NULL; *bytes = 0; *cache = 0; *hold = (CWGPUHold){0};
    CWGPUPage *res = lookup(r, id);
    if (!res) return ENOENT;
    if (res->mapped) return EBUSY;
    if (r->map_generation == UINT32_MAX) return EOVERFLOW;
    int ret = virgl_renderer_resource_get_map_info(id, cache);
    if (ret) return ret;
    if (*cache != VIRGL_RENDERER_MAP_CACHE_CACHED) return ENOTSUP;
    void *map = NULL;
    uint64_t size = 0;
    ret = virgl_renderer_resource_map(id, &map, &size);
    if (ret) return ret;
    res->mapped = true;
    r->counts.maps++;
    if (!map || size != res->size || (uintptr_t)map % (uintptr_t)getpagesize()) {
        int undo = g2_renderer_blob_unmap(r, id);
        return undo ? undo : EIO;
    }
    res->generation = ++r->map_generation;
    *hold = (CWGPUHold){id, res->context, res->blob,
                        (uint32_t)(res - r->resources), res->generation};
    *pointer = map; *bytes = size;
    return 0;
}
int g2_renderer_blob_unmap(G2Renderer *r, uint32_t id)
{
    CWGPUPage *res = lookup(r, id);
    if (!res) return ENOENT;
    if (!res->mapped) return EINVAL;
    if (res->pins) return EBUSY;
#if G2_GAME_SLOT
    r->slot = SLOT_SPENT;
#endif
    int ret = virgl_renderer_resource_unmap(id);
    if (!ret) { res->mapped = false; r->counts.maps--; }
    return ret;
}
int g2_renderer_blob_destroy(G2Renderer *r, uint32_t id)
{
    CWGPUPage *res = lookup(r, id);
    if (!res) return ENOENT;
    if (res->mapped || res->pins) return EBUSY;
    virgl_renderer_resource_unref(id);
    r->counts.resources--;
    r->counts.bytes -= res->size;
    memset(res, 0, sizeof(*res));
    return 0;
}
int g2_renderer_blob_references(G2Renderer *r, uint32_t context, uint64_t blob)
{
    if (!owns(r)) return 0;
    for (unsigned i = 0; i < (r->budget == game_budget ? GAME_RESOURCES : MAX_RESOURCES); ++i)
        if (r->resources[i].id && r->resources[i].context == context && r->resources[i].blob == blob) return 1;
    return 0;
}
#if G2_GAME_SLOT
static bool game_slot_fd(int fd)
{
    struct stat info;
    if (fd <= STDERR_FILENO || fcntl(fd, F_SETFD, FD_CLOEXEC) < 0) return false;
    int flags = fcntl(fd, F_GETFD), mode = fcntl(fd, F_GETFL);
    if (flags < 0 || !(flags & FD_CLOEXEC) || mode < 0 || (mode & O_ACCMODE) == O_WRONLY ||
        fstat(fd, &info) || info.st_size != GAME_SLOT_BYTES) return false;
    if (S_ISREG(info.st_mode)) return true;
    /* Darwin POSIX shared memory can lack S_IFREG. Verify this fd, not a path. */
    struct pshm_fdinfo shm;
    return proc_pidfdinfo(getpid(), fd, PROC_PIDFDPSHMINFO, &shm, sizeof(shm)) == (int)sizeof(shm);
}
#endif
int g2_renderer_blob_export_fd(G2Renderer *r, uint32_t id, uint32_t *type, int *fd)
{
    if (!type || !fd) return EINVAL;
    *type = 0; *fd = -1;
    CWGPUPage *res = lookup(r, id);
    if (!res) return ENOENT;
#if G2_GAME_SLOT
    if (r->budget == game_budget) {
        if (r->slot != SLOT_BOUND || r->poisoned || r->gpu_pending ||
            r->counts.contexts != 1 || !has_context(r, res->context) ||
            r->counts.resources != 1 || r->counts.bytes != GAME_SLOT_BYTES ||
            r->counts.maps != 1 || r->counts.pins || r->counts.submissions ||
            res->blob || res->size != GAME_SLOT_BYTES || !res->mapped || res->pins) return EINVAL;
        r->slot = SLOT_SPENT;
        uint32_t kind = 0;
        int copy = -1;
        int ret = virgl_renderer_resource_export_blob(id, &kind, &copy);
        if (ret || kind != 3 || !game_slot_fd(copy)) {
            if (copy >= 0) close(copy);
            return ret ? ret : EIO;
        }
        *type = kind; *fd = copy;
        return 0;
    }
#endif
    return virgl_renderer_resource_export_blob(id, type, fd);
}
int g2_renderer_blob_pin(G2Renderer *r, uint32_t id, uint32_t context, uint64_t blob)
{
    CWGPUPage *res = lookup(r, id);
    if (!res || res->context != context || res->blob != blob) return ENOENT;
    if (!res->mapped || res->pins) return EBUSY;
    res->pins++; r->counts.pins++;
    return 0;
}
int g2_renderer_blob_unpin(G2Renderer *r, uint32_t id)
{
    CWGPUPage *res = lookup(r, id);
    if (!res) return ENOENT;
    if (!res->pins) return EINVAL;
    res->pins--; r->counts.pins--;
    return 0;
}
uint32_t g2_renderer_blob_wire_id(G2Renderer *r, uint32_t id)
{ return lookup(r, id) ? id : 0; }
int g2_renderer_capset_bytes(G2Renderer *r, uint32_t id, uint32_t version,
                             void *bytes, size_t capacity, uint32_t *size)
{
    if (!owns(r) || !bytes || !size || id != VENUS_CAPSET || version) return EINVAL;
    uint32_t max_version;
    virgl_renderer_get_cap_set(id, &max_version, size);
    if (max_version || !*size || *size > capacity) return ENOTSUP;
    virgl_renderer_fill_caps(id, version, bytes);
    return 0;
}
int g2_renderer_attach(G2Renderer *r, uint32_t context, uint32_t id, int attach)
{
    CWGPUPage *res = lookup(r, id);
    if (!has_context(r, context) || !res || res->context != context) return ENOENT;
    if (attach) virgl_renderer_ctx_attach_resource((int)context, (int)id);
    else virgl_renderer_ctx_detach_resource((int)context, (int)id);
    return 0;
}
int g2_renderer_submit_ring(G2Renderer *r, uint32_t context, void *stream, size_t bytes, uint32_t ring)
{
    if (ring > 1) return ENOTSUP;
    if (!ring) return g2_renderer_submit(r, context, stream, bytes);
    uint64_t fence = 0;
    int ret = g2_renderer_gpu_begin(r, context, stream, bytes, &fence);
    if (ret) return ret;
    struct timespec deadline;
    clock_gettime(CLOCK_MONOTONIC, &deadline); deadline.tv_sec += 3;
    unsigned step = 0;
    while ((ret = g2_renderer_gpu_poll(r, context, fence)) == EAGAIN) {
        struct timespec now;
        clock_gettime(CLOCK_MONOTONIC, &now);
        if (now.tv_sec > deadline.tv_sec || (now.tv_sec == deadline.tv_sec && now.tv_nsec >= deadline.tv_nsec)) {
            ret = ETIMEDOUT; break;
        }
        if (!wait_hint(&r->counts, context, 1, deadline, now)) {
            ++r->counts.sleep_retries;
            wait_for_fence(r, &step);
        }
    }
    if (ret) r->poisoned = true;
    return ret;
}

/* The owner is serialized through the whole synchronous call. The fence
 * callback can advance completion, but cannot replace or release a mapping. */
int g2_renderer_submit_pinned(G2Renderer *r, uint32_t context, void *stream,
                              size_t bytes, const CWGPUHold *holds, size_t count,
                              int *acquired)
{
    if (!acquired) return EINVAL;
    *acquired = 0;
    if (!owns(r) || (!holds && count) || count > GAME_RESOURCES) return EINVAL;
    uint32_t capacity = r->budget == game_budget ? GAME_RESOURCES : MAX_RESOURCES;
    uint32_t status = cw_gpu_acquire_v1(r->resources, capacity, holds, (uint32_t)count, context);
    if (status) return status == 2 ? EBUSY : ENOENT;
    r->counts.pins += (unsigned)count;
    r->counts.sync_holds += count;
    *acquired = 1;
    int ret = g2_renderer_submit_ring(r, context, stream, bytes, 1);
    // Failure can mean the GPU still owns pages. Leave all of them pinned.
    if (ret) { r->poisoned = true; return ret; }
    for (size_t i = 0; i < count; ++i) r->resources[holds[i].slot].pins = 0;
    r->counts.pins -= (unsigned)count;
    return 0;
}

int g2_renderer_gpu_begin(G2Renderer *r, uint32_t context, void *stream, size_t bytes, uint64_t *token)
{
    if (!has_context(r, context) || !token) return EINVAL;
    *token = 0;
#if G2_GAME_SLOT
    if (context == r->display_owner) return EINVAL;
#endif
    if (r->gpu_pending || r->gpu_next == UINT64_MAX) return EBUSY;
    if (r->poisoned) return EIO;
    /* A fence-only exec has no CPU stream to decode, not an empty GPU
     * timeline. Still retire via the normal virgl context-fence callback. */
    int ret = bytes ? g2_renderer_submit(r, context, stream, bytes) : 0;
    if (ret) return ret;
    pthread_mutex_lock(&r->mutex);
    r->gpu_context = context;
    const uint64_t fence = ++r->gpu_next;
    r->gpu_pending = true;
    pthread_mutex_unlock(&r->mutex);
    g2_ticket_arm(context, 1, fence);
    ret = virgl_renderer_context_create_fence(context, 0, 1, fence);
    /* On failure, submission may still own memory: fail closed, never clear it. */
    if (ret) { r->poisoned = true; return ret; }
    *token = fence;
    return 0;
}

int g2_renderer_gpu_status(G2Renderer *r, uint32_t context, uint64_t token)
{
    if (!has_context(r, context) || !r->gpu_pending || context != r->gpu_context || token != r->gpu_next) return ENOENT;
    virgl_renderer_context_poll(context);
    pthread_mutex_lock(&r->mutex);
    const bool completed = r->gpu_completed >= token;
    pthread_mutex_unlock(&r->mutex);
    return completed ? 0 : EAGAIN;
}
int g2_renderer_gpu_poll(G2Renderer *r, uint32_t context, uint64_t token)
{
    int result = g2_renderer_gpu_status(r, context, token);
    if (!result) {
        g2_ticket_done(1);
        r->gpu_pending = false;
    }
    return result;
}
