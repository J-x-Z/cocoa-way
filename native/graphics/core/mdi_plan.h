#ifndef CW_GRAPHICS_MDI_PLAN_H
#define CW_GRAPHICS_MDI_PLAN_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Local indexed arguments (D3D12 and Vulkan's indexed indirect layout).
 * The views must be stable and aligned; never cast a guest packet directly.
 * first is an argument index, NOT an index-buffer offset or byte offset. */
struct cw_mdi_draw {
    uint32_t index_count, instances, first_index;
    int32_t base_vertex;
    uint32_t first_instance;
};

struct cw_mdi_run {
    uint32_t first, count, material, indices;
};

/* One fixed-state triangle-list pass. Input arrays have draws elements each;
 * reserve draws disjoint output slots. limit is the confirmed draw-count
 * ceiling, not a feature-level guess. One means direct draws only.
 * Returns the number of runs, or zero: discard ALL output on failure. */
uint32_t cw_mdi_plan_v1(const struct cw_mdi_draw *args, const uint32_t *materials,
    uint32_t draws, uint32_t textures, uint32_t ib_indices, uint32_t limit,
    struct cw_mdi_run *runs, uint32_t capacity);

/* As above, with an immutable R32_UINT index buffer (up to 16M entries).
 * Allow nonnegative base vertices; each referenced vertex must be in range.
 * Inputs are typed, aligned, stable CPU arrays, not live guest mappings.
 * Validate once at upload and rebuild if the index or vertex view changes. */
uint32_t cw_mdi_plan_r32_v1(const struct cw_mdi_draw *args, const uint32_t *materials,
    uint32_t draws, uint32_t textures, const uint32_t *ib, uint32_t ib_indices,
    uint32_t vertices, uint32_t limit, struct cw_mdi_run *runs, uint32_t capacity);

#ifdef __cplusplus
}
#endif
#endif
