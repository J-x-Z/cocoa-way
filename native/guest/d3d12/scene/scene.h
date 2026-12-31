#ifndef CW_SCENE3D_H
#define CW_SCENE3D_H
#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>

/* Local ABI only, not a new wire protocol. Single owner; callers hold the
 * pinned BSP, immutable mesh and device resources through GPU completion. */
enum { S3_FACES=4096, S3_TEXTURES=128, S3_VERTS=16384, S3_INDICES=32768 };
struct s3_vertex { float x,y,z,u,v; };
struct s3_texture { const uint8_t *mip0; uint32_t width,height; };
struct s3_face { uint32_t first,count,material,number; };
struct s3_lump { const uint8_t *p; uint32_t n; };
struct s3_mesh {
    struct s3_lump lump[15];
    struct s3_texture textures[S3_TEXTURES];
    struct s3_vertex vertices[S3_VERTS];
    uint32_t indices[S3_INDICES];
    struct s3_face faces[S3_FACES];
    uint32_t nvert,nindex,nface,ntex,nworld,nleaf;
};
/* VkDrawIndexedIndirectCommand layout; firstInstance is zero. */
struct s3_indexed { uint32_t indexCount,instanceCount,firstIndex; int32_t vertexOffset; uint32_t firstInstance; };
struct s3_plan {
    struct s3_indexed draws[S3_FACES];
    uint32_t material[S3_FACES];
    uint32_t leaf,draw_count,visible_faces,visible_indices;
};

bool s3_open(struct s3_mesh *, const uint8_t *bsp, size_t size);
bool s3_view(const struct s3_mesh *, const float eye[3], struct s3_plan *);
#endif
