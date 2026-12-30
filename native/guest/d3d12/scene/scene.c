#include "scene.h"

_Static_assert(sizeof(struct s3_vertex)==20 && sizeof(struct s3_indexed)==20,"vertex / indirect ABI");
static uint32_t u16(const uint8_t *p) { return p[0]|(uint32_t)p[1]<<8; }
static uint32_t u32(const uint8_t *p) { return u16(p)|u16(p+2)<<16; }
static float scalar(const uint8_t *p) {
    union { uint32_t u; float f; } value = { u32(p) };
    return value.f;
}
static bool sane(float x) { return x>=-65536 && x<=65536; }
static float dot(const uint8_t *axis,const float v[3]) {
    return scalar(axis)*v[0]+scalar(axis+4)*v[1]+scalar(axis+8)*v[2];
}

static bool polygon(struct s3_mesh *m,const uint8_t *face,uint32_t no,uint32_t mat) {
    const struct s3_lump *l=m->lump;
    const uint8_t *info=l[6].p+40*u16(face+10);
    const struct s3_texture *t=&m->textures[mat];
    uint32_t first=u32(face+4),n=u16(face+8),base=m->nvert;
    if (n<3 || n>64 || first>l[13].n/4 || n>l[13].n/4-first ||
        n>S3_VERTS-base || 3*(n-2)>S3_INDICES-m->nindex) return false;
    m->faces[m->nface++]=(struct s3_face){m->nindex,3*(n-2),mat,no};
    uint32_t initial=0,prior=0;
    for (uint32_t i=0;i<n;i++) {
        uint32_t edge=u32(l[13].p+4*(first+i));
        bool reverse=edge>>31;
        if (reverse) edge=0u-edge;
        if (!edge || edge>=l[12].n/4) return false;
        const uint8_t *ends=l[12].p+4*edge;
        uint32_t index=u16(ends+2*reverse);
        if (index>=l[3].n/12 || (i && index!=prior)) return false;
        if (!i) initial=index;
        prior=u16(ends+2*!reverse);
        const uint8_t *p=l[3].p+12*index;
        float xyz[]={scalar(p),scalar(p+4),scalar(p+8)};
        float u=(dot(info,xyz)+scalar(info+12))/t->width;
        float v=(dot(info+16,xyz)+scalar(info+28))/t->height;
        if (!sane(xyz[0]) || !sane(xyz[1]) || !sane(xyz[2]) || !sane(u) || !sane(v)) return false;
        m->vertices[m->nvert++]=(struct s3_vertex){xyz[0],xyz[1],xyz[2],u,v};
        if (i>=2) {
            m->indices[m->nindex++]=base;
            m->indices[m->nindex++]=base+i-1;
            m->indices[m->nindex++]=base+i;
        }
    }
    return prior==initial;
}

static bool build(struct s3_mesh *m,const uint8_t *data,size_t n) {
    if (!data || n<124 || n>16u<<20 || u32(data)!=29) return false;
    struct s3_lump *l=m->lump;
    const uint8_t stride[]={1,20,1,12,1,24,40,20,1,8,28,2,4,4,64};
    for (unsigned i=0;i<15;i++) {
        uint32_t off=u32(data+4+8*i),size=u32(data+8+8*i);
        if (off<124 || off>n || size>n-off || !size || size%stride[i]) return false;
        l[i]=(struct s3_lump){data+off,size};
    }
    const uint8_t *model=l[14].p;
    m->nworld=u32(model+60);
    m->nleaf=u32(model+52);
    if (u32(model+56) || !m->nworld || m->nworld>S3_FACES || m->nworld>l[7].n/20 ||
        !m->nleaf || m->nleaf>4096 || m->nleaf>=l[10].n/28 || l[2].n<4) return false;
    m->ntex=u32(l[2].p);
    if (!m->ntex || m->ntex>S3_TEXTURES || 4+4*m->ntex>l[2].n) return false;
    for (unsigned i=0;i<m->ntex;i++) {
        uint32_t off=u32(l[2].p+4+4*i);
        if (off>l[2].n || l[2].n-off<40) return false;
        const uint8_t *t=l[2].p+off;
        uint32_t w=u32(t+16),h=u32(t+20),pix=u32(t+24);
        if (!w || w>2048 || !h || h>2048 || pix<40 || pix>l[2].n-off || w*h>l[2].n-off-pix) return false;
        m->textures[i]=(struct s3_texture){t+pix,w,h};
    }
    /* Bucket by texture once. Keep BSP order within each group and skip
     * TEX_SPECIAL (sky/liquids); this pass needs no warp or sky shader. */
    uint16_t head[S3_TEXTURES]={0},next[S3_FACES];
    for (uint32_t i=m->nworld;i>0;i--) {
        uint32_t info=u16(l[7].p+20*(i-1)+10);
        if (info>=l[6].n/40) return false;
        const uint8_t *t=l[6].p+40*info;
        uint32_t mat=u32(t+32),flags=u32(t+36);
        if (mat>=m->ntex || flags>1) return false;
        if (!flags) { next[i-1]=head[mat]; head[mat]=(uint16_t)i; }
    }
    for (uint32_t mat=0;mat<m->ntex;mat++)
        for (uint32_t i=head[mat];i;i=next[i-1])
            if (!polygon(m,l[7].p+20*(i-1),i-1,mat)) return false;
    return m->nface>0;
}

