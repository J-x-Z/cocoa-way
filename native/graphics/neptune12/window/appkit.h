#ifndef CW_NEPTUNE_WINDOW_APPKIT_H
#define CW_NEPTUNE_WINDOW_APPKIT_H

#include "display.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Dedicated, already authorized renderer process only. The owner remains
 * responsible for matching the process, context and stream grant.
 * Called once on a private thread. Consume *display via cwn_session_attach
 * before starting the ring. Join with cwn_session_finish before returning.
 * A launch failure may leave *display untouched.
 *
 * request is delivered at most once on the main thread (including
 * Cmd-Q). It must be nonblocking, thread-safe and tolerate a late request
 * while the result is returning. Keep user alive until cwn_window_run
 * returns. Ask the owner to initiate guest shutdown and enforce its
 * deadline. Never substitute the request for a guest fence.
 * Return zero only after a confirmed clean end. */
typedef int (*cwn_window_worker)(void *user, cwn_display **display);
typedef void (*cwn_window_close)(void *user);

/* Process main thread, macOS 14+. No existing NSApplication. Initial
 * geometry in approved guest pixels, independent of AppKit backing scale.
 * Returns worker status or -1 on setup/ownership failure. */
int cwn_window_run(uint32_t width, uint32_t height, cwn_window_worker worker,
                   cwn_window_close request, void *user);

#ifdef __cplusplus
}
#endif
#endif
