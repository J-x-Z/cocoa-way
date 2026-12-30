#pragma once
#include "world.h"
#include <string.h>
#include <checks.inc>

enum { FRAMES=POSES*STEPS, IMAGE_BYTES=WIDTH*HEIGHT*4, BANKS=2 };
_Static_assert(sizeof(struct s3_vertex)==20 && sizeof(struct s3_indexed)==20,"layout");
_Static_assert((WIDTH*4)%256==0 && IMAGE_BYTES%512==0,"readback alignment");

struct placement { unsigned offset,pitch; };
struct content {
    struct s3_mesh mesh;
    struct frame view[POSES];
    struct placement tex[S3_TEXTURES];
    unsigned vertex_bytes,index_bytes,size;
};
static struct content world;
static uint32_t texels[MAX_TEXELS];

static bool valid_plan(const struct s3_mesh *m,const struct s3_plan *p) {
    unsigned end=0,indices=0;
    if (!p->draw_count || p->draw_count>S3_FACES) return false;
    for (unsigned i=0;i<p->draw_count;i++) {
        const struct s3_indexed *d=p->draws+i;
        if (p->material[i]>=m->ntex || d->firstIndex<end || d->firstIndex>m->nindex ||
            d->firstIndex%3 || !d->indexCount || d->indexCount%3 ||
            d->indexCount>m->nindex-d->firstIndex || d->vertexOffset || d->firstInstance ||
            d->instanceCount!=1) return false;
        indices+=d->indexCount;
        end=d->firstIndex+d->indexCount;
    }
    return indices==p->visible_indices;
}

static bool scene_open(const uint8_t *bsp) {
    struct s3_mesh *m=&world.mesh;
    if (!s3_open(m,bsp,BSP_BYTES) || m->nvert!=15869 || m->nindex!=24819 ||
        m->ntex!=108 || m->nface!=3798) return false;
    for (unsigned i=0;i<m->nindex;i++) if (m->indices[i]>=m->nvert) return false;
    world.vertex_bytes=m->nvert*sizeof(m->vertices[0]);
    world.index_bytes=m->nindex*sizeof(m->indices[0]);
    unsigned cursor=world.vertex_bytes+world.index_bytes,bytes=0;
    for (unsigned i=0;i<m->ntex;i++) {
        const struct s3_texture *t=m->textures+i;
        if (!t->width || !t->height || t->width>2048 || t->height>2048 ||
            t->width*t->height>MAX_TEXELS) return false;
        cursor=(cursor+511u)&~511u;
        unsigned pitch=(4*t->width+255u)&~255u;
        world.tex[i]=(struct placement){cursor,pitch};
        cursor+=pitch*t->height;
        if (cursor>16u<<20) return false;
        bytes+=4*t->width*t->height;
    }
    if (bytes!=2941952) return false;
    world.size=cursor;
    for (unsigned i=0;i<POSES;i++) {
        if (!make_frame(m,i,&world.view[i]) || !valid_plan(m,&world.view[i].plan)) return false;
        for (unsigned k=0;k<SAMPLES;k++)
            if (probes[i][k].x>=WIDTH || probes[i][k].y>=HEIGHT) return false;
    }
    return true;
}

/* One linear upload. Padding is not data and is never sampled. */
static bool pack(void *dst,size_t capacity,const uint8_t *pal) {
    if (!dst || !world.size || capacity<world.size) return false;
    uint8_t *p=dst;
    memcpy(p,world.mesh.vertices,world.vertex_bytes);
    memcpy(p+world.vertex_bytes,world.mesh.indices,world.index_bytes);
    for (unsigned i=0;i<world.mesh.ntex;i++) {
        const struct s3_texture *t=world.mesh.textures+i;
        const struct placement *a=world.tex+i;
        if (!expand_rgba(t,pal,texels,MAX_TEXELS)) return false;
        for (unsigned y=0;y<t->height;y++)
            memcpy(p+a->offset+y*a->pitch,texels+y*t->width,t->width*4);
    }
    return true;
}
