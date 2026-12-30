/* Link with cocoa_way_indexed_draws. Local CPU arrays, no D3D runtime. */
#include "../../native/graphics/core/mdi_plan.h"
#include <assert.h>
#include <stddef.h>

int main(void) {
    struct cw_mdi_draw args[]={{3,1,0,4,0}, {3,1,6,8,0}, {3,1,9,2,0}, {3,1,12,1,0}};
    uint32_t material[]={1,1,1,0};
    uint32_t ib[]={0,1,2, UINT32_MAX,0,0, 0,1,3, 0,1,2, 2,1,0};
    struct cw_mdi_run runs[4];
#define PLAN(cap) cw_mdi_plan_r32_v1(args,material,4,2,ib,15,12,cap,runs,4)
    assert(PLAN(2)==3);
    assert(runs[0].first==0 && runs[0].count==2 && runs[0].indices==6);
    assert(runs[1].first==2 && runs[1].material==1);
    assert(runs[2].first==3 && !runs[2].material);
    assert(PLAN(4)==2 && runs[0].count==3);
    assert(PLAN(1)==4);
    assert(!cw_mdi_plan_v1(args,material,4,2,15,2,runs,4));
    ib[8]=4;
    assert(!PLAN(4)); /* base 8 + 4 is just past the last vertex. */
    ib[8]=UINT32_MAX;
    assert(!PLAN(4));
    ib[8]=3;
    args[3].base_vertex=-1;
    assert(!PLAN(4));
    args[3].base_vertex=1;
    args[3].first_index=9;
    assert(!PLAN(4));
    args[3].first_index=12;
    assert(!cw_mdi_plan_r32_v1(args,material,4,2,NULL,15,12,2,runs,4));
    assert(!cw_mdi_plan_r32_v1(args,material,4,2,ib,15,12,2,runs,3));
    assert(!cw_mdi_plan_r32_v1(args,material,4,2,ib,15,12,2,(void *)ib,4));
    assert(PLAN(4)==2);
    return 0;
}
