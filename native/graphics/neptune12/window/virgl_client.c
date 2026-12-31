/* Preserve the owner's original selection point and the only destroy site.
 * Never select by the worker's truncated copy of the name. */
#include "virgl_child.h"
#define render_worker_destroy cwn_virgl_worker_destroy
#include "render_worker.h"
#define render_worker_create(...) \
    (CWN_VIRGL_OWNER_CHOOSE(req->ctx_id,req->capset_id,req->ctx_name,sizeof req->ctx_name, \
        (client->init_flags & VIRGL_RENDERER_NEPTUNE) && \
        (ctx_args.init_flags & (VIRGL_RENDERER_VENUS | VIRGL_RENDERER_NEPTUNE)) == VIRGL_RENDERER_NEPTUNE) \
        ? render_worker_create(__VA_ARGS__) : NULL)
#ifdef CWN_TRACK_EXIT
static _Thread_local bool cwn_control_drained, cwn_control_failed;

bool cwn_virgl_client_drained(void)
{
    return cwn_control_drained && !cwn_control_failed;
}
#endif
#include CWN_RENDER_CLIENT_SOURCE
#undef render_worker_create
#undef render_worker_destroy
