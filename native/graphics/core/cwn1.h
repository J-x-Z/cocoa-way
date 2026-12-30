#ifndef CW_CWN1_WIRE_H
#define CW_CWN1_WIRE_H

#include <stddef.h>
#include <stdint.h>

#include "extent.h"

enum { CWN_VERSION=1, CWN_BYTES=64,
       CWN_RGBA=28, CWN_BUFFERS=2 };
enum cwn_op { CWN_HELLO=0, CWN_BIND=1, CWN_PRESENT=2, CWN_RESIZE=3, CWN_CLOSE=4 };
enum cwn_phase { CWN_REQUEST=0, CWN_OFFER=1, CWN_BOUND=2, CWN_QUEUED=3,
                 CWN_RELEASED=4, CWN_DRAINING=5, CWN_DRAINED=6, CWN_FAILED=7,
                 CWN_COPYING=8, CWN_OFFER_ASYNC=9, CWN_OFFER_EVENT=10,
                 CWN_OFFER_PACED=11 };

/* A paced SyncInterval=1 call waits for the display credit as well as the
 * source. A returned credit is not proof of a positive presentation time. */
static inline int cwn_uses_events(uint32_t offer)
{
    return offer==CWN_OFFER_EVENT || offer==CWN_OFFER_PACED;
}
static inline int cwn_is_offer(uint32_t offer)
{
    return offer==CWN_OFFER || offer==CWN_OFFER_ASYNC || cwn_uses_events(offer);
}

/* HELLO only. Rebind with no low bits permits just the initial size.
 * Close notification is opt-in for an event-capable application pair;
 * the separate stop port cannot release any graphics credit. */
enum { CWN_HELLO_REBIND=0x8000, CWN_HELLO_CLOSE_EVENT=0x4000 };

/* LE. Session/generation are host-issued. Epoch starts at 1 and increments
 * only AFTER a drained RESIZE, which alone can propose a new authorized
 * extent in its width/height. Bind 0 then 1 in each epoch. Serial starts at
 * zero, increments only on PRESENT and never resets. Other ops use the last
 * accepted serial. A QUEUED reply guarantees a producer signal
 * is enqueued, not that pixels were displayed. One scanout credit: no next
 * PRESENT before RELEASED. retired means the source read ended, not that the display updated.
 * Replies echo the request except phase, retired and error (HRESULT bits).
 * Requests zero those fields. Queue commands use index=0; only PRESENT
 * carries sync (0 or 1). A drain covers the queue tail AND the reader.
 * OFFER_ASYNC promises autonomous host progress, allowing DO_NOT_WAIT.
 * A plain OFFER uses COPYING until the Metal read has been submitted;
 * keep reading the receipt, never repeat the command. */
struct cwn_packet {
    uint32_t version;
    uint16_t op, phase;
    uint64_t session, generation, serial, retired;
    uint32_t width, height, format;
    uint16_t index, sync;
    uint32_t epoch, error;
};

_Static_assert(__BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__, "CWN1 requires LE");
_Static_assert(sizeof(struct cwn_packet)==CWN_BYTES &&
               offsetof(struct cwn_packet,session)==8 &&
               offsetof(struct cwn_packet,serial)==24 &&
               offsetof(struct cwn_packet,retired)==32 &&
               offsetof(struct cwn_packet,width)==40 &&
               offsetof(struct cwn_packet,index)==52 &&
               offsetof(struct cwn_packet,epoch)==56 &&
               offsetof(struct cwn_packet,error)==60, "CWN1 layout");

static inline struct cwn_packet cwn_packet_for(uint64_t session, uint64_t generation,
        uint32_t epoch, uint16_t op, uint64_t serial, uint16_t index, uint16_t sync)
{
    return (struct cwn_packet){ .version=CWN_VERSION, .op=op, .session=session,
        .generation=generation, .serial=serial, .width=CWN_WIDTH, .height=CWN_HEIGHT,
        .format=CWN_RGBA, .index=index, .sync=sync, .epoch=epoch };
}

static inline struct cwn_packet cwn_packet_from(const struct cwn_packet *grant,
        uint32_t epoch, uint16_t op, uint64_t serial, uint16_t index, uint16_t sync)
{
    struct cwn_packet p=cwn_packet_for(grant->session,grant->generation,epoch,op,serial,index,sync);
    p.width=grant->width;
    p.height=grant->height;
    return p;
}

static inline int cwn_valid_offer(const struct cwn_packet *p)
{
    unsigned modes=p->index & ~CWN_HELLO_CLOSE_EVENT;
    return p->version==CWN_VERSION && p->op==CWN_HELLO && cwn_is_offer(p->phase) &&
           (!(p->index&CWN_HELLO_CLOSE_EVENT) || cwn_uses_events(p->phase)) &&
           p->session && p->generation && !p->serial && !p->retired && p->epoch==1 &&
           cwn_valid_extent(p->width,p->height) && p->format==CWN_RGBA &&
           (!modes || modes==CWN_HELLO_REBIND ||
            ((modes&CWN_HELLO_REBIND) &&
             cwn_extent_granted(modes^CWN_HELLO_REBIND,p->width,p->height))) &&
           !p->sync && !p->error;
}

#endif
