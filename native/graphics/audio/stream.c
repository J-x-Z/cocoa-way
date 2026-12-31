#include "stream.h"
#include "output.h"
#include "../core/pcm.h"

#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <poll.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

typedef struct {
    int source, stop[2];
    pthread_t worker;
    cw_output *output;
    uint64_t stream, written, streams, packets, accepted, busy, rejected, lost, completed;
    uint32_t seq, dropped;
    int unavailable, io;
} Reader;

static void consume(Reader *r, const cw_pcm_packet *p)
{
    // Only one writer owns the port. A new ALSA playback requires a new
    // monotonic epoch; neither guest timestamp is a host deadline.
    int first=p->stream>r->stream;
    if (first ? p->seq!=0 : p->stream!=r->stream || p->seq!=r->seq ||
                p->write_ns<r->written || p->dropped<r->dropped) {
        ++r->rejected;
        return;
    }
    r->streams+=first;
    r->lost+=p->dropped-(first ? 0 : r->dropped);
    r->stream=p->stream;
    r->written=p->write_ns;
    r->seq=p->seq+1;
    r->dropped=p->dropped;
    ++r->packets;
    if (r->unavailable) return;
    if (!r->output) r->output=cw_output_open();
    int queued=r->output ? cw_output_push(r->output,p->samples,p->frames) : -1;
    if (!queued) {
        // Absorb one late device callback, never wait behind newer audio.
        struct pollfd fds[2]={{r->source,POLLIN,0},{r->stop[0],POLLIN,0}};
        if (poll(fds,2,0)==0)
            queued=cw_output_retry(r->output,p->samples,p->frames);
    }
    if (queued<0) r->unavailable=1;
    else if (!queued) r->busy+=p->frames;
    else r->accepted+=p->frames;
}

// A writer can close with a partial tail. Keep at most one packet and
// resume only at a validated header; never reinterpret bytes as samples.
static size_t recover(unsigned char *raw)
{
    const uint32_t marker=CW_PCM_MAGIC;
    size_t i=1;
    for (;i+sizeof marker<=sizeof(cw_pcm_packet);++i)
        if (!memcmp(raw+i,&marker,sizeof marker)) break;
    size_t left=sizeof(cw_pcm_packet)-i;
    memmove(raw,raw+i,left);
    return left;
}

static void *receive(void *arg)
{
    Reader *r=arg;
    struct pollfd fds[2]={{r->source,POLLIN,0},{r->stop[0],POLLIN,0}};
    /* Keep device initialization off both the VM and display queues.
     * If no route existed at boot, retry once on the first valid packet. */
    r->output=cw_output_open();
    cw_pcm_packet packet;
    unsigned char *raw=(unsigned char *)&packet;
    size_t used=0;
    for (;;) {
        int n=poll(fds,2,-1);
        if (n<0 && errno==EINTR) continue;
        if (n<0 || (fds[0].revents&POLLNVAL)) { r->io=1; break; }
        if (fds[1].revents) break;
        ssize_t count=recv(r->source,raw+used,sizeof packet-used,MSG_DONTWAIT);
        if (count==0) break;
        if (count<0) {
            if (errno==EINTR || (errno==EAGAIN && !(fds[0].revents&(POLLERR|POLLHUP)))) continue;
            r->io=1;
            break;
        }
        used+=(size_t)count;
        if (used!=sizeof packet) continue;
        if (cw_pcm_validate_v4(&packet,sizeof packet)) {
            consume(r,&packet);
            used=0;
        } else {
            ++r->rejected;
            used=recover(raw);
        }
    }
    if (used) ++r->rejected;
    cw_output_close(r->output,&r->completed);
    return NULL;
}

void *cw_pcm_start(int fd)
{
    Reader *r=calloc(1,sizeof *r);
    if (!r) return NULL;
    if (pipe(r->stop)) { free(r); return NULL; }
    r->source=fcntl(fd,F_DUPFD_CLOEXEC,3);
    if (r->source<0 || fcntl(r->stop[0],F_SETFD,FD_CLOEXEC)<0 ||
        fcntl(r->stop[1],F_SETFD,FD_CLOEXEC)<0 ||
        pthread_create(&r->worker,NULL,receive,r)) {
        if (r->source>=0) close(r->source);
        close(r->stop[0]);
        close(r->stop[1]);
        free(r);
        return NULL;
    }
    return r;
}

void cw_pcm_finish(void *token)
{
    Reader *r=token;
    if (!r) return;
    close(r->stop[1]);
    pthread_join(r->worker,NULL);
    close(r->stop[0]);
    close(r->source);
    fprintf(stderr,"CW_PCM_V4 streams=%"PRIu64" packets=%"PRIu64" accepted=%"PRIu64
            " completed=%"PRIu64" busy=%"PRIu64" rejected=%"PRIu64" lost=%"PRIu64
            " unavailable=%d io=%d\n",r->streams,r->packets,r->accepted,r->completed,
            r->busy,r->rejected,r->lost,r->unavailable,r->io);
    free(r);
}
