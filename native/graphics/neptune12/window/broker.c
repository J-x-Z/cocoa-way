#include "broker.h"
#include "owner_io.h"
#include <libproc.h>
#include <signal.h>
#include <spawn.h>
#include <sys/wait.h>
#include <stdio.h>
#include <stdlib.h>

struct cwno_broker {
    enum { READY, DECIDING, ACTIVE, DONE } stage;
    pid_t server;
    int fd;
    struct cwno_plan plan;
    struct cwno_ticket pending;
};

static bool canonical(const char *s,bool dir)
{
    struct stat st;
    char path[PATH_MAX];
    return s && *s=='/' && realpath(s,path) && !strcmp(path,s) && !lstat(path,&st) &&
           (dir ? (S_ISDIR(st.st_mode) && st.st_uid==geteuid() && !(st.st_mode&0077)) :
                  S_ISREG(st.st_mode));
}

static bool variable(char *p,size_t n,const char *key,const char *value)
{
    int count=snprintf(p,n,"%s=%s",key,value);
    return count>0 && (size_t)count<n;
}

static bool launch(const struct cwno_bundle *b,int gpu,int control,int owner,pid_t *pid)
{
    char server[PATH_MAX+64],dxgi[PATH_MAX+64],d11[PATH_MAX+64],d12[PATH_MAX+64],
         tmp[PATH_MAX+64];
    if (!variable(server,sizeof server,"RENDER_SERVER_EXEC_PATH",b->server) ||
        !variable(dxgi,sizeof dxgi,"NPT_DXGI_LIBRARY_PATH",b->dxmt) ||
        !variable(d11,sizeof d11,"NPT_D3D11_LIBRARY_PATH",b->dxmt) ||
        !variable(d12,sizeof d12,"NPT_D3D12_LIBRARY_PATH",b->d3d12) ||
        !variable(tmp,sizeof tmp,"TMPDIR",b->temporary)) return false;
    char *env[]={server,dxgi,d11,d12,tmp,"PATH=/usr/bin:/bin","NPT_BACKEND=dxmt",
                 "VKD3D_DEBUG=err","MVK_CONFIG_LOG_LEVEL=1",NULL};
    char *args[]={(char *)b->server,"--socket-fd","184",NULL};
    posix_spawn_file_actions_t fa;
    posix_spawnattr_t attr;
    if (posix_spawnattr_init(&attr)) return false;
    bool ok=false;
    if (!posix_spawn_file_actions_init(&fa)) {
        /* Keep unrelated terminal children out of teardown. The renderer
         * and its workers form a group named by our direct child. */
        ok=!posix_spawnattr_setflags(&attr,POSIX_SPAWN_CLOEXEC_DEFAULT|POSIX_SPAWN_SETPGROUP) &&
           !posix_spawnattr_setpgroup(&attr,0) &&
           !posix_spawn_file_actions_addchdir_np(&fa,b->temporary) &&
           !posix_spawn_file_actions_addopen(&fa,0,"/dev/null",O_RDONLY,0) &&
           !posix_spawn_file_actions_addopen(&fa,1,"/dev/null",O_WRONLY,0) &&
           !posix_spawn_file_actions_addinherit_np(&fa,2) &&
           !posix_spawn_file_actions_adddup2(&fa,gpu,CWNO_RENDER) &&
           !posix_spawn_file_actions_adddup2(&fa,control,CWNO_CLOSE) &&
           !posix_spawn_file_actions_adddup2(&fa,owner,CWNO_OWNER) &&
           !posix_spawn(pid,b->server,&fa,&attr,args,env);
        posix_spawn_file_actions_destroy(&fa);
    }
    posix_spawnattr_destroy(&attr);
    return ok;
}