bool s3_open(struct s3_mesh *m,const uint8_t *data,size_t n) {
    if (!m) return false;
    m->nindex=m->nvert=m->nface=0;
    if (build(m,data,n)) return true;
    m->nindex=m->nvert=m->nface=m->ntex=m->nworld=m->nleaf=0;
    return false;
}

static uint32_t locate(const struct s3_mesh *m,const float eye[3]) {
    const struct s3_lump *l=m->lump;
    uint32_t at=u32(l[14].p+36);
    for (unsigned step=0;step<256;step++) {
        if (at>=l[5].n/24) return 0;
        const uint8_t *node=l[5].p+24*at;
        uint32_t plane=u32(node);
        if (plane>=l[1].n/20) return 0;
        const uint8_t *p=l[1].p+20*plane;
        float distance=dot(p,eye)-scalar(p+12);
        if (!sane(distance)) return 0;
        at=u16(node+(distance>0 ? 4 : 6));
        if (at&0x8000) return at^65535u;
    }
    return 0;
}

static bool marks(const struct s3_mesh *m,uint32_t leaf,uint8_t seen[S3_FACES]) {
    const struct s3_lump *l=m->lump;
    uint32_t cursor=u32(l[10].p+28*leaf+4);
    uint32_t bytes=(m->nleaf+7)/8;
    for (uint32_t i=0;i<bytes;) {
        if (cursor>=l[4].n) return false;
        uint8_t bits=l[4].p[cursor++];
        if (!bits) {
            if (cursor>=l[4].n) return false;
            uint32_t skip=l[4].p[cursor++];
            if (!skip || skip>bytes-i) return false;
            i+=skip;
            continue;
        }
        for (uint32_t bit=0;bit<8;bit++) {
            uint32_t visible=i*8+bit+1;
            if (!(bits&(1u<<bit)) || visible>m->nleaf) continue;
            const uint8_t *d=l[10].p+28*visible;
            uint32_t start=u16(d+20),count=u16(d+22);
            if (start+count>l[11].n/2) return false;
            for (unsigned j=0;j<count;j++) {
                uint32_t face=u16(l[11].p+2*(start+j));
                if (face>=l[7].n/20) return false;
                if (face<m->nworld) seen[face]=1;
            }
        }
        i++;
    }
    return true;
}

bool s3_view(const struct s3_mesh *m,const float eye[3],struct s3_plan *plan) {
    if (!plan) return false;
    plan->draw_count=plan->visible_indices=plan->visible_faces=plan->leaf=0;
    if (!m || !eye || !m->nface || !sane(eye[0]) || !sane(eye[1]) || !sane(eye[2])) return false;
    uint32_t leaf=locate(m,eye);
    uint8_t seen[S3_FACES]={0};
    if (!leaf || leaf>m->nleaf || !marks(m,leaf,seen)) return false;
    plan->leaf=leaf;
    for (unsigned i=0;i<m->nface;i++) {
        const struct s3_face *f=&m->faces[i];
        if (!seen[f->number]) continue;
        plan->visible_indices+=f->count;
        plan->visible_faces++;
        uint32_t j=plan->draw_count;
        if (j && plan->material[j-1]==f->material &&
            plan->draws[j-1].firstIndex+plan->draws[j-1].indexCount==f->first) {
            plan->draws[j-1].indexCount+=f->count;
        } else {
            plan->material[j]=f->material;
            plan->draws[j]=(struct s3_indexed){f->count,1,f->first,0,0};
            plan->draw_count++;
        }
    }
    return plan->draw_count>0;
}
