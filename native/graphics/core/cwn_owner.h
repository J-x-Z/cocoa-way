#ifndef CW_NEPTUNE_OWNER_V1_H
#define CW_NEPTUNE_OWNER_V1_H

#include <stdbool.h>
#include "cwn1.h"

/* Host-private, local LE records. Nothing here is a guest handle or an
 * authority on its own. Pin identities are for the owner's installed pair;
 * the name a guest passes at context creation cannot prove an image hash. */
enum { CWNO_CANDIDATE=2, CWNO_APPROVE=3, CWNO_END=4,
       CWNO_MAGIC=0x314f5743u, CWNO_NAME=32, CWNO_DIGEST=32 };
#define CWNO_ARM_NS UINT64_C(600000000000)
#define CWNO_SELECT_NS UINT64_C(12000000000)

struct cwno_target {
    char name[CWNO_NAME];
    uint8_t app[CWNO_DIGEST], client[CWNO_DIGEST];
    uint32_t width, height, modes, reserved;
};

struct cwno_plan {
    uint32_t magic, sponsor;
    uint64_t session, generation, expires;
    struct cwno_target target;
};

struct cwno_ticket {
    struct cwno_plan plan;
    uint32_t kind, server, worker, context;
    uint64_t nonce, created;
};

struct cwno_report {
    uint32_t kind, clean;
    uint64_t nonce;
    struct cwn_packet last;
    uint64_t copied, borrowed[2], submitted, gpu_completed, ca_returned, ca_positive;
};

_Static_assert(sizeof(struct cwno_plan)==144 && sizeof(struct cwno_ticket)==176 &&
               sizeof(struct cwno_report)==136, "CWNO/1 host layout");

static inline unsigned cwno_fold(unsigned c)
{
    return c>='A' && c<='Z' ? c+('a'-'A') : c;
}

static inline bool cwno_target_valid(const struct cwno_target *t)
{
    if (!t || t->reserved || !cwn_valid_extent(t->width,t->height) ||
        (t->modes && !cwn_extent_granted(t->modes,t->width,t->height))) return false;
    unsigned n=0, a=0, b=0;
    for (; n<CWNO_NAME && t->name[n]; ++n) {
        unsigned c=(unsigned char)t->name[n];
        if (!(c>='0' && c<='9') && !(cwno_fold(c)>='a' && cwno_fold(c)<='z') &&
            c!='_' && c!='-' && c!='.' && c!=' ') return false;
    }
    /* The proxy truncates at 31 bytes. Reserve an extra byte so a truncated
     * longer name cannot match an otherwise valid full stem. */
    if (n<5 || n>=CWNO_NAME-1 || t->name[0]==' ' || t->name[0]=='.' ||
        t->name[n-4]!='.' || cwno_fold(t->name[n-3])!='e' ||
        cwno_fold(t->name[n-2])!='x' || cwno_fold(t->name[n-1])!='e') return false;
    for (; n<CWNO_NAME; ++n) if (t->name[n]) return false;
    for (unsigned i=0; i<CWNO_DIGEST; ++i) { a|=t->app[i]; b|=t->client[i]; }
    return a && b;
}

/* 0 unrelated, 1 exact Windows name, -1 reserved prefix with noncanonical
 * suffix. The original 32-byte field must be checked before truncation. */
static inline int cwno_match(const struct cwno_target *t, const char *s, size_t size)
{
    if (!s || size!=CWNO_NAME) return -1;
    unsigned i=0;
    for (; i<CWNO_NAME && t->name[i]; ++i)
        if (cwno_fold((unsigned char)t->name[i])!=cwno_fold((unsigned char)s[i])) return 0;
    for (; i<CWNO_NAME; ++i) if (s[i]) return -1;
    return 1;
}

static inline bool cwno_active(const struct cwno_plan *p, uint64_t now)
{
    return p->magic==CWNO_MAGIC && p->sponsor>1 && p->sponsor<=INT32_MAX &&
           p->session && p->generation && now && p->expires>now &&
           p->expires-now<=CWNO_ARM_NS && cwno_target_valid(&p->target);
}

static inline bool cwno_live(const struct cwno_ticket *t, uint64_t now)
{
    return cwno_active(&t->plan,now) && t->kind==CWNO_CANDIDATE && t->nonce &&
           t->context && t->context<=INT32_MAX && t->worker>1 && t->worker<=INT32_MAX &&
           t->server>1 && t->server<=INT32_MAX && t->server!=t->worker &&
           t->server!=t->plan.sponsor && t->worker!=t->plan.sponsor &&
           t->created && now>=t->created && now-t->created<CWNO_SELECT_NS;
}

/* Only authorizes retiring this window. A positive presented time and an
 * orderly guest shutdown remain separate conclusions for the caller. */
static inline bool cwno_drained(const struct cwno_ticket *t, const struct cwno_report *r)
{
    const struct cwn_packet *end=&r->last;
    const struct cwno_target *target=&t->plan.target;
    const uint64_t n=r->submitted;
    return r->kind==CWNO_END && r->clean==1 && r->nonce==t->nonce &&
        end->version==CWN_VERSION && end->op==CWN_CLOSE && end->phase==CWN_DRAINED &&
        !end->error && end->session==t->plan.session && end->generation==t->plan.generation &&
        end->epoch && !end->sync && !end->index && end->format==CWN_RGBA &&
        (target->modes ? cwn_extent_granted(target->modes,end->width,end->height) :
            (end->width==target->width && end->height==target->height)) &&
        end->retired==n && end->serial==n && r->gpu_completed==n && r->ca_returned==n &&
        r->ca_positive<=n && r->copied<=n && r->borrowed[0]<=n-r->copied &&
        r->borrowed[1]==n-r->copied-r->borrowed[0];
}

#endif
