#ifndef CW_NEPTUNE_VIRGL_WINDOW_H
#define CW_NEPTUNE_VIRGL_WINDOW_H
#include <stddef.h>
#include "appkit.h"

#ifdef __cplusplus
extern "C" {
#endif
struct render_context_args;

/* An isolated process selected by the server, not a guest capability.
 * claim must verify and consume one live owner-issued grant. The context
 * name is a consistency check only. It is not an identity or an executable
 * path. Keep all cookie objects alive until cwn_virgl_window returns. */
struct cwn_virgl_grant {
    uint32_t context;
    uint64_t session, generation;
    struct cwn_adapter adapter;
    const struct cwn_source_policy *sources;
    void *user;
    bool (*claim)(void *user, uint32_t context, uint64_t session, uint64_t generation,
                  const char *name, size_t length);
    cwn_window_close request_close;
    /* Optional for a cooperating build only. After claim, transfer the
     * owner-paired exclusive window control socket, or -1 to deny. Never
     * a renderer or command fd, and never derived from a guest name. */
    int (*take_close_port)(void *user);
};

/* Instead of render_context_main in the authorized Neptune child, from
 * its process main thread. Consumes args->ctx_fd even on failure.
 * 1: clean protocol and resource close; 0: abnormal end; -1: not run.
 * A failure to join a live ring requires immediate child retirement.
 * Never recycle this child. Counts are diagnostic, not proof of visibility. */
int cwn_virgl_window(struct render_context_args *args, const struct cwn_virgl_grant *grant,
                     struct cwn_session_result *out);

#ifdef CW_NEPTUNE_DXMT
/* Same one-shot grant, but adapter must be all zero. Resolve it only after
 * the selected renderer initializes its own DXGI and D3D12 modules. */
int cwn_virgl_dxmt_window(struct render_context_args *args, const struct cwn_virgl_grant *grant,
                          struct cwn_session_result *out);
#endif

#ifdef __cplusplus
}
#endif
#endif
