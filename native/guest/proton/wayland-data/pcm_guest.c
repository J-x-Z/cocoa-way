/* Output-only ALSA ioplug for the private AArch64 Linux guest. */
#include "pcm.h"

/* The pinned ALSA SDK header needs these LP64 declarations, not a host sysroot. */
typedef struct _snd_pcm snd_pcm_t;
typedef struct _snd_config snd_config_t;
typedef struct _snd_pcm_hw_params snd_pcm_hw_params_t;
typedef struct _snd_pcm_sw_params snd_pcm_sw_params_t;
typedef struct _snd_output snd_output_t;
typedef struct _snd_pcm_chmap_query snd_pcm_chmap_query_t;
typedef struct _snd_pcm_chmap snd_pcm_chmap_t;
typedef int snd_pcm_stream_t, snd_pcm_state_t, snd_pcm_access_t, snd_pcm_format_t;
typedef long snd_pcm_sframes_t;
typedef unsigned long snd_pcm_uframes_t;
typedef struct { void *addr; unsigned first, step; } snd_pcm_channel_area_t;
struct pollfd { int fd; short events, revents; };
#define ALSA_LIBRARY_BUILD
#include "pcm_ioplug.h"
_Static_assert(sizeof(long)==8 && offsetof(snd_pcm_ioplug_t,buffer_size)==112, "ALSA LP64");
_Static_assert(_Alignof(cw_pcm_packet)==8, "CWA4 alignment");

enum { PLAYBACK=0, RW_INTERLEAVED=3, S16_LE=2, MONOTONIC=1, READABLE=1, WRITABLE=4 };
enum { CAPACITY=32768, NS=1000000000, MAX_AGE=40000000, WRITES=6 };
struct ts { long sec, nsec; };
struct its { struct ts interval, first; };
struct node_info {
    uint32_t mask, blksize;
    uint64_t attributes;
    uint32_t nlink, uid, gid;
    uint16_t mode, spare;
    uint64_t unused[28];
};
_Static_assert(sizeof(struct node_info)==256 && offsetof(struct node_info,mode)==28, "Linux statx");
extern int clock_gettime(int, struct ts *);
extern int timerfd_create(int, int);
extern int timerfd_settime(int, int, const struct its *, struct its *);
extern int statx(int, const char *, int, unsigned, struct node_info *);
extern int open(const char *, int, ...), close(int), *__errno_location(void);
extern long read(int, void *, size_t), write(int, const void *, size_t);
extern char *getenv(const char *);
extern void *calloc(size_t, size_t);
extern void free(void *);

typedef struct {
    snd_pcm_ioplug_t io;
    int fd, running, paused, failed;
    uint64_t stream, last, fraction, played;
    uint32_t seq, dropped;
    unsigned head, depth, offset;
    unsigned char ring[CAPACITY][4];
    cw_pcm_packet part, out;
} Device;

static uint64_t ns(void) {
    struct ts t;
    return clock_gettime(MONOTONIC,&t) ? 0 : (uint64_t)t.sec*NS+t.nsec;
}

static int port_name(const char *s) {
    if (!s) return 0;
    for (const char *p="/dev/vport"; *p; ++p) if (*s++!=*p) return 0;
    for (int field=0; field<2; ++field) {
        const char *first=s;
        while (*s>='0' && *s<='9') if (++s-first>4) return 0;
        if (s==first || (s-first>1 && *first=='0') || (!field && *s++!='p')) return 0;
    }
    return !*s;
}

static int port(void) {
    const char *name=getenv("CW_FTE_PCM_PORT");
    if (!port_name(name)) return -1;
    /* Linux arm64: CLOEXEC | NOFOLLOW | NONBLOCK | NOCTTY | WRONLY. */
    int fd=open(name,0x88901);
    if (fd<0) return -1;
    struct node_info st;
    /* AT_EMPTY_PATH: check the granted node, not the path a second time. */
    if (statx(fd,"",0x1000,0x1f,&st) || (st.mask & 0x1f)!=0x1f ||
        st.mode!=020020 || st.nlink!=1 || st.uid!=0 || st.gid!=65534) {
        close(fd);
        return -1;
    }
    return fd;
}

static void discard(Device *d, cw_pcm_packet *p) {
    if (d->dropped!=UINT32_MAX) ++d->dropped;
    __builtin_memset(p,0,sizeof *p);
}

/* Never revise an in-flight header, even across pause or prepare. Only
 * completely transmitted packets advance the sequence of their own stream. */
static void pump(Device *d, unsigned *budget) {
    cw_pcm_packet *p=&d->out;
    while (p->frames && *budget && !d->failed) {
        if (!d->offset) {
            uint64_t now=ns();
            if (now<p->ready_ns || now-p->ready_ns>MAX_AGE) {
                discard(d,p);
                return;
            }
            p->write_ns=now;
            p->dropped=d->dropped;
        }
        --*budget;
        size_t left=sizeof *p-d->offset;
        long n=write(d->fd,(const unsigned char *)p+d->offset,left);
        if (n<=0 || (size_t)n>left) {
            int err=*__errno_location();
            *budget=0;
            if (n>=0 || (err!=4 && err!=11)) d->failed=1; /* EINTR / EAGAIN */
            return;
        }
        d->offset+=(unsigned)n;
        if (d->offset==sizeof *p) {
            if (p->stream==d->stream) ++d->seq;
            d->offset=0;
            __builtin_memset(p,0,sizeof *p);
        }
    }
}

