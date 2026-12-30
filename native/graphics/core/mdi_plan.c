#include "mdi_plan.h"
#include <stddef.h>

_Static_assert(sizeof(struct cw_mdi_draw)==20 && sizeof(struct cw_mdi_run)==16 &&
               offsetof(struct cw_mdi_draw,base_vertex)==12 &&
               offsetof(struct cw_mdi_run,material)==8,
               "MDI v1 layout");

#if defined(CW_MDI_NATIVE)
static uint32_t cw_mdi_groups_r32_v1(const struct cw_mdi_draw *args, const uint32_t *materials,
    uint32_t draws, uint32_t textures, uint32_t ib_indices, uint32_t limit,
    struct cw_mdi_run *runs, const uint32_t *ib, uint32_t vertices)
{
    uint32_t used=0, end=0;
    for (uint32_t i=0;i<draws;i++) {
        const struct cw_mdi_draw *d=&args[i];
        uint32_t mat=materials[i];
        if (mat>=textures || d->instances!=1 || d->first_instance ||
            !d->index_count || d->index_count%3 || d->first_index%3 ||
            d->first_index<end || d->first_index>ib_indices ||
            d->index_count>ib_indices-d->first_index) return 0;
        end=d->first_index+d->index_count;
        if (!vertices) {
            if (d->base_vertex) return 0;
        } else {
            uint32_t base=(uint32_t)d->base_vertex;
            if (d->base_vertex<0 || base>=vertices) return 0;
            for (uint32_t j=d->first_index;j<end;j++)
                if (ib[j]>=vertices-base) return 0;
        }
        if (!used || runs[used-1].material!=mat || runs[used-1].count==limit)
            runs[used++]=(struct cw_mdi_run){i,0,mat,0};
        runs[used-1].count++;
        runs[used-1].indices+=d->index_count;
    }
    return used;
}
static uint32_t cw_mdi_groups_v1(const struct cw_mdi_draw *args, const uint32_t *materials,
    uint32_t draws, uint32_t textures, uint32_t ib_indices, uint32_t limit,
    struct cw_mdi_run *runs)
{
    return cw_mdi_groups_r32_v1(args,materials,draws,textures,ib_indices,limit,runs,materials,0);
}
#else
extern uint32_t cw_mdi_groups_v1(const struct cw_mdi_draw *,const uint32_t *,
    uint32_t,uint32_t,uint32_t,uint32_t,struct cw_mdi_run *);
extern uint32_t cw_mdi_groups_r32_v1(const struct cw_mdi_draw *,const uint32_t *,
    uint32_t,uint32_t,uint32_t,uint32_t,struct cw_mdi_run *,const uint32_t *,uint32_t);
#endif

static int overlaps(uintptr_t a, uintptr_t bytes_a, uintptr_t b, uintptr_t bytes_b)
{
    return a<=b ? b-a<bytes_a : a-b<bytes_b;
}

static int valid_arrays(const struct cw_mdi_draw *args, const uint32_t *materials,
    uint32_t draws, uint32_t textures, uint32_t limit, struct cw_mdi_run *runs, uint32_t capacity)
{
    if (!args || !materials || !runs || !draws || draws>4096 || capacity<draws ||
        !textures || textures>128 || !limit) return 0;
    uintptr_t out=(uintptr_t)runs, bytes=draws*sizeof(*runs);
    return !overlaps(out,bytes,(uintptr_t)args,draws*sizeof(*args)) &&
           !overlaps(out,bytes,(uintptr_t)materials,draws*sizeof(*materials));
}

uint32_t cw_mdi_plan_v1(const struct cw_mdi_draw *args, const uint32_t *materials,
    uint32_t draws, uint32_t textures, uint32_t ib_indices, uint32_t limit,
    struct cw_mdi_run *runs, uint32_t capacity)
{
    if (!ib_indices || ib_indices>32768 ||
        !valid_arrays(args,materials,draws,textures,limit,runs,capacity)) return 0;
    return cw_mdi_groups_v1(args,materials,draws,textures,ib_indices,limit,runs);
}

uint32_t cw_mdi_plan_r32_v1(const struct cw_mdi_draw *args, const uint32_t *materials,
    uint32_t draws, uint32_t textures, const uint32_t *ib, uint32_t ib_indices,
    uint32_t vertices, uint32_t limit, struct cw_mdi_run *runs, uint32_t capacity)
{
    if (!ib || !vertices || !ib_indices || ib_indices>16u*1024*1024 ||
        !valid_arrays(args,materials,draws,textures,limit,runs,capacity) ||
        overlaps((uintptr_t)runs,draws*sizeof(*runs),(uintptr_t)ib,ib_indices*sizeof(*ib)))
        return 0;
    return cw_mdi_groups_r32_v1(args,materials,draws,textures,ib_indices,limit,runs,ib,vertices);
}
