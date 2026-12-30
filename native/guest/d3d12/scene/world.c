#include "world.h"

#include <poses.inc>

bool camera_at(unsigned i,unsigned step,struct camera *cam) {
    if (i>=POSES || step>=STEPS || !cam) return false;
    const struct pose *p=&poses[i];
    float c=sweep[step][0],s=sweep[step][1];
    float cy=p->cy*c-p->sy*s, sy=p->sy*c+p->cy*s;
    const float aspect=(float)WIDTH/HEIGHT;
    const float q=8192.0f/(8192.0f-4.0f);
    /* Quake Z up; +X forward at zero yaw. 90 degree horizontal FOV.
     * D3D clip volume: -w<=x,y<=w, 0<=z<=w. */
    *cam=(struct camera){{{sy,-cy,0,0},
        {aspect*p->sp*cy,aspect*p->sp*sy,aspect*p->cp,0},
        {0,0,0,0},{p->cp*cy,p->cp*sy,-p->sp,0}}};
    for (int k=0;k<4;k++) {
        float *r=cam->row[k];
        r[3]=-(r[0]*p->eye[0]+r[1]*p->eye[1]+r[2]*p->eye[2]);
    }
    for (int j=0;j<4;j++) cam->row[2][j]=q*cam->row[3][j];
    cam->row[2][3]-=q*4.0f;
    return true;
}

bool make_frame(const struct s3_mesh *m,unsigned i,struct frame *f) {
    if (!f || !camera_at(i,0,&f->camera) || !s3_view(m,poses[i].eye,&f->plan)) return false;
    return f->plan.leaf==poses[i].leaf && f->plan.draw_count==poses[i].draws &&
           f->plan.visible_indices==poses[i].indices;
}

bool expand_rgba(const struct s3_texture *t,const uint8_t *palette,uint32_t *dst,size_t cap) {
    if (!t || !palette || !dst || !t->mip0 || !t->width || !t->height ||
        t->width>2048 || t->height>2048 || t->width*t->height>cap) return false;
    for (uint32_t k=0;k<t->width*t->height;k++) {
        const uint8_t *p=palette+3*t->mip0[k];
        dst[k]=0xff000000u | p[0] | (uint32_t)p[1]<<8 | (uint32_t)p[2]<<16;
    }
    return true;
}

bool matches(const struct probe *p,uint32_t color,float depth) {
    float delta=depth-p->depth;
    return color==p->rgba && depth>=0 && depth<1 && delta>=-0.00002f && delta<=0.00002f;
}
