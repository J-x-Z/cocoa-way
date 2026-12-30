/* SPDX-License-Identifier: GPL-3.0-or-later
 * The eager list is a candidate, not a promise about subsequent IA draws. */
extern uint32_t cw_ia_key_v1(uint32_t vendor, uint32_t stages, uint32_t family, uint32_t excluded);

_Static_assert(VK_SHADER_STAGE_VERTEX_BIT == 1 && VK_SHADER_STAGE_FRAGMENT_BIT == 16 &&
        D3D12_PRIMITIVE_TOPOLOGY_TYPE_POINT == 1 && D3D12_PRIMITIVE_TOPOLOGY_TYPE_LINE == 2 &&
        D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE == 3 && D3D_PRIMITIVE_TOPOLOGY_POINTLIST == 1 &&
        D3D_PRIMITIVE_TOPOLOGY_LINELIST == 2 && D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST == 4 &&
        D3D12_INDEX_BUFFER_STRIP_CUT_VALUE_DISABLED == 0, "cw_ia_key_v1 ABI");

static D3D12_PRIMITIVE_TOPOLOGY cw_topology_eager(const struct d3d12_pipeline_state *state)
{
    const struct d3d12_graphics_pipeline_state *g = &state->graphics;
    const struct d3d12_device *device = state->device;
    uint32_t excluded = g->explicit_dynamic_states | g->index_buffer_strip_cut_value |
            g->multiview.view_mask | g->multiview.default_mask | g->multiview.dynamic_mask;

    if (!(device->bindless_state.flags & VKD3D_TYPED_OFFSET_BUFFER) ||
            d3d12_device_uses_descriptor_buffers(device) || g->library || g->library_flags ||
            g->library_create_flags || g->xfb_buffer_count || g->null_attachment_mask ||
            g->rs_desc.rasterizerDiscardEnable || g->ms_desc.rasterizationSamples != VK_SAMPLE_COUNT_1_BIT ||
            d3d12_graphics_pipeline_needs_dynamic_rasterization_samples(g))
        return D3D_PRIMITIVE_TOPOLOGY_UNDEFINED;

    return cw_ia_key_v1(device->device_info.properties2.properties.vendorID,
            g->stage_flags, g->primitive_topology_type, excluded);
}

/* In this pinned tree, all other eager VS / VS+PS pipelines in these
 * classes have dynamic topology. Use the actual pipeline flags at draw. */
static bool cw_topology_static(const struct d3d12_graphics_pipeline_state *g)
{
    return g->pipeline && !g->library &&
            (g->stage_flags == VK_SHADER_STAGE_VERTEX_BIT ||
             g->stage_flags == (VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT)) &&
            (g->primitive_topology_type == D3D12_PRIMITIVE_TOPOLOGY_TYPE_POINT ||
             g->primitive_topology_type == D3D12_PRIMITIVE_TOPOLOGY_TYPE_LINE ||
             g->primitive_topology_type == D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE) &&
            !(g->pipeline_dynamic_states & (VKD3D_DYNAMIC_STATE_TOPOLOGY | VKD3D_DYNAMIC_STATE_PRIMITIVE_RESTART));
}

static bool cw_topology_matches(const struct d3d12_graphics_pipeline_state *g,
        const struct vkd3d_dynamic_state *ia)
{
    if (ia->index_buffer_strip_cut_value != D3D12_INDEX_BUFFER_STRIP_CUT_VALUE_DISABLED ||
            (ia->rasterization_samples && ia->rasterization_samples != VK_SAMPLE_COUNT_1_BIT))
        return false;
    switch (g->primitive_topology_type)
    {
        case D3D12_PRIMITIVE_TOPOLOGY_TYPE_POINT:
            return ia->primitive_topology == D3D_PRIMITIVE_TOPOLOGY_POINTLIST &&
                    ia->vk_primitive_topology == VK_PRIMITIVE_TOPOLOGY_POINT_LIST;
        case D3D12_PRIMITIVE_TOPOLOGY_TYPE_LINE:
            return ia->primitive_topology == D3D_PRIMITIVE_TOPOLOGY_LINELIST &&
                    ia->vk_primitive_topology == VK_PRIMITIVE_TOPOLOGY_LINE_LIST;
        case D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE:
            return ia->primitive_topology == D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST &&
                    ia->vk_primitive_topology == VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST;
        default:
            return false;
    }
}