static void publish(Device *d, unsigned *budget) {
    cw_pcm_packet *p=&d->part;
    if (!p->frames) return;
    if (d->offset || !p->ready_ns || d->failed) {
        discard(d,p);
        return;
    }
    if (d->out.frames) discard(d,&d->out);
    p->magic=CW_PCM_MAGIC;
    p->rate=CW_PCM_RATE;
    p->seq=d->seq;
    p->stream=d->stream;
    p->sum=cw_pcm_checksum(p);
    d->out=*p;
    __builtin_memset(p,0,sizeof *p);
    pump(d,budget);
}

/* Retire only time-consumed frames. Wine can rewind the unplayed suffix.
 * Split seconds before multiplying so uptime never overflows the clock. */
static int step(Device *d) {
    if (d->failed) return -5;
    uint64_t appl=d->io.appl_ptr;
    if (appl<d->played || appl-d->played>d->depth) return -32;
    d->depth=(unsigned)(appl-d->played);
    if (!d->running || d->paused) return 0;
    uint64_t now=ns();
    if (now<d->last) return -5;
    uint64_t elapsed=now-d->last;
    uint64_t sub=(elapsed%NS)*CW_PCM_RATE+d->fraction;
    uint64_t ticks=(elapsed/NS)*CW_PCM_RATE+sub/NS;
    d->fraction=sub%NS;
    d->last=now;

    unsigned budget=WRITES;
    pump(d,&budget);
    cw_pcm_packet *p=&d->part;
    if (p->frames && now-p->ready_ns>MAX_AGE) discard(d,p);
    while (ticks && d->depth) {
        unsigned n=CW_PCM_FRAMES-p->frames;
        if (n>CAPACITY-d->head) n=CAPACITY-d->head;
        if (n>d->depth) n=d->depth;
        if (n>ticks) n=(unsigned)ticks;
        __builtin_memcpy(p->samples+2*p->frames,d->ring[d->head],4*n);
        p->frames+=n;
        d->head=(d->head+n)%CAPACITY;
        d->depth-=n;
        d->played+=n;
        ticks-=n;
        /* Backdating by the remaining ticks prevents a late timer wake
         * from turning stale samples into a burst of fresh packets. */
        p->ready_ns=ticks>CW_PCM_RATE/25 ? 0 : now-(ticks*NS+d->fraction)/CW_PCM_RATE;
        if (p->frames==CW_PCM_FRAMES) publish(d,&budget);
    }
    if (p->frames && !p->ready_ns) discard(d,p);
    return d->failed ? -5 : 0;
}

static int configured(const snd_pcm_ioplug_t *io) {
    return io->stream==PLAYBACK && io->rate==CW_PCM_RATE && io->format==S16_LE &&
           io->channels==2 && io->access==RW_INTERLEAVED &&
           io->buffer_size && io->buffer_size<=CAPACITY;
}

static long transfer(snd_pcm_ioplug_t *io, const snd_pcm_channel_area_t *a,
                     unsigned long offset, unsigned long size) {
    Device *d=io->private_data;
    if (!size) return 0;
    if (!configured(io) || !a || !a[0].addr || a[0].addr!=a[1].addr ||
        a[0].first || a[1].first!=16 || a[0].step!=32 || a[1].step!=32 ||
        size>io->buffer_size || offset>SIZE_MAX/4-size) return -22;
    int rc=step(d);
    if (rc) return rc;
    if (size+d->depth>io->buffer_size) return -32;
    unsigned pos=(d->head+d->depth)%CAPACITY;
    size_t n=CAPACITY-pos;
    if (n>size) n=size;
    const unsigned char *src=(const unsigned char *)a[0].addr+4*offset;
    __builtin_memcpy(d->ring[pos],src,n*4);
    if (size>n) __builtin_memcpy(d->ring,src+n*4,(size-n)*4);
    d->depth+=(unsigned)size;
    return (long)size;
}

static long position(snd_pcm_ioplug_t *io) {
    Device *d=io->private_data;
    int rc=step(d);
    return rc ? rc : (long)d->played;
}

static int timer(Device *d, int on) {
    long period=on ? 5000000 : 0;
    const struct its t={{0,period},{0,period}};
    return timerfd_settime(d->io.poll_fd,0,&t,NULL) ? -5 : 0;
}

static int start(snd_pcm_ioplug_t *io) {
    Device *d=io->private_data;
    if (d->running || d->failed || !configured(io)) return -22;
    if (d->fd<0 && (d->fd=port())<0) return -19;
    uint64_t now=ns();
    if (now<=d->stream || timer(d,1)) return -5;
    d->last=d->stream=now;
    d->seq=d->dropped=d->fraction=0;
    d->running=1;
    return 0;
}

