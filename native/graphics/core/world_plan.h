#ifndef CW_GRAPHICS_WORLD_PLAN_H
#define CW_GRAPHICS_WORLD_PLAN_H

#include <stddef.h>
#include <stdint.h>

/* Native-endian local representation, never cast a guest wire span to this. */
typedef struct { uint32_t first, count, material; } CWIndexRun;

#ifdef __cplusplus
extern "C" {
static_assert(sizeof(CWIndexRun) == 12 && offsetof(CWIndexRun, count) == 4 &&
              offsetof(CWIndexRun, material) == 8, "world plan ABI");
#else
_Static_assert(sizeof(CWIndexRun) == 12 && offsetof(CWIndexRun, count) == 4 &&
               offsetof(CWIndexRun, material) == 8, "world plan ABI");
#endif

/* Plan one frozen original stream against its own world's IB and texture table.
 * All spans are disjoint, 4-byte aligned, and sized in elements, not bytes.
 * offsets needs run_count + 1 words; run_count compact slots always suffice.
 *
 * Returns compact draw count, or 0 on invalid input or insufficient capacity.
 * On 0 discard both scratch outputs, including any partially written prefix.
 * On success visible_indices = offsets[run_count]. Allocate that many uint32_t
 * and copy original[i].count indices from original[i].first to offsets[i].
 * Each compact run directly addresses this new IB, never the original one. */
#if defined(CW_WORLD_AETHER)
uint32_t cw_world_plan_v1(const CWIndexRun *original, uint32_t run_count,
                          uint32_t index_count, uint32_t texture_count,
                          uint32_t *offsets, uint32_t offset_capacity,
                          CWIndexRun *compact, uint32_t compact_capacity);
#endif

/* Use null scratch for an original-only pass. Otherwise supply n+1 offsets
 * and n compact entries, both disjoint from the input and each other.
 * The caller owns storage, copies visible slices and chooses a submission API.
 * Zero groups means invalid: do not publish partially written scratch. */
static inline uint32_t cw_plan_index_runs(const CWIndexRun *runs, uint32_t n,
                                          uint32_t index_count, uint32_t materials,
                                          uint32_t *offsets, CWIndexRun *compact,
                                          uint32_t *visible_indices) {
    if (!visible_indices || !runs || !n || index_count % 3 || n > index_count / 3 ||
        !materials || (!!offsets != !!compact)) return 0;
#if defined(CW_WORLD_AETHER)
    if (offsets) {
        uint32_t groups = cw_world_plan_v1(runs, n, index_count, materials, offsets, n + 1,
                                           compact, n);
        if (groups) *visible_indices = offsets[n];
        return groups;
    }
#endif
    uint32_t end = 0, visible = 0, groups = 0;
    for (uint32_t i = 0; i < n; ++i) {
        CWIndexRun r = runs[i];
        if (!r.count || r.count % 3 || r.first % 3 || r.first < end ||
            r.first > index_count || r.count > index_count - r.first ||
            r.material >= materials) return 0;
        end = r.first + r.count;
        if (!i || r.material != runs[i - 1].material) {
            if (compact) {
                CWIndexRun next = {visible, 0, r.material};
                compact[groups] = next;
            }
            ++groups;
        }
        if (offsets) {
            offsets[i] = visible;
            compact[groups - 1].count += r.count;
        }
        visible += r.count;
    }
    if (offsets) offsets[n] = visible;
    *visible_indices = visible;
    return groups;
}

#ifdef __cplusplus
}
#endif
#endif
