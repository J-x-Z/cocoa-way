/* One executable for the verified server and its isolated posix_spawn workers.
 * The embedding application supplies the owner, not a plugin named by the guest. */
#ifndef CW_NEPTUNE_VIRGL_SERVER_H
#define CW_NEPTUNE_VIRGL_SERVER_H
#include "virgl_child.h"
#include "virgl_window.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Private server exit receipts, consumed only after render_server_main. */
bool cwn_virgl_client_drained(void);
bool cwn_virgl_displays_joined(void);

/* Before accepting client requests or resolving a worker. Validate the launch
 * and its inherited owner channel. Never infer permission from argv. */
bool cwn_virgl_owner_start(bool parent);

enum cwn_virgl_route {
    CWN_VIRGL_DENY = 0,
    CWN_VIRGL_NORMAL,
    CWN_VIRGL_WINDOW,
    CWN_VIRGL_DXMT
};

/* Worker only. Inspect args but do not close its socket. An expired, refused
 * or malformed display permit must return DENY, not NORMAL. A window also
 * requires the grant's one-shot claim before AppKit or NPT is started. */
enum cwn_virgl_route cwn_virgl_owner_route(const struct render_context_args *args,
                                          struct cwn_virgl_grant *grant);

/* Called once for a window route, even on a failed claim. The owner can
 * reject a clean end but cannot upgrade an interrupted session. Never rely
 * on this callback for GPU resource lifetime or on process exit for fences. */
bool cwn_virgl_owner_finished(void *user, int status, const struct cwn_session_result *result);

#ifdef __cplusplus
}
#endif
#endif
