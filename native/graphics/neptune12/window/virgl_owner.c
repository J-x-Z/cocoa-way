/* One window in a cold Neptune VM. The application owns the render server
 * and authorizes the exact, already-spawned worker over a private stream. */
#include "render_context.h"
#include "virglrenderer.h"
#include "virgl_server.h"
#include "owner_io.h"
#if CW_NEPTUNE_BORROW_RT
#include "scene_pair.h"
#endif
#include <libproc.h>
#include <stdlib.h>

#ifndef CW_NEPTUNE_DXMT
#error "This owner requires the process-isolated DXMT worker"
#endif

enum owner_stage { NEW, SERVER, MATCHED, ROUTE, STOCK, ISSUED, CLAIMED, ATTACHED, FINISHED };

/* Darwin updates LOCAL_PEERPID as soon as the VMM writes its PROBE.
 * Bind the already checked socket to the private parent->worker proof.
 * This record never leaves the server group or replaces the sponsor ticket. */
struct worker_proof {
    struct cwno_ticket ticket;
    ino_t close_id;
};

static struct {
    enum owner_stage stage;
    struct cwno_ticket ticket;
    struct cwn_source_policy policy;
    ino_t close_id;
    bool burned;
} owner;

/* Darwin drops LOCAL_PEERPID on the last close, even while the proof is
 * buffered. Keep this one half-closed endpoint for the one-shot server. */
static int proof_hold=-1;
static void release_proof(void)
{
    if (proof_hold>=0) close(proof_hold);
}

static bool absent(int fd)
{
    return fcntl(fd,F_GETFD)<0 && errno==EBADF;
}

static bool streams(pid_t sponsor, ino_t other, bool parent)
{
    ino_t a,b;
    if (!cwno_channel(CWNO_OWNER,sponsor,&a)) return false;
    if (parent) {
        if (!cwno_channel(CWNO_CLOSE,sponsor,&b)) return false;
        owner.close_id=b;
    } else if (!cwno_stream_id(CWNO_CLOSE,&b) || b!=owner.close_id) return false;
    return a!=b && a!=other && b!=other;
}

bool cwn_virgl_owner_start(bool parent)
{
    if (owner.stage!=NEW || getuid()!=geteuid() || !getuid()) return false;
    pid_t server=getppid();
    ino_t id;
    if (parent) {
        struct cwno_plan *plan=&owner.ticket.plan;
        if (!absent(CWNO_PROOF)) { render_log("cwn: unexpected server proof"); return false; }
        if (!cwno_channel(CWNO_RENDER,server,&id)) { render_log("cwn: invalid render stream"); return false; }
        if (!streams(server,id,true)) { render_log("cwn: invalid owner streams"); return false; }
        if (!cwno_receive(CWNO_OWNER,plan,sizeof *plan,cwno_now()+3000000000ULL,false)) {
            render_log("cwn: missing plan");
            return false;
        }
        if (plan->sponsor!=(uint32_t)server || !cwno_active(plan,cwno_now())) {
            render_log("cwn: inactive plan");
            return false;
        }
        /* The sponsor may only give the socket to the VMM after this point. */
        if (!cwno_send(CWNO_OWNER,plan,sizeof *plan)) return false;
        owner.stage=SERVER;
    } else if (absent(CWNO_PROOF) && absent(CWNO_OWNER) && absent(CWNO_CLOSE)) {
        owner.stage=STOCK;
    } else {
        struct worker_proof proof;
        if (!cwno_channel(CWNO_PROOF,server,&id) ||
            !cwno_receive(CWNO_PROOF,&proof,sizeof proof,cwno_now()+3000000000ULL,true)) return false;
        struct cwno_ticket *t=&owner.ticket;
        *t=proof.ticket;
        owner.close_id=proof.close_id;
        if (!cwno_live(t,cwno_now()) || t->server!=(uint32_t)server ||
            t->worker!=(uint32_t)getpid() || !streams((pid_t)t->plan.sponsor,id,false)) return false;
        close(CWNO_PROOF);
        owner.stage=ROUTE;
    }
    return true;
}

/* Only the original full-width field can nominate a child. Burn the
 * selection on its first attempt, even if the subsequent spawn fails. */
