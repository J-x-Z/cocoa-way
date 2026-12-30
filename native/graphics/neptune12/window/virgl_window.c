/* This TU replaces npt_renderer.c in the process server only. Bind at
 * context creation, not in the hot command or fence dispatch paths. */
#include "npt_common.h"
#include "npt_context.h"
#ifdef CW_NEPTUNE_DXMT
#include "npt_library.h"
#endif
#include "render_context.h"
#include "virgl_window.h"
#include "session_owner.h"
#include "close_link.h"
#include <pthread.h>
#include <unistd.h>

#if !defined(ENABLE_NEPTUNE) || !defined(ENABLE_RENDER_SERVER_WORKER_PROCESS)
#error "The CWN window requires an isolated Neptune worker"
#endif

struct child_window {
    struct render_context_args args;
    struct cwn_virgl_grant grant;
    struct cwn_session_result result;
    cwn_display **display;
    struct cwn_session *binding;
    struct cwn_close_link *control;
    bool started, attempted, finished, renderer_dxmt;
};

/* render_context_main calls create and both destruction routes from
 * the same control thread. The fence thread never owns the binding. */
static _Thread_local struct child_window *worker;
static atomic_bool selected;

static struct npt_context *create_bound(uint32_t id,
        npt_renderer_retire_fence_callback_type retire, size_t len, const char *name)
{
    if (!atomic_load(&selected)) return npt_context_create(id,retire,len,name);
    struct child_window *w=worker;
    if (!w || w->attempted) return NULL;
    w->attempted=true;
    const struct cwn_virgl_grant *g=&w->grant;
    if (id!=g->context || !name || len!=strlen(w->args.ctx_name) ||
        memcmp(name,w->args.ctx_name,len)) return NULL;

    struct cwn_adapter adapter=g->adapter;
#ifdef CW_NEPTUNE_DXMT
    if (w->renderer_dxmt) {
        /* The renderer owns the modules from init through context destruction.
         * Do not open a second DXGI module before the parent grants the child. */
        const struct npt_d3d_library *lib=npt_renderer_get_library();
        if (!lib || lib->backend!=NPT_BACKEND_DXMT || !lib->dxgi_module ||
            !lib->d3d12_module || !lib->pfn_D3D12CreateDevice) return NULL;
        adapter=cwn_dxmt_adapter(lib->dxgi_module);
    }
#endif
    struct npt_context *ctx=npt_context_create(id,retire,len,name);
    if (!ctx) return NULL;
    if (ctx->ctx_id==id && ctx->debug_name && strlen(ctx->debug_name)==len &&
        !memcmp(ctx->debug_name,name,len))
        w->binding=cwn_session_attach(ctx,id,g->session,g->generation,&adapter,
                                      w->display,g->sources);
    if (!w->binding) {
        npt_context_destroy(ctx);
        return NULL;
    }
#if CWN_LINK_GATE
    if (w->control) cwn_link_attached(w->control);
#endif
    return ctx;
}

static void destroy_bound(struct npt_context *ctx)
{
    if (!atomic_load(&selected)) {
        npt_context_destroy(ctx);
        return;
    }
    struct child_window *w=worker;
    /* A failed join forbids continuing into library unload or recycling
     * a still-live queue. This code runs only in the selected child. */
    if (!w || !ctx || cwn_session_owned_context(w->binding)!=ctx) _Exit(70);
#if CWN_LINK_GATE
    if (w->control) cwn_link_retire(w->control);
#endif
    int rc=cwn_session_finish(&w->binding,&w->result);
    if (rc<0) _Exit(70);
    w->finished=rc==1;
}

#define npt_context_create create_bound
#define npt_context_destroy destroy_bound
#include CWN_NPT_RENDERER_SOURCE
#undef npt_context_destroy
#undef npt_context_create

static int serve(void *user, cwn_display **display)
{
    struct child_window *w=user;
    w->started=true;
    w->display=display;
    worker=w;
    bool ok=render_context_main(&w->args);
    worker=NULL;
    if (w->binding) _Exit(70);
    return ok && w->finished ? 0 : 1;
}

static void close_request(void *user)
{
    struct child_window *w=user;
    cwn_link_stop(w->control);
    w->grant.request_close(w->grant.user);
}

static int run_window(struct render_context_args *args, const struct cwn_virgl_grant *grant,
                      struct cwn_session_result *out, bool renderer_dxmt)
{
    if (out) *out=(struct cwn_session_result){0};
    if (!args || args->ctx_fd<0) return -1;
    struct child_window w={.args=*args,.renderer_dxmt=renderer_dxmt};
    args->ctx_fd=-1;
    int rc=-1;
    const uint32_t engines=VIRGL_RENDERER_NEPTUNE|VIRGL_RENDERER_VENUS;
    size_t len=strnlen(w.args.ctx_name,sizeof w.args.ctx_name);
    if (!pthread_main_np() || !w.args.valid || !len || len==sizeof w.args.ctx_name ||
        !(w.args.init_flags & VIRGL_RENDERER_NO_VIRGL) ||
        (w.args.init_flags & engines)!=VIRGL_RENDERER_NEPTUNE ||
        !grant || !grant->context || grant->context!=w.args.ctx_id ||
        !grant->session || !grant->generation || !grant->claim || !grant->request_close ||
        !cwn_session_policy_valid(grant->sources) ||
        (grant->take_close_port && grant->sources &&
         (grant->sources->fixed_frames || grant->sources->terminal))) goto done;
    if (renderer_dxmt) {
        if (grant->adapter.user || grant->adapter.acquire || grant->adapter.drop) goto done;
    } else if (!grant->adapter.acquire || !grant->adapter.drop) goto done;

    w.grant=*grant;
    struct cwn_source_policy policy={0};
    if (grant->sources) {
        policy=*grant->sources;
        w.grant.sources=&policy;
    }
    if (atomic_exchange(&selected,true) ||
        !w.grant.claim(w.grant.user,w.grant.context,w.grant.session,
                       w.grant.generation,w.args.ctx_name,len)) goto done;
    if (grant->take_close_port) {
        int fd=grant->take_close_port(grant->user);
        if (fd==w.args.ctx_fd) goto done;
#if CWN_LINK_GATE
        w.control=cwn_link_open_gated(fd,grant->session,grant->generation,
                                      grant->context,w.args.ctx_fd);
#else
        w.control=cwn_link_open(fd,grant->session,grant->generation);
#endif
        if (!w.control) goto done;
        if (!policy.user) policy.user=&w;
        policy.terminal=cwn_link_stop;
        policy.terminal_cookie=w.control;
        w.grant.sources=&policy;
    }
    rc=cwn_window_run(policy.width ? policy.width : CWN_WIDTH,
                      policy.height ? policy.height : CWN_HEIGHT,serve,close_request,&w);
done:
    if (!cwn_link_finish(w.control,rc==0 && w.finished)) rc=-1;
    if (!w.started) {
        close(w.args.ctx_fd);
        return -1;
    }
    if (out) *out=w.result;
    return rc==0 && w.finished;
}

int cwn_virgl_window(struct render_context_args *args, const struct cwn_virgl_grant *grant,
                     struct cwn_session_result *out)
{
    return run_window(args,grant,out,false);
}

#ifdef CW_NEPTUNE_DXMT
int cwn_virgl_dxmt_window(struct render_context_args *args, const struct cwn_virgl_grant *grant,
                          struct cwn_session_result *out)
{
    return run_window(args,grant,out,true);
}
#endif
