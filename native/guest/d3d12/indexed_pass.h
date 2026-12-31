#ifndef CW_GUEST_D3D12_INDEXED_PASS_H
#define CW_GUEST_D3D12_INDEXED_PASS_H

#include <windows.h>
#include <d3d12.h>
#include "mdi_plan.h"

#ifdef __cplusplus
extern "C" {
#endif

struct cw_indexed_pass;

/* One immutable, ordered triangle-list pass on a single device. Build from
 * the same stable CPU data used to upload the R32_UINT view. No references
 * to caller memory survive creation. limit is the verified backend cap.
 * Rebuild after changing the geometry, material map or draw list. On any
 * failure no commands were recorded; the original draw loop remains valid. */
HRESULT WINAPI CWCreateIndexedPass(ID3D12Device *device,
        const struct cw_mdi_draw *args, const uint32_t *materials,
        UINT draws, UINT material_count, const uint32_t *ib,
        UINT index_count, UINT vertex_count, UINT limit, struct cw_indexed_pass **out);

/* Record on a DIRECT list with the original PSO, views and heaps bound.
 * Each material number selects a complete table at first + material*stride
 * bytes (the caller owns the descriptors). Pass NULL for an already bound
 * single-material pass. No other state changes between draws are allowed.
 * Returns the number of emitted draw calls or zero before recording anything. */
UINT WINAPI CWRecordIndexedPass(const struct cw_indexed_pass *pass,
        ID3D12GraphicsCommandList *list, UINT root,
        const D3D12_GPU_DESCRIPTOR_HANDLE *first, UINT stride);

/* After every list referencing the pass has finished, including GPU fences. */
void WINAPI CWReleaseIndexedPass(struct cw_indexed_pass *pass);

#ifdef __cplusplus
}
#endif
#endif
