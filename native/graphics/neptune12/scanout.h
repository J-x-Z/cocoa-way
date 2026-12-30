/* Host-only, macOS arm64. COM is Wine vkd3d 1.18, not a Windows ABI shim.
 * All calls for one context on one owner thread. The Metal completion is internal.
 * Objects returned below are borrowed; the caller must not retain past the lease.
 * The component never creates a window, drawable, second Metal queue or CPU image. */
#ifndef CW_SCANOUT_IMAGE_H
#define CW_SCANOUT_IMAGE_H
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
struct ID3D12Device;
struct ID3D12CommandQueue;
struct ID3D12Resource;
struct IUnknown;
typedef struct cwsi_context cwsi_context;
typedef struct cwsi_image cwsi_image;
enum { CWSI_WIDTH=960, CWSI_HEIGHT=540 };
enum cwsi_status {
    CWSI_OK=0, CWSI_AGAIN=1, CWSI_INVALID=-1, CWSI_UNSUPPORTED=-2, CWSI_ERROR=-3,
    CWSI_DEVICE_LOST=-4, CWSI_METAL_ERROR=-5
};
typedef struct cwsi_view {
    const cwsi_image *owner;
    uint64_t generation, serial;
    void *device, *queue, *texture;  /* __bridge id<MTLDevice/MTLCommandQueue/MTLTexture> */
} cwsi_view;

/* Pass the native parent + DXMT LUID together, or NULL,0 for the isolated
 * probe. The former must match the exported MTLDevice.registryID byte order.
 * Initialize *out to NULL for both open and image_create.
 * Record the failing stage on error. No default-device or legacy fallback. */
int cwsi_open(struct IUnknown *parent, uint64_t luid, cwsi_context **out);
/* Owner-selected at device creation. A resize never silently changes this
 * grant. cwsi_open retains the original 960 x 540 contract. */
int cwsi_open_extent(struct IUnknown *parent, uint64_t luid, uint32_t width,
                     uint32_t height, cwsi_context **out);
int cwsi_matches_extent(const cwsi_context *ctx, uint64_t width, uint32_t height);
/* The ring grants modes once before the first BIND. Export intent alone
 * never changes the active extent. Select only after all images retire. */
int cwsi_grant_modes(cwsi_context *ctx, uint32_t modes);
int cwsi_select_extent(cwsi_context *ctx, uint32_t width, uint32_t height);
struct ID3D12Device *cwsi_device(cwsi_context *ctx);
int cwsi_close(cwsi_context **ctx);
int cwsi_image_create(cwsi_context *ctx, struct ID3D12CommandQueue *direct, cwsi_image **out);

/* The pinned bridge builds this option only for a cooperative producer:
 * both BIND resources must survive the entire epoch, end in COMMON, and
 * cannot be written again before the corresponding receipt has retired. */
#if CW_NEPTUNE_BORROW_RT
int cwsi_image_pair(cwsi_context *ctx, struct ID3D12CommandQueue *direct,
                    struct ID3D12Resource *const pair[2], cwsi_image **out);
int cwsi_begin_source(cwsi_image *im, uint64_t serial, unsigned lane, struct ID3D12Resource *src);
int cwsi_view_valid(const cwsi_image *im, const cwsi_view *view);
#endif

/* One slot = one image, one device-local allocation and a private D3D12 fence.
 * Use increasing serials 1..UINT64_MAX-1. Execute COMMON -> RENDER_TARGET ->
 * COMMON work on direct, then signal on that queue; no internally queued D3D12
 * work is assumed visible before GetCompletedValue. Never Map the image. */
int cwsi_begin(cwsi_image *image, uint64_t serial, struct ID3D12Resource **rt);
int cwsi_signal(cwsi_image *image, uint64_t serial);
int cwsi_acquire(cwsi_image *image, uint64_t serial, cwsi_view *view);

/* Encode read-only on view.queue. Caller MUST NOT enqueue/commit this buffer;
 * cwsi_commit takes a borrowed (__bridge void *)id<MTLCommandBuffer>, closes
 * the lease on success and commits under vkd3d's queue lock. Do not wait here.
 * Drawable presentation and its credit remain entirely caller-owned. */
int cwsi_commit(cwsi_image *image, const cwsi_view *view, void *command_buffer);
/* Called exactly once after publishing the reader latch on accepted commits.
 * Keep user data alive through the callback. No image access or reentry. */
typedef void (*cwsi_returned)(void *user, uint64_t serial);
int cwsi_commit_notify(cwsi_image *image, const cwsi_view *view, void *command_buffer,
                       cwsi_returned notify, void *user);
int cwsi_poll(cwsi_image *image, uint64_t serial); /* AGAIN until Metal completion */
int cwsi_cancel_read(cwsi_image *image, const cwsi_view *view); /* never submitted */
int cwsi_discard_recording(cwsi_image *image, uint64_t serial); /* never executed; destroy only */
/* First release all user command lists/RTVs. Pending work prevents destruction.
 * On signal failure do not recycle; require teardown of the failed device. */
int cwsi_image_destroy(cwsi_image **image);
const char *cwsi_stage(void);
#ifdef __cplusplus
}
#endif
#endif
