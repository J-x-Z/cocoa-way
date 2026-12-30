/* The NPT queue retires unready fences after its device-loss deadline.
 * Keep a potentially hours-long, idle UI subscription off those rings. */
#include "close_link.h"
#include "../../core/cwn_close.h"
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#if CWN_LINK_GATE
#include <stdatomic.h>
#endif
#include <stdlib.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

struct cwn_close_link {
    int fd, wake[2];
    pthread_t thread;
    uint64_t session, generation;
    bool acknowledged;
#if CWN_LINK_GATE
    uint32_t context;
    int cancel_fd;
    atomic_bool handed_off;
#endif
};

#if CWN_LINK_GATE
enum { LINK_ATTACHED=2 };
#endif

static bool exchange(struct cwn_close_link *link)
{
    struct pollfd events[]={
        {.fd=link->wake[0],.events=POLLIN},
        {.fd=link->fd,.events=POLLIN},
#if CWN_LINK_GATE
        {.fd=-1,.events=POLLIN},
#endif
    };
    uint8_t packet[CWNC_SIZE];
    size_t count=0;
    bool escape=false, sent=false;
    uint64_t nonce=0, deadline=0;
#if CWN_LINK_GATE
    bool pending_stop=false;
    /* One budget for attach + PROBE, then one for the first renderer RPC + LISTEN.
     * Neither trickling bytes nor early close may extend a deadline. */
    events[1].fd=-1;
    uint64_t probe=0, startup=clock_gettime_nsec_np(CLOCK_MONOTONIC)+10000000000ull;
#endif
    for (;;) {
        int timeout=-1;
        uint64_t until=deadline;
#if CWN_LINK_GATE
        if (startup && (!until || startup<until)) until=startup;
#endif
        if (until) {
            uint64_t now=clock_gettime_nsec_np(CLOCK_MONOTONIC);
            if (now>=until) return false;
            timeout=(int)((until-now+999999)/1000000);
        }
        int n=poll(events,sizeof events/sizeof *events,timeout);
        if (n<0 && errno==EINTR) continue;
        if (n<=0) return false;
#if CWN_LINK_GATE
        if (until && clock_gettime_nsec_np(CLOCK_MONOTONIC)>=until) return false;
#endif
        if (events[0].revents) {
            uint8_t signal;
            if (read(events[0].fd,&signal,1)!=1 || !signal) return false;
#if CWN_LINK_GATE
            if (signal==LINK_ATTACHED) {
                if (events[1].fd>=0) return false;
                events[1].fd=link->fd;
                continue;
            }
#endif
#if CWN_LINK_GATE
            /* Send a queued stop after LISTEN; a slow pipeline is not a stale ACK. */
            pending_stop=true;
#else
            if (!deadline) deadline=clock_gettime_nsec_np(CLOCK_MONOTONIC)+5000000000ull;
#endif
        }
        if (events[1].revents) {
            uint8_t chunk[2*CWNC_SIZE+2];
            ssize_t used=recv(link->fd,chunk,sizeof chunk,0);
            if (used<0 && (errno==EINTR || errno==EAGAIN)) continue;
            if (used<=0) return false;
            for (ssize_t i=0;i<used;i++) {
                uint8_t v=chunk[i];
                if (count==CWNC_SIZE)
                    return sent && v==0xff && i+1==used; /* device close, not stream EOF */
                if (escape) {
                    if (v>1) return false;
                    v+=0xfe;
                    escape=false;
                } else if (v==0xfe) {
                    escape=true;
                    continue;
                } else if (v==0xff) return false;
                packet[count++]=v;
                if (count!=CWNC_SIZE) continue;
#if CWN_LINK_GATE
                if (!probe) {
                    probe=cwnc_u64(packet+24);
                    if (i+1!=used || (events[1].revents & (POLLHUP|POLLERR)) ||
                        !cwnc_match(packet,CWNC_PROBE,link->context,1,probe) ||
                        !cwnc_pack(packet,CWNC_READY,link->session,link->generation,probe) ||
                        send(link->fd,packet,sizeof packet,0)!=(ssize_t)sizeof packet)
                        return false;
                    events[2].fd=link->cancel_fd;
                    startup=clock_gettime_nsec_np(CLOCK_MONOTONIC)+30000000000ull;
                    count=0;
                    continue;
                }
#endif
                if (!sent) nonce=cwnc_u64(packet+24);
                if (!cwnc_match(packet,sent ? CWNC_ACK : CWNC_LISTEN,
                                link->session,link->generation,nonce)) return false;
#if CWN_LINK_GATE
                if (!atomic_load(&link->handed_off) || nonce==probe) return false;
                startup=0;
#endif
            }
        }
#if CWN_LINK_GATE
        if (events[2].revents) {
            /* The renderer is still inside CTX_INIT. Don't consume data or
             * attached descriptors; transfer the first RPC to virgl once. */
            if (events[2].revents!=POLLIN) return false;
            events[2].fd=-1;
            const uint8_t grant=1;
            atomic_store(&link->handed_off,true);
            ssize_t n;
            do n=write(link->wake[0],&grant,1); while (n<0 && errno==EINTR);
            if (n!=1) {
                atomic_store(&link->handed_off,false);
                return false;
            }
        }
        if (pending_stop && nonce && !deadline)
            deadline=clock_gettime_nsec_np(CLOCK_MONOTONIC)+5000000000ull;
#endif
        if (deadline && nonce && !sent) {
            if (!cwnc_pack(packet,CWNC_STOP,link->session,link->generation,nonce) ||
                send(link->fd,packet,sizeof packet,0)!=(ssize_t)sizeof packet) return false;
            sent=true;
            count=0;
        }
    }
}

