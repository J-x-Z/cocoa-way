// Report a single, explicitly selected driver's capabilities. This does not
// import any files or advertise formats to a Wayland client.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <vulkan/vulkan.h>

static int has(const VkExtensionProperties *exts, uint32_t count, const char *name) {
    for (uint32_t i = 0; i < count; ++i)
        if (!strcmp(exts[i].extensionName, name)) return 1;
    return 0;
}

static void image_caps(VkPhysicalDevice gpu, VkExternalMemoryHandleTypeFlagBits type,
                       VkFormat format, VkImageTiling tiling, VkImageUsageFlags usage) {
    VkPhysicalDeviceImageDrmFormatModifierInfoEXT linear = {
        .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_IMAGE_DRM_FORMAT_MODIFIER_INFO_EXT,
        .drmFormatModifier = 0, .sharingMode = VK_SHARING_MODE_EXCLUSIVE
    };
    VkPhysicalDeviceExternalImageFormatInfo external = {
        .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_IMAGE_FORMAT_INFO,
        .handleType = type
    };
    if (tiling == VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT) external.pNext = &linear;
    VkPhysicalDeviceImageFormatInfo2 in = {
        .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_IMAGE_FORMAT_INFO_2,
        .pNext = &external, .format = format, .type = VK_IMAGE_TYPE_2D,
        .tiling = tiling, .usage = usage
    };
    VkExternalImageFormatProperties props = {
        .sType = VK_STRUCTURE_TYPE_EXTERNAL_IMAGE_FORMAT_PROPERTIES
    };
    VkImageFormatProperties2 out = {
        .sType = VK_STRUCTURE_TYPE_IMAGE_FORMAT_PROPERTIES_2, .pNext = &props
    };
    VkResult result = vkGetPhysicalDeviceImageFormatProperties2(gpu, &in, &out);
    VkExternalMemoryProperties p = props.externalMemoryProperties;
    printf("image handle=%#x format=%d tiling=%d usage=%#x result=%d features=%#x compatible=%#x\n",
           type, format, tiling, usage, result, p.externalMemoryFeatures, p.compatibleHandleTypes);
}

int main(void) {
    if (!getenv("VK_DRIVER_FILES") || !*getenv("VK_DRIVER_FILES")) {
        fputs("Select one ICD via VK_DRIVER_FILES\n", stderr);
        return 2;
    }
    VkApplicationInfo app = { .sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_1 };
    VkInstanceCreateInfo create = { .sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app };
    VkInstance instance;
    VkResult rc = vkCreateInstance(&create, NULL, &instance);
    if (rc != VK_SUCCESS) {
        fprintf(stderr, "vkCreateInstance: %d\n", rc);
        return 1;
    }
    int status = 1;
    uint32_t n = 1;
    VkPhysicalDevice gpu;
    VkExtensionProperties *exts = NULL;
    if (vkEnumeratePhysicalDevices(instance, &n, &gpu) || n != 1) goto out;
    VkPhysicalDeviceProperties p;
    vkGetPhysicalDeviceProperties(gpu, &p);
    printf("device=%s vendor=%#x api=%u.%u.%u driver=%u\n", p.deviceName, p.vendorID,
           VK_API_VERSION_MAJOR(p.apiVersion), VK_API_VERSION_MINOR(p.apiVersion),
           VK_API_VERSION_PATCH(p.apiVersion), p.driverVersion);
    if (p.apiVersion < VK_API_VERSION_1_1 ||
        vkEnumerateDeviceExtensionProperties(gpu, NULL, &n, NULL) || !n || n > 8192) goto out;
    exts = calloc(n, sizeof(*exts));
    if (!exts || vkEnumerateDeviceExtensionProperties(gpu, NULL, &n, exts)) goto out;
    const char *names[] = {
        "VK_EXT_image_drm_format_modifier", "VK_EXT_external_memory_dma_buf",
        "VK_KHR_external_memory_fd", "VK_KHR_external_semaphore_fd",
        "VK_EXT_metal_objects", "VK_KHR_image_format_list",
        "VK_EXT_external_memory_metal", "VK_EXT_external_memory_host",
        "VK_KHR_timeline_semaphore", "VK_KHR_synchronization2"
    };
    for (size_t i = 0; i < sizeof(names) / sizeof(*names); ++i)
        printf("%s=%d\n", names[i], has(exts, n, names[i]));
    VkFormat formats[] = { VK_FORMAT_B8G8R8A8_UNORM, VK_FORMAT_R8G8B8A8_UNORM };
    for (size_t i = 0; i < sizeof(formats) / sizeof(*formats); ++i) {
        if (has(exts, n, "VK_EXT_image_drm_format_modifier") &&
            has(exts, n, "VK_EXT_external_memory_dma_buf") && has(exts, n, "VK_KHR_external_memory_fd"))
            image_caps(gpu, VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT, formats[i],
                       VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT, VK_IMAGE_USAGE_SAMPLED_BIT);
        if (has(exts, n, "VK_EXT_external_memory_metal")) {
            for (unsigned t = 0; t < 2; ++t) {
                VkImageTiling tiling = t ? VK_IMAGE_TILING_LINEAR : VK_IMAGE_TILING_OPTIMAL;
                image_caps(gpu, VK_EXTERNAL_MEMORY_HANDLE_TYPE_MTLTEXTURE_BIT_EXT, formats[i],
                           tiling, VK_IMAGE_USAGE_SAMPLED_BIT);
                image_caps(gpu, VK_EXTERNAL_MEMORY_HANDLE_TYPE_MTLTEXTURE_BIT_EXT, formats[i],
                           tiling, VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT);
            }
        }
    }
    const struct { const char *name; VkExternalMemoryHandleTypeFlagBits handle; } buffers[] = {
        { "VK_EXT_external_memory_metal", VK_EXTERNAL_MEMORY_HANDLE_TYPE_MTLBUFFER_BIT_EXT },
        { "VK_EXT_external_memory_metal", VK_EXTERNAL_MEMORY_HANDLE_TYPE_MTLHEAP_BIT_EXT },
        { "VK_EXT_external_memory_host", VK_EXTERNAL_MEMORY_HANDLE_TYPE_HOST_ALLOCATION_BIT_EXT }
    };
    for (size_t i = 0; i < sizeof(buffers) / sizeof(*buffers); ++i) {
        if (!has(exts, n, buffers[i].name)) continue;
        VkPhysicalDeviceExternalBufferInfo in = {
            .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_BUFFER_INFO,
            .usage = VK_BUFFER_USAGE_TRANSFER_DST_BIT | VK_BUFFER_USAGE_TRANSFER_SRC_BIT,
            .handleType = buffers[i].handle
        };
        VkExternalBufferProperties out = { .sType = VK_STRUCTURE_TYPE_EXTERNAL_BUFFER_PROPERTIES };
        vkGetPhysicalDeviceExternalBufferProperties(gpu, &in, &out);
        printf("buffer handle=%#x usage=%#x features=%#x compatible=%#x\n", in.handleType, in.usage,
               out.externalMemoryProperties.externalMemoryFeatures, out.externalMemoryProperties.compatibleHandleTypes);
    }
    status = 0;
out:
    free(exts);
    vkDestroyInstance(instance, NULL);
    return status;
}
