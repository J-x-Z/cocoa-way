#ifndef CW_PCM_H
#define CW_PCM_H

#include <stddef.h>
#include <stdint.h>

/* Output only. A fresh stream may begin after a stop without an EOS.
 * Both timestamps use guest monotonic ns, never the host clock. */
enum { CW_PCM_MAGIC=0x34415743u, CW_PCM_RATE=48000, CW_PCM_FRAMES=480 };
typedef struct cw_pcm_packet {
    uint32_t magic, seq, dropped, frames;
    uint64_t stream, ready_ns, write_ns;
    uint32_t sum, rate;
    int16_t samples[CW_PCM_FRAMES*2];
} cw_pcm_packet;

_Static_assert(__BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__, "CWA4 requires LE");
_Static_assert(sizeof(cw_pcm_packet)==1968 && offsetof(cw_pcm_packet,samples)==48 &&
               offsetof(cw_pcm_packet,stream)==16 && offsetof(cw_pcm_packet,sum)==40,
               "CWA4 layout");

static inline uint32_t cw_pcm_checksum(const cw_pcm_packet *p)
{
    uint32_t sum=2166136261u;
    if (p->frames>CW_PCM_FRAMES) return 0;
    for (unsigned i=0;i<p->frames*2;++i)
        sum=(sum^(uint16_t)p->samples[i])*16777619u;
    return sum;
}

#if CW_PCM_AETHER
uint32_t cw_pcm_validate_v4(const cw_pcm_packet *p, uint32_t bytes);
#else
static inline uint32_t cw_pcm_validate_v4(const cw_pcm_packet *p, uint32_t bytes)
{
    if (bytes!=sizeof(*p) || !p || (uintptr_t)p%8 || p->magic!=CW_PCM_MAGIC ||
        p->rate!=CW_PCM_RATE || !p->frames || p->frames>CW_PCM_FRAMES ||
        !p->stream || !p->ready_ns || p->ready_ns>p->write_ns ||
        cw_pcm_checksum(p)!=p->sum) return 0;
    for (unsigned i=p->frames*2;i<CW_PCM_FRAMES*2;++i)
        if (p->samples[i]) return 0;
    return p->frames;
}
#endif

#endif
