#ifndef CW_SCANOUT_HOST_H
#define CW_SCANOUT_HOST_H
#define VK_NO_PROTOTYPES
#define VK_USE_PLATFORM_METAL_EXT
#define COBJMACROS
#define WIDL_C_INLINE_WRAPPERS
#include <vkd3d.h>
#include "internal.h"
#include <string.h>
PFN_vkGetInstanceProcAddr cwsi_mvk(void);

/* Public Vulkan creation chains shared with the CPU-only contract tests. */
static inline VkResult cwsi_create_vk(PFN_vkCreateInstance create,
        const VkInstanceCreateInfo *source, const VkAllocationCallbacks *a, VkInstance *out) {
    if (!create || !source || !out || source->sType!=VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO)
        return VK_ERROR_INITIALIZATION_FAILED;
    VkExportMetalObjectCreateInfoEXT queue={
        .sType=VK_STRUCTURE_TYPE_EXPORT_METAL_OBJECT_CREATE_INFO_EXT,.pNext=source->pNext,
        .exportObjectType=VK_EXPORT_METAL_OBJECT_TYPE_METAL_COMMAND_QUEUE_BIT_EXT};
    VkExportMetalObjectCreateInfoEXT device={
        .sType=VK_STRUCTURE_TYPE_EXPORT_METAL_OBJECT_CREATE_INFO_EXT,.pNext=&queue,
        .exportObjectType=VK_EXPORT_METAL_OBJECT_TYPE_METAL_DEVICE_BIT_EXT};
    VkInstanceCreateInfo info=*source;
    info.pNext=&device;
    return create(&info,a,out);
}

static inline VkImageCreateInfo cwsi_image_info(VkExportMetalObjectCreateInfoEXT *export,
                                                 uint32_t width, uint32_t height) {
    *export=(VkExportMetalObjectCreateInfoEXT){
        .sType=VK_STRUCTURE_TYPE_EXPORT_METAL_OBJECT_CREATE_INFO_EXT,
        .exportObjectType=VK_EXPORT_METAL_OBJECT_TYPE_METAL_TEXTURE_BIT_EXT};
    return (VkImageCreateInfo){
        .sType=VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,.pNext=export,
        .imageType=VK_IMAGE_TYPE_2D,.format=VK_FORMAT_R8G8B8A8_UNORM,
        .extent={width,height,1},.mipLevels=1,.arrayLayers=1,.samples=VK_SAMPLE_COUNT_1_BIT,
        .tiling=VK_IMAGE_TILING_OPTIMAL,.sharingMode=VK_SHARING_MODE_EXCLUSIVE,
        .usage=VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT|VK_IMAGE_USAGE_SAMPLED_BIT|
               VK_IMAGE_USAGE_TRANSFER_SRC_BIT|VK_IMAGE_USAGE_TRANSFER_DST_BIT,
        .initialLayout=VK_IMAGE_LAYOUT_UNDEFINED};
}

static inline struct vkd3d_image_resource_create_info cwsi_resource_info(
        VkImage image, uint32_t width, uint32_t height) {
    return (struct vkd3d_image_resource_create_info){
        .type=VKD3D_STRUCTURE_TYPE_IMAGE_RESOURCE_CREATE_INFO,.vk_image=image,
        .desc={.Dimension=D3D12_RESOURCE_DIMENSION_TEXTURE2D,.Width=width,.Height=height,
               .DepthOrArraySize=1,.MipLevels=1,.Format=DXGI_FORMAT_R8G8B8A8_UNORM,.SampleDesc.Count=1,
               .Layout=D3D12_TEXTURE_LAYOUT_UNKNOWN,.Flags=D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET},
        .flags=VKD3D_RESOURCE_INITIAL_STATE_TRANSITION};
}

static inline uint32_t cwsi_memory(const VkPhysicalDeviceMemoryProperties *p,uint32_t allowed) {
    if (p->memoryTypeCount>VK_MAX_MEMORY_TYPES) return UINT32_MAX;
    for (uint32_t i=0;i<p->memoryTypeCount;i++) {
        VkMemoryPropertyFlags f=p->memoryTypes[i].propertyFlags;
        if ((allowed&(1u<<i)) && (f&VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT) &&
            !(f&(VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT|VK_MEMORY_PROPERTY_LAZILY_ALLOCATED_BIT|
                 VK_MEMORY_PROPERTY_PROTECTED_BIT))) return i;
    }
    return UINT32_MAX;
}
#endif