struct cwno_broker *cwno_start(const struct cwno_bundle *b,const struct cwno_target *target,
                              pid_t *pid,int *render,int *control)
{
    if (!pid || !render || !control || render==control) return NULL;
    *pid=-1; *render=-1; *control=-1;
    if (!b || getuid()!=geteuid() || !getuid() || !cwno_target_valid(target) ||
        !canonical(b->server,false) || !canonical(b->dxmt,false) ||
        !canonical(b->d3d12,false) || !canonical(b->temporary,true)) return NULL;
    struct cwno_broker *s=calloc(1,sizeof *s);
    if (!s) return NULL;
    s->fd=-1;
    s->plan=(struct cwno_plan){.magic=CWNO_MAGIC,.sponsor=(uint32_t)getpid(),
        .target=*target,.expires=cwno_now()+CWNO_ARM_NS};
    arc4random_buf(&s->plan.session,sizeof s->plan.session);
    arc4random_buf(&s->plan.generation,sizeof s->plan.generation);
    int gpu[2]={-1,-1},stop[2]={-1,-1},auth[2]={-1,-1};
    bool ok=cwno_active(&s->plan,cwno_now()) && cwno_pair(gpu) && cwno_pair(stop) &&
            cwno_pair(auth) &&
            cwno_send(auth[0],&s->plan,sizeof s->plan) &&
            launch(b,gpu[1],stop[1],auth[1],&s->server);
    if (gpu[1]>=0) close(gpu[1]);
    if (stop[1]>=0) close(stop[1]);
    if (auth[1]>=0) close(auth[1]);
    if (ok) {
        /* Darwin can report the VMM as LOCAL_PEERPID as soon as its first
         * renderer packet arrives. Hold both endpoints until the server has
         * checked the sponsor and echoed this exact cold-start plan. */
        struct cwno_plan ready;
        ok=cwno_receive(auth[0],&ready,sizeof ready,cwno_now()+3000000000ULL,false) &&
           !memcmp(&ready,&s->plan,sizeof ready) && cwno_active(&ready,cwno_now()) &&
           getpgid(s->server)==s->server;
        if (!ok) {
            /* No renderer packet has left this process: no workers exist. */
            pid_t child;
            do child=waitpid(s->server,NULL,WNOHANG); while (child<0 && errno==EINTR);
            if (!child) {
                kill(s->server,SIGKILL);
                while (waitpid(s->server,NULL,0)<0 && errno==EINTR) {}
            }
        }
    }
    if (!ok) {
        if (gpu[0]>=0) close(gpu[0]);
        if (stop[0]>=0) close(stop[0]);
        if (auth[0]>=0) close(auth[0]);
        free(s);
        return NULL;
    }
    s->fd=auth[0];
    *pid=s->server; *render=gpu[0]; *control=stop[0];
    return s;
}

int cwno_watch(const struct cwno_broker *s)
{
    return s && (s->stage==READY || s->stage==ACTIVE) ? s->fd : -1;
}

static bool related(pid_t pid,pid_t parent)
{
    struct proc_bsdinfo p;
    return proc_pidinfo(pid,PROC_PIDTBSDINFO,0,&p,sizeof p)==sizeof p &&
        p.pbi_pid==(uint32_t)pid && p.pbi_ppid==(uint32_t)parent && p.pbi_uid==geteuid();
}

static bool current(const struct cwno_broker *s)
{
    return cwno_live(&s->pending,cwno_now()) &&
        s->plan.sponsor==(uint32_t)getpid() && !memcmp(&s->plan,&s->pending.plan,sizeof s->plan) &&
        s->pending.server==(uint32_t)s->server && related(s->server,getpid()) &&
        getpgid(s->server)==s->server && getpgid((pid_t)s->pending.worker)==s->server &&
        related((pid_t)s->pending.worker,s->server);
}

bool cwno_candidate(struct cwno_broker *s,struct cwno_ticket *ticket)
{
    if (!s || !ticket || s->stage!=READY) return false;
    s->stage=DONE;
    if (!cwno_receive(s->fd,&s->pending,sizeof s->pending,cwno_now()+1000000000ULL,false) ||
        !current(s)) {
        shutdown(s->fd,SHUT_RDWR);
        return false;
    }
    *ticket=s->pending;
    s->stage=DECIDING;
    return true;
}

bool cwno_decide(struct cwno_broker *s,const struct cwno_ticket *ticket,bool allow)
{
    if (!s || s->stage!=DECIDING) return false;
    s->stage=DONE;
    if (allow && ticket && !memcmp(ticket,&s->pending,sizeof *ticket) && current(s)) {
        struct cwno_ticket answer=s->pending;
        answer.kind=CWNO_APPROVE;
        if (cwno_send(s->fd,&answer,sizeof answer) && !shutdown(s->fd,SHUT_WR)) {
            s->stage=ACTIVE;
            return true;
        }
    }
    shutdown(s->fd,SHUT_RDWR);
    return false;
}

bool cwno_collect(struct cwno_broker *s,struct cwno_report *result)
{
    if (!s || !result || s->stage!=ACTIVE) return false;
    s->stage=DONE;
    struct cwno_report r;
    *result=(struct cwno_report){0};
    if (!cwno_receive(s->fd,&r,sizeof r,cwno_now()+1000000000ULL,true) ||
        r.kind!=CWNO_END || r.nonce!=s->pending.nonce) return false;
    *result=r;
    return cwno_drained(&s->pending,&r);
}

void cwno_dispose(struct cwno_broker **ref)
{
    if (!ref || !*ref) return;
    struct cwno_broker *s=*ref;
    *ref=NULL;
    close(s->fd);
    free(s);
}
