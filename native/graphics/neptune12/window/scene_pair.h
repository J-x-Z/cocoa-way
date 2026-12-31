#ifndef CW_NEPTUNE_SCENE_PAIR_H
#define CW_NEPTUNE_SCENE_PAIR_H

#include "../../core/cwn_owner.h"
#include <string.h>

/* The private sponsor pins these files in the guest plan (cwn_close/plan.go.in).
 * Context names alone are not proof of a cooperative two-image producer. */
static inline bool cwno_scene_pair(const struct cwno_ticket *t, uint64_t now,
        uint32_t context, uint64_t session, uint64_t generation, uint32_t epoch)
{
    static const char name[CWNO_NAME]="CWSCENE.EXE";
    static const uint8_t app[CWNO_DIGEST]={
        0xfa,0x28,0x93,0x8a,0x18,0x5a,0xdf,0x02,0x2b,0x93,0x61,0xde,0x83,0x88,0x17,0x54,
        0x4a,0x16,0xa6,0x1c,0x3f,0x9b,0xa2,0x9f,0x75,0x91,0xb3,0x5b,0xf8,0x30,0x97,0x56
    };
    static const uint8_t client[CWNO_DIGEST]={
        0x97,0xf7,0x79,0xc3,0xe0,0x4b,0xd3,0x72,0xab,0x81,0xd0,0xc6,0x98,0x4a,0x9d,0xd6,
        0xc6,0x43,0x53,0xfb,0x8b,0xf4,0xf1,0xb0,0x3d,0x0c,0x61,0xd3,0xc8,0x1c,0x59,0x40
    };
    if (!t || epoch!=1 || !cwno_live(t,now) || context!=t->context ||
        session!=t->plan.session || generation!=t->plan.generation) return false;
    const struct cwno_target *target=&t->plan.target;
    return !target->modes && target->width==CWN_WIDTH && target->height==CWN_HEIGHT &&
           !memcmp(target->name,name,sizeof name) && !memcmp(target->app,app,sizeof app) &&
           !memcmp(target->client,client,sizeof client);
}

#endif