bool cwn_virgl_owner_choose(uint32_t context,uint32_t capset,const char *name,
                            size_t size,bool neptune)
{
    if (owner.stage!=SERVER && owner.stage!=MATCHED) return false;
    owner.stage=SERVER;
    struct cwno_ticket *t=&owner.ticket;
    int match=cwno_match(&t->plan.target,name,size);
    if (!match) return true;
    if (owner.burned) return false;
    owner.burned=true;
    if (match!=1 || !context || context>INT32_MAX || capset!=7 || !neptune ||
        !cwno_active(&t->plan,cwno_now())) return false;
    t->context=context;
    owner.stage=MATCHED;
    return true;
}

/* Use the same executable for stock and approved contexts. No worker gains
 * a controller endpoint via an ambient file descriptor or path. */
int cwn_virgl_owner_spawn(pid_t *pid,const char *path,posix_spawn_file_actions_t *fa,
                          const posix_spawnattr_t *attr,char *const argv[],
                          char *const env[],int ctx)
{
    bool selected=owner.stage==MATCHED;
    if (!selected && owner.stage!=SERVER) return EINVAL;
    owner.stage=SERVER;
    char binary[PROC_PIDPATHINFO_MAXSIZE];
    short flags;
    if (!path || proc_pidpath(getpid(),binary,sizeof binary)<=0 || strcmp(path,binary) ||
        ctx<3 || (ctx>=CWNO_PROOF && ctx<=CWNO_CLOSE) ||
        posix_spawnattr_getflags(attr,&flags) || !(flags&POSIX_SPAWN_CLOEXEC_DEFAULT))
        return EINVAL;
    if (!selected) return posix_spawn(pid,path,fa,attr,argv,env);

    int proof[2];
    if (!cwno_pair(proof)) return EIO;
    /* On Darwin dup2(fd,fd) in a spawn action can retain FD_CLOEXEC.
     * Pass distinct sources and never clear the parent's close-on-exec. */
    int auth=fcntl(CWNO_OWNER,F_DUPFD_CLOEXEC,CWNO_VMM_CLOSE+1);
    int stop=fcntl(CWNO_CLOSE,F_DUPFD_CLOEXEC,CWNO_VMM_CLOSE+1);
    int rc=EINVAL;
    struct cwno_ticket *t=&owner.ticket;
    t->kind=CWNO_CANDIDATE;
    t->server=(uint32_t)getpid();
    arc4random_buf(&t->nonce,sizeof t->nonce);
    if (auth<0 || stop<0 || !t->nonce || !cwno_active(&t->plan,cwno_now()) ||
        posix_spawn_file_actions_adddup2(fa,proof[1],CWNO_PROOF) ||
        posix_spawn_file_actions_adddup2(fa,auth,CWNO_OWNER) ||
        posix_spawn_file_actions_adddup2(fa,stop,CWNO_CLOSE)) goto done;
    rc=posix_spawn(pid,path,fa,attr,argv,env);
    if (!rc) {
        t->worker=(uint32_t)*pid;
        t->created=cwno_now();
        struct worker_proof message={.ticket=*t,.close_id=owner.close_id};
        /* Never change a successful spawn status: virgl owns waitid.
         * Failed delivery means immediate EOF and denial in the worker. */
        if (cwn_virgl_display_spawned(t->context,*pid) && !atexit(release_proof) &&
            cwno_send(proof[0],&message,sizeof message) && !shutdown(proof[0],SHUT_WR)) {
            proof_hold=proof[0];
            proof[0]=-1;
        }
    }
done:
    if (auth>=0) close(auth);
    if (stop>=0) close(stop);
    if (proof[0]>=0) close(proof[0]);
    close(proof[1]);
    close(CWNO_OWNER);
    close(CWNO_CLOSE);
    return rc;
}

static bool claim(void *user,uint32_t context,uint64_t session,uint64_t generation,
                  const char *name,size_t length)
{
    struct cwno_ticket *t=&owner.ticket;
    if (owner.stage!=ISSUED || user!=t || !cwno_live(t,cwno_now()) ||
        getppid()!=(pid_t)t->server || context!=t->context ||
        session!=t->plan.session || generation!=t->plan.generation ||
        !name || length!=strlen(t->plan.target.name)) return false;
    for (size_t i=0;i<length;++i)
        if (cwno_fold((unsigned char)t->plan.target.name[i])!=cwno_fold((unsigned char)name[i]))
            return false;
    owner.stage=CLAIMED;
    return true;
}

