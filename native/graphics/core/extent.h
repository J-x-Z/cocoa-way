#ifndef CW_SCANOUT_EXTENT_H
#define CW_SCANOUT_EXTENT_H
#include <stdint.h>

enum { CWN_WIDTH=960, CWN_HEIGHT=540 };

/* These bits are part of the CWN1 HELLO contract. Never combine the
 * width of one mode with the height of another. */
enum { CWN_EXTENT_MASK=0x3f };
static const struct cwn_mode { uint16_t w,h; } cwn_modes[]={
    {CWN_WIDTH,CWN_HEIGHT}, {1024,768}, {1280,720},
    {1280,800}, {1600,900}, {1920,1080},
};
enum { CWN_MODE_COUNT=sizeof cwn_modes/sizeof *cwn_modes };
static inline uint32_t cwn_extent_bit(uint32_t width, uint32_t height)
{
    for (unsigned i=0;i<CWN_MODE_COUNT;++i)
        if (width==cwn_modes[i].w && height==cwn_modes[i].h) return 1u<<i;
    return 0;
}

static inline int cwn_valid_extent(uint32_t width, uint32_t height)
{
    return cwn_extent_bit(width,height)!=0;
}

static inline int cwn_extent_granted(uint32_t mask, uint32_t width, uint32_t height)
{
    return !(mask & ~CWN_EXTENT_MASK) && (mask & cwn_extent_bit(width,height));
}

#endif
