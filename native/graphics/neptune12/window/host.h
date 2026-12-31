#ifndef CW_NEPTUNE_WINDOW_HOST_H
#define CW_NEPTUNE_WINDOW_HOST_H

#include <stdbool.h>
#include "../../core/cwn_wire.h"
#include "../scanout.h"

struct npt_context;
struct cwn_host;

/* One outstanding credit watch per chain. The token owns only a retained
 * host fence, never the pipe, NPT ring or an application's source image. */
enum cwn_edge { CWN_DRAWABLE, CWN_READER, CWN_SEAL, CWN_FRAME };
struct cwn_notice {
    enum cwn_edge edge;
    uint64_t serial, ticket;
    void *fence;
};
/* Consume exactly once outside presentation locks. Dropping an outstanding
 * notice during teardown must not advance a timeline. */
bool cwn_deliver(struct cwn_notice notice, bool signal);

/* The owner creates the vkd3d device through cwsi_open and returns that
 * device to Neptune. Nothing here opens a device, grants access or runs UI.
 * Callbacks run on the single NPT ring, must not block or reenter, and must
 * remain valid until the owner has stopped the ring and cancelled callbacks. */
struct cwn_consumer {
    void *user;
    /* Recheck the live grant. Return the same borrowed context or NULL.
     * direct is a host ID3D12CommandQueue, never a guest pointer. */
    cwsi_context *(*authorize)(void *user, uint32_t context, void *direct);
    /* 0: cwsi_commit done; 1: backpressure, no commit; <0: no commit, fail.
     * The consumer owns drawable credit and pacing for sync 0/1. Neither
     * release nor a D3D fence is a display timestamp. Do not retain view. */
    int (*offer)(void *user, cwsi_image *image, const cwsi_view *view, unsigned sync);
    /* 0: drained, 1: pending, <0: fail. After resize only a private copy
     * target can survive. A borrowed pair requires a new BIND generation. */
    int (*drain)(void *user, uint64_t serial, bool closing);
    /* Optional. Return 0 to arm a later cwn_pump on the SAME ring thread.
     * One outstanding wake per pipe, not per serial: do not cancel on a
     * receipt or resize. If null, receipts drive progress through commit. */
    int (*wake)(void *user);
    /* Optional final ring-thread handoff, after the private image and queue
     * references are gone. The owner can now cwsi_close its context. Return
     * zero for success. Not called on resize or an unconfirmed drain. */
    int (*closed)(void *user, cwsi_context *context);
    /* Optional, exclusive of wake. Check readiness and subscribe atomically.
     * Returning 0 transfers one notice; never block the ring or reenter. */
    int (*watch)(void *user, struct cwn_notice notice);
    /* SyncInterval=1 pacing is separate from the GPU's source lease.
     * Return 1 while the display budget is full, 0 if the next frame can
     * be produced, or <0 on failure. CWN_FRAME must wake on both reader
     * completion and display credit, in either callback order. This is
     * permission to produce, not proof of presentation; drain covers all. */
    int (*display_pending)(void *user, uint64_t serial);
};

/* Install instead of CWP, before the context starts taking commands. Only
 * one authorized, single-ring context/queue per host-issued identity. */
struct cwn_host *cwn_install(struct npt_context *ctx, uint32_t approved_context,
        uint64_t session, uint64_t generation, const struct cwn_consumer *consumer);
/* Optional host-only contract. The ordinary cwn_install never borrows.
 * allow_pair runs at most once per nonempty BIND epoch, after validating
 * both resources and the DIRECT queue. Only attest producers known to keep
 * both buffers in COMMON and never re-write a buffer before its receipt.
 * Missing permission or unsupported export selects a private copy. Normal
 * per-command authorization is still required. No guest flag opts into it. */