static void *service(void *context)
{
    struct cwn_close_link *link=context;
    link->acknowledged=exchange(link);
    if (!link->acknowledged) shutdown(link->fd,SHUT_RDWR);
#if CWN_LINK_GATE
    /* Cancel only while there can be no in-flight graphics operation.
     * After handoff, stale or missing control ACKs must not lose fences. */
    if (!atomic_load(&link->handed_off)) shutdown(link->cancel_fd,SHUT_RDWR);
    shutdown(link->wake[0],SHUT_WR);
    close(link->cancel_fd);
#endif
    return NULL;
}

static bool prepare(int fd)
{
    int flags=fcntl(fd,F_GETFL);
    return flags>=0 && !fcntl(fd,F_SETFD,FD_CLOEXEC) && !fcntl(fd,F_SETFL,flags|O_NONBLOCK);
}

#if CWN_LINK_GATE
struct cwn_close_link *cwn_link_open_gated(int fd, uint64_t session, uint64_t generation,
                                           uint32_t context, int ctx_fd)
#else
struct cwn_close_link *cwn_link_open(int fd, uint64_t session, uint64_t generation)
#endif
{
    struct sockaddr_storage peer;
    int type, one=1;
    socklen_t size=sizeof type, length=sizeof peer;
    if (fd<0) return NULL;
    if (!session || !generation || getsockopt(fd,SOL_SOCKET,SO_TYPE,&type,&size) ||
        type!=SOCK_STREAM || getpeername(fd,(struct sockaddr *)&peer,&length) ||
        peer.ss_family!=AF_UNIX || setsockopt(fd,SOL_SOCKET,SO_NOSIGPIPE,&one,sizeof one) ||
        !prepare(fd)) goto reject;
    struct cwn_close_link *link=calloc(1,sizeof *link);
    if (!link) goto reject;
    link->fd=fd;
    link->session=session;
    link->generation=generation;
#if CWN_LINK_GATE
    link->context=context;
    atomic_init(&link->handed_off,false);
    if (!context || ctx_fd<0 || fd==ctx_fd ||
        (link->cancel_fd=fcntl(ctx_fd,F_DUPFD_CLOEXEC,0))<0) {
        free(link);
        goto reject;
    }
    if (!socketpair(AF_UNIX,SOCK_STREAM,0,link->wake)) {
#else
    if (!pipe(link->wake)) {
#endif
        if (prepare(link->wake[0]) && prepare(link->wake[1]) &&
            !pthread_create(&link->thread,NULL,service,link)) return link;
        close(link->wake[0]);
        close(link->wake[1]);
    }
#if CWN_LINK_GATE
    close(link->cancel_fd);
#endif
    free(link);
reject:
    close(fd);
    return NULL;
}

/* At most one notification per caller (attach, UI, ring, finish).
 * The read end remains alive through the join, including on early failure. */
static void notify(struct cwn_close_link *link, uint8_t signal)
{
    ssize_t n;
    do n=write(link->wake[1],&signal,1); while (n<0 && errno==EINTR);
    if (n!=1) shutdown(link->fd,SHUT_RDWR);
}

void cwn_link_stop(void *cookie)
{
    if (cookie) notify(cookie,1);
}

#if CWN_LINK_GATE
void cwn_link_attached(struct cwn_close_link *link)
{
    notify(link,LINK_ATTACHED);
    /* Only this one-time handoff waits. A failed exchange shuts down
     * the context and the reverse half of the wake socket together. */
    struct pollfd gate={.fd=link->wake[1],.events=POLLIN};
    int rc;
    do rc=poll(&gate,1,-1); while (rc<0 && errno==EINTR);
    if (rc==1 && (gate.revents & POLLIN)) {
        uint8_t grant=0;
        ssize_t n;
        do n=read(gate.fd,&grant,1); while (n<0 && errno==EINTR);
        if (n==1 && grant==1) return;
    }
    shutdown(link->fd,SHUT_RDWR);
}

void cwn_link_retire(struct cwn_close_link *link)
{
    /* Disable any outstanding READY before handing back the binding.
     * A live close exchange still needs its ACK and device-close byte. */
    if (!atomic_load(&link->handed_off)) shutdown(link->fd,SHUT_RDWR);
}
#endif

bool cwn_link_finish(struct cwn_close_link *link, bool drained)
{
    if (!link) return drained;
    notify(link,drained);
    if (pthread_join(link->thread,NULL)) return false; /* never free active storage */
    bool ok=drained && link->acknowledged;
    close(link->fd);
    close(link->wake[0]);
    close(link->wake[1]);
    free(link);
    return ok;
}
