/* Darwin implementation, only on the cold launch and shutdown path. */
#ifndef CW_NEPTUNE_OWNER_IO_H
#define CW_NEPTUNE_OWNER_IO_H
#include "../../core/cwn_owner.h"
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

enum { CWNO_RENDER=184, CWNO_PROOF=185, CWNO_OWNER=186, CWNO_CLOSE=187,
       CWNO_VMM_RENDER=188, CWNO_VMM_CLOSE=189 };

static inline uint64_t cwno_now(void) { return clock_gettime_nsec_np(CLOCK_MONOTONIC); }

/* Keep both endpoints out of the destination ranges. Darwin may preserve
 * CLOEXEC for a same-descriptor spawn action. No scan of other open FDs. */
static inline bool cwno_pair(int pair[2])
{
    int p[2], one=1;
    if (socketpair(AF_UNIX,SOCK_STREAM,0,p)) return false;
    for (unsigned i=0; i<2; ++i) {
        if (p[i]>=CWNO_RENDER && p[i]<=CWNO_VMM_CLOSE) {
            int copy=fcntl(p[i],F_DUPFD_CLOEXEC,CWNO_VMM_CLOSE+1);
            if (copy<0) goto fail;
            close(p[i]);
            p[i]=copy;
        }
        if (p[i]<3 || fcntl(p[i],F_SETFD,FD_CLOEXEC) ||
            setsockopt(p[i],SOL_SOCKET,SO_NOSIGPIPE,&one,sizeof one)) goto fail;
    }
    pair[0]=p[0]; pair[1]=p[1];
    return true;
fail:
    close(p[0]); close(p[1]);
    return false;
}

static inline bool cwno_stream_id(int fd, ino_t *id)
{
    struct sockaddr_un peer={0};
    struct stat st;
    int type=0, one=1;
    socklen_t len=sizeof peer, m=sizeof type;
    if (fd<3 || fstat(fd,&st) || !S_ISSOCK(st.st_mode) || !st.st_ino ||
        st.st_uid!=geteuid() || getpeername(fd,(void *)&peer,&len) ||
        peer.sun_family!=AF_UNIX || len!=sizeof(struct sockaddr) ||
        memcmp(peer.sun_path,(char[sizeof peer.sun_path]){0},sizeof peer.sun_path) ||
        getsockopt(fd,SOL_SOCKET,SO_TYPE,&type,&m) || type!=SOCK_STREAM ||
        setsockopt(fd,SOL_SOCKET,SO_NOSIGPIPE,&one,sizeof one) ||
        fcntl(fd,F_SETFD,FD_CLOEXEC)) return false;
    *id=st.st_ino;
    return true;
}

static inline bool cwno_channel(int fd, pid_t creator, ino_t *id)
{
    pid_t origin=0;
    socklen_t n=sizeof origin;
    return creator>1 && cwno_stream_id(fd,id) &&
        !getsockopt(fd,SOL_LOCAL,LOCAL_PEERPID,&origin,&n) && n==sizeof origin && origin==creator;
}

/* Each small message is the only write in its direction in this phase.
 * Never block virgl's only context dispatch thread on a stale owner. */
static inline bool cwno_send(int fd,const void *buf,size_t len)
{
    ssize_t n;
    do n=send(fd,buf,len,MSG_DONTWAIT); while (n<0 && errno==EINTR);
    return n==(ssize_t)len;
}

static inline bool cwno_receive(int fd,void *buf,size_t len,uint64_t until,bool last)
{
    uint8_t *at=buf, tail;
    for (;;) {
        uint64_t now=cwno_now();
        if (now>=until) return false;
        if (!len && !last) return true;
        ssize_t n=recv(fd,len?at:&tail,len?len:1,MSG_DONTWAIT);
        if (!n) return !len;
        if (n>0) {
            if (!len) return false;
            at+=n;
            len-=(size_t)n;
            continue;
        }
        if (errno==EINTR) continue;
        if (errno!=EAGAIN) return false;
        struct pollfd p={.fd=fd,.events=POLLIN};
        uint64_t ms=(until-now-1)/1000000+1;
        int r=poll(&p,1,ms>INT_MAX?INT_MAX:(int)ms);
        if (r<0 && errno==EINTR) continue;
        if (r<=0 || (p.revents&(POLLNVAL|POLLERR))) return false;
    }
}

static inline uint64_t cwno_deadline(const struct cwno_ticket *t)
{
    uint64_t deadline=t->created+CWNO_SELECT_NS;
    return deadline<t->plan.expires ? deadline:t->plan.expires;
}

#endif
