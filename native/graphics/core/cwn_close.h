/* One-shot owner control, separate from CWN1 rendering and its GPU fences.
 * LE: "CWNC", version, kind, zero[2], session, initial generation, nonce.
 * An identity correlates turns on a pre-authorized link; it grants nothing.
 * Only guest -> host escapes FE and FF. FF is reserved for device close. */
#ifndef CW_CWN_CLOSE_H
#define CW_CWN_CLOSE_H
#include <stddef.h>
#include <stdint.h>

#define CWNC_SIZE 32
enum {
    CWNC_LISTEN=1, CWNC_STOP=2, CWNC_ACK=3,
#ifdef CW_NPT_START_GATE
    /* Explicitly paired only: PROBE(context,1,challenge), then
     * READY(session,generation,challenge) before the first GPU blob. */
    CWNC_PROBE=4, CWNC_READY=5, CWNC_LAST=CWNC_READY
#else
    CWNC_LAST=CWNC_ACK
#endif
};

static inline uint64_t cwnc_u64(const uint8_t *p)
{
    uint64_t v=0;
    for (unsigned i=0;i<8;i++) v|=(uint64_t)p[i]<<(8*i);
    return v;
}

static inline int cwnc_pack(uint8_t *buf, uint32_t kind, uint64_t session,
                            uint64_t generation, uint64_t nonce)
{
    if (!buf || kind<CWNC_LISTEN || kind>CWNC_LAST || !session || !generation || !nonce)
        return 0;
    buf[0]='C'; buf[1]='W'; buf[2]='N'; buf[3]='C';
    buf[4]=1; buf[5]=(uint8_t)kind; buf[6]=0; buf[7]=0;
    for (unsigned i=0;i<8;i++) {
        buf[8+i]=(uint8_t)(session>>(8*i));
        buf[16+i]=(uint8_t)(generation>>(8*i));
        buf[24+i]=(uint8_t)(nonce>>(8*i));
    }
    return 1;
}

static inline int cwnc_match(const uint8_t *buf, uint32_t kind, uint64_t session,
                             uint64_t generation, uint64_t nonce)
{
    return buf && kind>=CWNC_LISTEN && kind<=CWNC_LAST && session && generation && nonce &&
           buf[0]=='C' && buf[1]=='W' && buf[2]=='N' && buf[3]=='C' &&
           buf[4]==1 && buf[5]==kind && !buf[6] && !buf[7] &&
           cwnc_u64(buf+8)==session && cwnc_u64(buf+16)==generation && cwnc_u64(buf+24)==nonce;
}

/* dst has room for 2*CWNC_SIZE distinct from the source. */
static inline size_t cwnc_escape(uint8_t *dst, const uint8_t *src)
{
    size_t n=0;
    for (unsigned i=0;i<CWNC_SIZE;i++) {
        uint8_t v=src[i];
        if (v>=0xfe) { dst[n++]=0xfe; v-=0xfe; }
        dst[n++]=v;
    }
    return n;
}
#endif