static int pause_pcm(snd_pcm_ioplug_t *io, int enable) {
    Device *d=io->private_data;
    if (!d->running || d->paused==!!enable) return -22;
    if (enable) {
        int rc=step(d);
        if (rc) return rc;
    } else if (!(d->last=ns())) return -5;
    if (timer(d,!enable)) return -5;
    d->paused=!!enable;
    return 0;
}

static int stop(snd_pcm_ioplug_t *io) {
    Device *d=io->private_data;
    if (!d->running) return 0;
    int rc=step(d);
    if (timer(d,0)) rc=-5;
    unsigned budget=WRITES;
    if (!rc) publish(d,&budget);
    pump(d,&budget);
    if (!d->offset && d->out.frames) discard(d,&d->out);
    __builtin_memset(&d->part,0,sizeof d->part);
    __builtin_memset(d->ring,0,sizeof d->ring);
    d->head=d->depth=d->running=d->paused=0;
    return d->failed ? -5 : rc;
}

static int prepare(snd_pcm_ioplug_t *io) {
    Device *d=io->private_data;
    if (d->running) stop(io);
    d->played=d->head=d->depth=0;
    return d->failed ? -5 : 0;
}

static int events(snd_pcm_ioplug_t *io, struct pollfd *fds, unsigned n,
                  unsigned short *revents) {
    if (n!=1 || !fds || !revents || fds[0].fd!=io->poll_fd) return -22;
    *revents=fds[0].revents;
    if (*revents & READABLE) {
        uint64_t ticks;
        long r=read(io->poll_fd,&ticks,sizeof ticks);
        *revents&=~READABLE;
        if (r==sizeof ticks) *revents|=WRITABLE;
        else if (r>=0 || (*__errno_location()!=11 && *__errno_location()!=4)) return -5;
    }
    return 0;
}

static int dispose(snd_pcm_ioplug_t *io) {
    Device *d=io->private_data;
    int rc=stop(io);
    if (d->fd>=0) {
        unsigned budget=WRITES;
        pump(d,&budget);
        if (close(d->fd) || d->offset) rc=-5;
    }
    close(io->poll_fd);
    volatile unsigned char *bytes=(volatile unsigned char *)d;
    for (size_t i=0;i<sizeof *d;i++) bytes[i]=0;
    free(d);
    return rc;
}

static const snd_pcm_ioplug_callback_t ops={
    .start=start, .stop=stop, .pointer=position, .transfer=transfer,
    .prepare=prepare, .pause=pause_pcm, .close=dispose, .poll_revents=events
};

#define API __attribute__((visibility("default")))
API char __snd_pcm_cwqa_open_dlsym_pcm_001;
API int _snd_pcm_cwqa_open(snd_pcm_t **out, const char *name, snd_config_t *root,
                           snd_config_t *cfg, snd_pcm_stream_t stream, int mode) {
    (void)root;
    (void)cfg;
    if (stream!=PLAYBACK || !port_name(getenv("CW_FTE_PCM_PORT"))) return -19;
    Device *d=calloc(1,sizeof *d);
    if (!d) return -12;
    d->fd=-1;
    snd_pcm_ioplug_t *io=&d->io;
    io->version=SND_PCM_IOPLUG_VERSION;
    io->name="Cocoa-Way PCM output";
    io->callback=&ops;
    io->private_data=d;
    io->flags=SND_PCM_IOPLUG_FLAG_MONOTONIC|SND_PCM_IOPLUG_FLAG_BOUNDARY_WA;
    io->poll_fd=timerfd_create(MONOTONIC,0x80800);
    io->poll_events=READABLE;
    if (io->poll_fd<0) { free(d); return -5; }
    int r=snd_pcm_ioplug_create(io,name,stream,mode);
    if (r<0) { dispose(io); return r; }
    const unsigned access=RW_INTERLEAVED, format=S16_LE;
    if (snd_pcm_ioplug_set_param_list(io,SND_PCM_IOPLUG_HW_ACCESS,1,&access)<0 ||
        snd_pcm_ioplug_set_param_list(io,SND_PCM_IOPLUG_HW_FORMAT,1,&format)<0 ||
        snd_pcm_ioplug_set_param_minmax(io,SND_PCM_IOPLUG_HW_RATE,CW_PCM_RATE,CW_PCM_RATE)<0 ||
        snd_pcm_ioplug_set_param_minmax(io,SND_PCM_IOPLUG_HW_CHANNELS,2,2)<0 ||
        snd_pcm_ioplug_set_param_minmax(io,SND_PCM_IOPLUG_HW_PERIOD_BYTES,64,32768)<0 ||
        snd_pcm_ioplug_set_param_minmax(io,SND_PCM_IOPLUG_HW_BUFFER_BYTES,128,CAPACITY*4)<0 ||
        snd_pcm_ioplug_set_param_minmax(io,SND_PCM_IOPLUG_HW_PERIODS,2,128)<0) {
        snd_pcm_ioplug_delete(io);
        return -22;
    }
    *out=io->pcm;
    return 0;
}
