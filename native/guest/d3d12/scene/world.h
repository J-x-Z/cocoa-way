#ifndef CW_DRAW_WORLD_H
#define CW_DRAW_WORLD_H
#include "scene.h"

enum { WIDTH=960, HEIGHT=540, POSES=4, STEPS=96, SAMPLES=48, MAX_TEXELS=512*512,
       BSP_BYTES=1740788, PALETTE_BYTES=768 };
struct camera { float row[4][4]; };
struct pose { float eye[3],cp,sp,cy,sy; uint32_t leaf,draws,indices; int pitch,yaw; };
extern const struct pose poses[POSES];
struct frame { struct s3_plan plan; struct camera camera; };
struct probe { uint32_t x,y,rgba; float depth; };
_Static_assert(sizeof(struct camera)==64 && offsetof(struct s3_vertex,u)==12, "shader ABI");

/* Caller pins BSP + palette before use. Camera motion changes only orientation,
 * not the PVS or the immutable buffers. step=0 is the recorded entity angle. */
bool make_frame(const struct s3_mesh *,unsigned pose,struct frame *);
bool camera_at(unsigned pose,unsigned step,struct camera *);
bool expand_rgba(const struct s3_texture *,const uint8_t palette[PALETTE_BYTES],
                 uint32_t *rgba,size_t capacity);
bool matches(const struct probe *,uint32_t rgba,float depth);
#endif
