/* Keep virgl's actual worker record, spawn attributes and sole reaper. */
#include "virgl_child.h"
#ifdef CWN_TRACK_EXIT
/* The broker supplies the actual executable. An absent path must fail the
 * owner's identity check, never fall back to the virgl build prefix. */
#undef RENDER_SERVER_EXEC_PATH
#define RENDER_SERVER_EXEC_PATH ""
struct render_worker;
static void cwn_child_reaped(struct render_worker *, bool);
#endif
#define posix_spawn(p,path,fa,at,av,env) \
    CWN_VIRGL_OWNER_SPAWN(p,path,fa,at,av,env,ctx_args->ctx_fd)
#define render_worker_create cwn_create_now
#include "virgl_retire.c"
#undef render_worker_create
#undef posix_spawn

/* Keep the mark on virgl's allocation, not in a PID table. A child may
 * already have been reaped (and its PID reused) when DESTROY arrives. */
struct cwn_worker_data {
    struct render_context_args args;
    unsigned char display;
};

struct cwn_spawning {
    uint32_t context;
    pid_t pid;
};

static _Thread_local struct cwn_spawning *spawning;
static _Thread_local pid_t retiring;

#ifdef CWN_TRACK_EXIT
/* Only the creating dispatch thread enters the jail reaper. Keep the
 * display tag on the allocation through destroy and until waitid. */
static _Thread_local bool saw_display, failed_display;
static _Thread_local unsigned display_pending;

static void cwn_child_reaped(struct render_worker *w, bool clean)
{
    if (!w->thread_data[offsetof(struct cwn_worker_data,display)]) return;
    if (!clean || !display_pending) failed_display=true;
    if (display_pending) --display_pending;
}

bool cwn_virgl_displays_joined(void)
{
    return saw_display && !display_pending && !failed_display;
}
#endif

bool cwn_virgl_display_spawned(uint32_t context, pid_t pid)
{
    if (!spawning || !context || spawning->context!=context || pid<=0 || spawning->pid)
        return false;
    spawning->pid=pid;
    return true;
}

struct render_worker *render_worker_create(struct render_worker_jail *jail,
        int (*thread_func)(void *), void *data, size_t size)
{
    if (!data || size!=sizeof(struct render_context_args)) return NULL;
    struct cwn_worker_data record={0};
    memcpy(&record.args,data,size);
    const uint32_t backends=VIRGL_RENDERER_VENUS | VIRGL_RENDERER_NEPTUNE;
    struct cwn_spawning slot={0};
    if (record.args.valid && (record.args.init_flags & backends)==VIRGL_RENDERER_NEPTUNE)
        slot.context=record.args.ctx_id;

    struct cwn_spawning *outer=spawning;
    spawning=&slot;
    struct render_worker *w=cwn_create_now(jail,thread_func,&record,sizeof record);
    spawning=outer;
    if (w && slot.pid>0 && w->pid==slot.pid) {
        w->thread_data[offsetof(struct cwn_worker_data,display)]=1;
#ifdef CWN_TRACK_EXIT
        saw_display=true;
        ++display_pending;
#endif
    }
    return w;
}

/* virgl_retire.c asks synchronously, before it can enter the jail reaper.
 * The PID is only a check within this exact destroy call. */
bool cwn_take_display_child(pid_t pid)
{
    bool match=pid>0 && retiring==pid;
    retiring=0;
    return match;
}

void cwn_virgl_worker_destroy(struct render_worker_jail *jail, struct render_worker *w)
{
    char *mark=&w->thread_data[offsetof(struct cwn_worker_data,display)];
    retiring=*mark ? w->pid : 0;
#ifndef CWN_TRACK_EXIT
    *mark=0;
#endif
    render_worker_destroy(jail,w);
    retiring=0; /* w may have been freed */
}
