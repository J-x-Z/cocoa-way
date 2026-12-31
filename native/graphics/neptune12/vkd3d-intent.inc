/* Included only from vkd3d 1.18 resource.c, with the same private headers
 * as the library. Do not cast COM storage in the window or Metal backend. */
#ifndef VK_EXT_metal_objects
#include <vulkan/vulkan_metal.h>
#endif
#include "borrow.h"
#include "scanout.h"

#define CWSI_EXPORT_CREATED 0x80000000u
#if CWSI_EXPORT_CREATED & (VKD3D_RESOURCE_PUBLIC_FLAGS | VKD3D_RESOURCE_EXTERNAL | \
        VKD3D_RESOURCE_DEDICATED_HEAP | VKD3D_RESOURCE_LINEAR_TILING)
#error vkd3d flags overlap the local creation witness
#endif

static VkResult cwsi_create_candidate(struct d3d12_device *device,
        struct d3d12_resource *r, const D3D12_HEAP_PROPERTIES *heap,
        D3D12_HEAP_FLAGS flags, const VkImageCreateInfo *info, VkImage *image)
{
    const struct vkd3d_vk_device_procs *vk_procs = &device->vk_procs;
    const VkImageUsageFlags usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_SAMPLED_BIT;

    /* A size query or a sparse image cannot authorize an export. The
     * dedicated heap is created later; this is intent only, not a grant. */
    if (r && heap && heap->Type == D3D12_HEAP_TYPE_DEFAULT && flags == D3D12_HEAP_FLAG_NONE
            && r->desc.Flags == D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
            && info->imageType == VK_IMAGE_TYPE_2D && !info->flags
            && info->format == VK_FORMAT_R8G8B8A8_UNORM && info->tiling == VK_IMAGE_TILING_OPTIMAL
            && info->extent.depth == 1 && info->arrayLayers == 1 && info->mipLevels == 1
            && info->samples == VK_SAMPLE_COUNT_1_BIT && (info->usage & usage) == usage
            && cwsi_export_extent(device->vk_device, info->extent.width, info->extent.height))
    {
        const VkExportMetalObjectCreateInfoEXT intent = {
            VK_STRUCTURE_TYPE_EXPORT_METAL_OBJECT_CREATE_INFO_EXT, info->pNext,
            VK_EXPORT_METAL_OBJECT_TYPE_METAL_TEXTURE_BIT_EXT
        };
        VkImageCreateInfo candidate = *info;
        VkResult vr;
        candidate.pNext = &intent;
        vr = VK_CALL(vkCreateImage(device->vk_device, &candidate, NULL, image));
        if (vr == VK_SUCCESS) r->flags |= CWSI_EXPORT_CREATED;
        if (vr != VK_ERROR_FORMAT_NOT_SUPPORTED && vr != VK_ERROR_FEATURE_NOT_PRESENT
                && vr != VK_ERROR_EXTENSION_NOT_PRESENT)
            return vr;
    }
    return VK_CALL(vkCreateImage(device->vk_device, info, NULL, image));
}
