#ifndef CW_NEPTUNE_WINDOW_DISPLAY_H
#define CW_NEPTUNE_WINDOW_DISPLAY_H

#include "host.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct cwn_display cwn_display;

struct cwn_display_counts {
    uint64_t submitted, gpu_completed, ca_returned, ca_positive;
};

/* Main thread, macOS 14+. Pass a borrowed, layer-backed NSView in a visible
 * window. Keep it mounted and run the main loop through shutdown. The caller
 * owns the window, its events and policy. One display per cwn_host. */
cwn_display *cwn_display_create(void *view);

/* Dedicated renderer only. The initially hidden window stays owned by
 * AppKit's caller. Order it once, when attaching the first valid source. */
cwn_display *cwn_display_stage(void *view);

/* cwn_consumer callbacks on its single non-main ring. Pass the display as
 * user, or forward from the owner's user object. Set wake=NULL; authorize
 * and closed remain the owner's responsibility. */
int cwn_display_offer(void *user, cwsi_image *image, const cwsi_view *view, unsigned sync);
int cwn_display_pending(void *user, uint64_t serial);
int cwn_display_watch(void *user, struct cwn_notice notice);
int cwn_display_drain(void *user, uint64_t serial, bool closing);

/* No extra trampoline on frame submission. The owner keeps display alive
 * until the ring is stopped, including when installation fails. */
static inline struct cwn_consumer cwn_display_consumer(cwn_display *display)
{
    struct cwn_consumer sink={0};
    sink.user=display;
    sink.offer=cwn_display_offer;
    sink.drain=cwn_display_drain;
    sink.watch=cwn_display_watch;
    sink.display_pending=cwn_display_pending;
    return sink;
}

/* After stopping the ring, BEFORE npt_context_destroy, on a non-main
 * control thread. Consumes *display, revokes watches and joins deliveries.
 * Main-thread layer removal is asynchronous. False means no confirmed
 * display close; never reuse the worker on an unconfirmed pipe close.
 * Optional counts exclude startup clears. CA returns include time zero;
 * only ca_positive has timing evidence. A clean drain is not proof of
 * visibility; never use ca_returned or GPU completions as measured FPS. */
bool cwn_display_stop(cwn_display **display, struct cwn_display_counts *counts);

/* Bind one authorized renderer to a macOS display without exposing the
 * guest to native handles. On success the session consumes *display.
 * A non-NULL policy must identify its owner via sources->user; the default
 * uses private copies. Keep the adapter and policy users alive through teardown. */
struct cwn_session;
struct cwn_session_result {
    struct cwn_packet last;
    struct cwn_source_counts sources;
    struct cwn_display_counts display;
};
struct cwn_session *cwn_session_attach(struct npt_context *ctx, uint32_t context,
        uint64_t session, uint64_t generation, const struct cwn_adapter *adapter,
        cwn_display **display, const struct cwn_source_policy *sources);

/* After the ring is stopped, on its non-main control thread:
 *  1. Stop the display. A negative result means wrong owner/order: don't
 *     destroy NPT yet. Zero is a joined but failed drain, one is clean.
 *  2. Destroy NPT, even after a joined failure.
 *  3. Consume the session. False forbids reuse. A true return establishes
 *     the resource and callback balance, not that the panel was visible. */
int cwn_session_stop(struct cwn_session *session);
bool cwn_session_after_destroy(struct cwn_session **session, struct cwn_session_result *result);

/* Alternative to the three manual steps above for an owner transferring
 * its entire NPT context. On the attaching non-main control thread, once
 * context dispatch has ceased: join the rings, revoke watches, destroy NPT
 * and consume *session. -1: not consumed, retire the worker without reuse.
 * 0: consumed but unclean. 1: consumed and clean. Do not destroy NPT twice. */
int cwn_session_finish(struct cwn_session **session, struct cwn_session_result *result);

#ifdef __cplusplus
}
#endif
#endif