static int take_control(void *user)
{
    if (user!=&owner.ticket || owner.stage!=CLAIMED) return -1;
    owner.stage=ATTACHED;
    return CWNO_CLOSE;
}

#if CW_NEPTUNE_BORROW_RT
/* The receiver has checked the DIRECT queue against renderer_authorize and
 * retains both sources. A resize/rebind starts a new epoch and uses copies. */
static bool allow_scene_pair(void *user,uint32_t context,uint64_t session,
                             uint64_t generation,uint32_t epoch,void *direct)
{
    const struct cwno_ticket *t=&owner.ticket;
    return owner.stage==ATTACHED && user==t && direct &&
           getpid()==(pid_t)t->worker && getppid()==(pid_t)t->server &&
           cwno_scene_pair(t,cwno_now(),context,session,generation,epoch);
}
#endif

/* virgl_window has already posted cwn_link_stop to the dedicated port. */
static void close_requested(void *user) { (void)user; }

enum cwn_virgl_route cwn_virgl_owner_route(const struct render_context_args *args,
                                          struct cwn_virgl_grant *grant)
{
    if (owner.stage==STOCK) return CWN_VIRGL_NORMAL;
    if (owner.stage!=ROUTE || !args || !grant) return CWN_VIRGL_DENY;
    owner.stage=FINISHED;
    struct cwno_ticket *t=&owner.ticket, decision;
    const struct cwno_target *target=&t->plan.target;
    const unsigned engines=VIRGL_RENDERER_NEPTUNE|VIRGL_RENDERER_VENUS;
    if (!args->valid || args->ctx_id!=t->context ||
        (args->ctx_fd>=CWNO_PROOF && args->ctx_fd<=CWNO_CLOSE) ||
        (args->init_flags&engines)!=VIRGL_RENDERER_NEPTUNE ||
        !(args->init_flags&VIRGL_RENDERER_NO_VIRGL) ||
        cwno_match(target,args->ctx_name,sizeof args->ctx_name)!=1 ||
        !cwno_live(t,cwno_now()) || !cwno_send(CWNO_OWNER,t,sizeof *t) ||
        !cwno_receive(CWNO_OWNER,&decision,sizeof decision,cwno_deadline(t),true) ||
        decision.kind!=CWNO_APPROVE) return CWN_VIRGL_DENY;
    decision.kind=CWNO_CANDIDATE;
    if (memcmp(&decision,t,sizeof decision) || !cwno_live(t,cwno_now())) return CWN_VIRGL_DENY;
    owner.stage=ISSUED;
    owner.policy=(struct cwn_source_policy){.user=t,.factory_rebind=true,
#if CW_NEPTUNE_BORROW_RT
        .allow_pair=allow_scene_pair,
#endif
        .width=target->width,.height=target->height,.resize_modes=target->modes};
    *grant=(struct cwn_virgl_grant){.context=t->context,.session=t->plan.session,
            .generation=t->plan.generation,.user=t,.sources=&owner.policy,.claim=claim,
            .request_close=close_requested,.take_close_port=take_control};
    return CWN_VIRGL_DXMT;
}

bool cwn_virgl_owner_finished(void *user,int status,const struct cwn_session_result *r)
{
    struct cwno_ticket *t=&owner.ticket;
    if (user!=t || owner.stage!=ATTACHED || !r) return false;
    owner.stage=FINISHED;
    struct cwno_report report={.kind=CWNO_END,.clean=status==1,.nonce=t->nonce,.last=r->last,
        .copied=r->sources.copied,.borrowed={r->sources.borrowed[0],r->sources.borrowed[1]},
        .submitted=r->display.submitted,.gpu_completed=r->display.gpu_completed,
        .ca_returned=r->display.ca_returned,.ca_positive=r->display.ca_positive};
    report.clean=cwno_drained(t,&report);
    bool sent=cwno_send(CWNO_OWNER,&report,sizeof report);
    close(CWNO_OWNER);
    return sent && report.clean;
}