struct cwn_source_counts {
    uint64_t borrowed[CWN_BUFFERS], copied;
};
struct cwn_source_policy {
    bool (*allow_pair)(void *user, uint32_t context, uint64_t session, uint64_t generation,
                       uint32_t epoch, void *direct);
    /* Ring-only, after a successful resize or final device handoff. The
     * pointer expires on return. These are released sources, not displayed
     * frames. There is no callback on a failed close. */
    void (*drained)(void *user, uint32_t epoch, const struct cwn_source_counts *counts);
    /* Optional policy owner; NULL preserves the original consumer user. */
    void *user;
    /* Zero: normal resizable chain. Nonzero: a host-issued, single-epoch
     * grant. CLOSE must name the exact final frame, not a shorter prefix. */
    uint64_t fixed_frames;
    /* Optional native display scheduling, only for a fixed-length stream.
     * Wait for a drawable before releasing each non-final sync=1 Present. */
    bool reserve_next;
    /* Only a resizable session may advertise same-extent DXGI rebinding.
     * Independent of a per-epoch allow_pair grant and of display pacing. */
    bool factory_rebind;
    /* Optional exact pixel extent. Both zero preserves 960 x 540.
     * Never inferred from a guest texture, HWND or desktop scaling. */
    uint32_t width, height;
    /* Explicit owner opt-in, only with factory_rebind. Zero is the
     * original single-size policy. A mask includes the initial size. */
    uint32_t resize_modes;
    /* Separate owner control for cooperative guests. Called once after a
     * final drain (never on resize). Must not block the ring or reenter. */
    void (*terminal)(void *cookie);
    void *terminal_cookie;
};

static inline bool cwn_policy_valid(const struct cwn_source_policy *policy)
{
    if (!policy) return true;
    if (policy->fixed_frames==UINT64_MAX || (policy->terminal && policy->fixed_frames) ||
        (policy->factory_rebind && (policy->fixed_frames || policy->reserve_next))) return false;
    if ((policy->width || policy->height) && !cwn_valid_extent(policy->width,policy->height))
        return false;
    return !policy->resize_modes || (policy->factory_rebind &&
        cwn_extent_granted(policy->resize_modes,policy->width ? policy->width : CWN_WIDTH,
                          policy->height ? policy->height : CWN_HEIGHT));
}

struct cwn_host *cwn_install_with_sources(struct npt_context *ctx, uint32_t approved_context,
        uint64_t session, uint64_t generation, const struct cwn_consumer *consumer,
        const struct cwn_source_policy *sources);
/* The renderer owner authorizes a context BEFORE installation. acquire runs
 * once on its ring. It returns zero with an owned native parent and a matching
 * adapter LUID. drop consumes any returned parent, even on an error. */
struct cwn_adapter {
    void *user;
    int32_t (*acquire)(void *user, void **parent, uint64_t *luid);
    void (*drop)(void *parent);
};

#ifdef CW_NEPTUNE_DXMT
/* Pass the already loaded native DXMT module, not a path or RTLD_DEFAULT.
 * The renderer must keep that module alive through device retirement. */
struct cwn_adapter cwn_dxmt_adapter(void *library);
#endif

/* For a D3D12 renderer with NPT wire v2. Install before starting the ring,
 * instead of cwn_install. The renderer owns device and DIRECT queue identity;
 * the window supplies offer, drain, watch and display_pending only. Source
 * callbacks receive sources->user or window->user; no policy means copies.
 * Adapter, window and policy records are copied, not their user pointers.
 * One device, one chain per context, no process-global default or auto-grant.
 * Stop the ring, stop the window, destroy NPT, then call cwn_after_destroy. */
struct cwn_host *cwn_renderer_attach(struct npt_context *ctx, uint32_t approved_context,
        uint64_t session, uint64_t generation, const struct cwn_adapter *adapter,
        const struct cwn_consumer *window, const struct cwn_source_policy *sources);

/* 1: re-arm on completion/credit or a bounded timer; 0: idle; -1: fatal.
 * No pump is needed without wake. Never pump on the display thread. */
int cwn_pump(struct cwn_host *host);
/* Stop the ring and cancel pending wakes BEFORE npt_context_destroy, then
 * call cwn_after_destroy. No callback may outlive the NPT context.
 * False means no confirmed close: retire the isolated worker/device; never
 * recycle a possibly live image or destroy its backing on another thread. */
bool cwn_after_destroy(struct cwn_host **host, struct cwn_packet *last);
/* Same single consumption. Counts cover all confirmed epochs, not just
 * the last pair. On failure they are diagnostic only. */
bool cwn_after_destroy_counts(struct cwn_host **host, struct cwn_packet *last,
                              struct cwn_source_counts *totals);

#endif
