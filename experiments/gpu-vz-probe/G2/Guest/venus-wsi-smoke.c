#include <vulkan/vulkan.h>
#include <stdint.h>
#include <stdio.h>

enum { FRAMES = 8, MAX_IMAGES = 8, MAX_EXTENT = 128 };
static const uint64_t timeout_ns = UINT64_C(3000000000);

#define TRY(call) do { \
    VkResult result = (call); \
    if (result != VK_SUCCESS) { \
        fprintf(stderr, "G2_WSI_FAIL stage=%s call=%s result=%d\n", stage, #call, result); \
        goto done; \
    } \
} while (0)

#define REQUIRE(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "G2_WSI_FAIL stage=%s condition=%s\n", stage, #condition); \
        goto done; \
    } \
} while (0)

int main(void)
{
    const char *stage = "instance";
    int status = 1;
    VkInstance instance = VK_NULL_HANDLE;
    VkSurfaceKHR surface = VK_NULL_HANDLE;
    VkDevice device = VK_NULL_HANDLE;
    VkSwapchainKHR chain = VK_NULL_HANDLE;
    VkCommandPool pool = VK_NULL_HANDLE;
    VkFence fence = VK_NULL_HANDLE;
    const char *extensions[] = {VK_KHR_SURFACE_EXTENSION_NAME, VK_EXT_HEADLESS_SURFACE_EXTENSION_NAME};
    const VkApplicationInfo application = {
        .sType = VK_STRUCTURE_TYPE_APPLICATION_INFO,
        .pApplicationName = "g2-venus-wsi-smoke",
        .apiVersion = VK_API_VERSION_1_2,
    };
    const VkInstanceCreateInfo instance_info = {
        .sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &application,
        .enabledExtensionCount = 2, .ppEnabledExtensionNames = extensions,
    };
    TRY(vkCreateInstance(&instance_info, NULL, &instance));

    stage = "surface";
    PFN_vkCreateHeadlessSurfaceEXT create_surface =
        (PFN_vkCreateHeadlessSurfaceEXT)vkGetInstanceProcAddr(instance, "vkCreateHeadlessSurfaceEXT");
    const VkHeadlessSurfaceCreateInfoEXT surface_info = {.sType = VK_STRUCTURE_TYPE_HEADLESS_SURFACE_CREATE_INFO_EXT};
    REQUIRE(create_surface != NULL);
    TRY(create_surface(instance, &surface_info, NULL, &surface));
    puts("G2_WSI_SURFACE headless");

    stage = "physical-device";
    uint32_t count = 1;
    VkPhysicalDevice physical;
    TRY(vkEnumeratePhysicalDevices(instance, &count, &physical));
    REQUIRE(count == 1);
    VkPhysicalDeviceDriverProperties driver = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES};
    VkPhysicalDeviceProperties2 properties = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2, .pNext = &driver};
    vkGetPhysicalDeviceProperties2(physical, &properties);
    REQUIRE(properties.properties.vendorID == 0x106b && driver.driverID == VK_DRIVER_ID_MESA_VENUS &&
        properties.properties.deviceType != VK_PHYSICAL_DEVICE_TYPE_CPU);
    printf("G2_WSI_DEVICE vendor=%u type=%d driver_id=%d\n",
        properties.properties.vendorID, properties.properties.deviceType, driver.driverID);

    stage = "present-queue";
    VkQueueFamilyProperties families[32];
    count = 0;
    vkGetPhysicalDeviceQueueFamilyProperties(physical, &count, NULL);
    REQUIRE(count > 0 && count <= 32);
    vkGetPhysicalDeviceQueueFamilyProperties(physical, &count, families);
    uint32_t family;
    for (family = 0; family < count; ++family) {
        VkBool32 present;
        TRY(vkGetPhysicalDeviceSurfaceSupportKHR(physical, family, surface, &present));
        if (present && (families[family].queueFlags & VK_QUEUE_GRAPHICS_BIT)) break;
    }
    REQUIRE(family < count);
    const float priority = 1.0f;
    const VkDeviceQueueCreateInfo queue_info = {
        .sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueFamilyIndex = family,
        .queueCount = 1, .pQueuePriorities = &priority,
    };
    const char *device_extension = VK_KHR_SWAPCHAIN_EXTENSION_NAME;
    const VkDeviceCreateInfo device_info = {
        .sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info,
        .enabledExtensionCount = 1, .ppEnabledExtensionNames = &device_extension,
    };
    stage = "device";
    TRY(vkCreateDevice(physical, &device_info, NULL, &device));
    VkQueue queue;
    vkGetDeviceQueue(device, family, 0, &queue);

    stage = "surface-capabilities";
    VkSurfaceCapabilitiesKHR caps;
    TRY(vkGetPhysicalDeviceSurfaceCapabilitiesKHR(physical, surface, &caps));
    REQUIRE(caps.supportedUsageFlags & VK_IMAGE_USAGE_TRANSFER_DST_BIT);
    REQUIRE(caps.minImageCount <= MAX_IMAGES && caps.supportedCompositeAlpha != 0);
    VkExtent2D extent = caps.currentExtent;
    if (extent.width == UINT32_MAX) {
        extent = (VkExtent2D){64, 64};
        if (extent.width < caps.minImageExtent.width) extent.width = caps.minImageExtent.width;
        if (extent.height < caps.minImageExtent.height) extent.height = caps.minImageExtent.height;
        if (extent.width > caps.maxImageExtent.width) extent.width = caps.maxImageExtent.width;
        if (extent.height > caps.maxImageExtent.height) extent.height = caps.maxImageExtent.height;
    }
    REQUIRE(extent.width > 0 && extent.width <= MAX_EXTENT && extent.height > 0 && extent.height <= MAX_EXTENT);
    count = 0;
    TRY(vkGetPhysicalDeviceSurfaceFormatsKHR(physical, surface, &count, NULL));
    REQUIRE(count > 0 && count <= 32);
    VkSurfaceFormatKHR formats[32];
    TRY(vkGetPhysicalDeviceSurfaceFormatsKHR(physical, surface, &count, formats));
    uint32_t format;
    for (format = 0; format < count; ++format) {
        if (formats[format].format == VK_FORMAT_B8G8R8A8_UNORM ||
            formats[format].format == VK_FORMAT_R8G8B8A8_UNORM) break;
    }
    REQUIRE(format < count);
    const VkSwapchainCreateInfoKHR chain_info = {
        .sType = VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR, .surface = surface,
        .minImageCount = caps.minImageCount, .imageFormat = formats[format].format,
        .imageColorSpace = formats[format].colorSpace, .imageExtent = extent, .imageArrayLayers = 1,
        .imageUsage = VK_IMAGE_USAGE_TRANSFER_DST_BIT, .imageSharingMode = VK_SHARING_MODE_EXCLUSIVE,
        .preTransform = caps.currentTransform, .presentMode = VK_PRESENT_MODE_FIFO_KHR, .clipped = VK_TRUE,
        .compositeAlpha = caps.supportedCompositeAlpha & (0u - caps.supportedCompositeAlpha),
    };
    stage = "swapchain";
    TRY(vkCreateSwapchainKHR(device, &chain_info, NULL, &chain));
    VkImage images[MAX_IMAGES];
    count = MAX_IMAGES;
    TRY(vkGetSwapchainImagesKHR(device, chain, &count, images));
    REQUIRE(count > 0 && count <= MAX_IMAGES);
    printf("G2_WSI_SWAPCHAIN images=%u width=%u height=%u\n", count, extent.width, extent.height);

    stage = "command-resources";
    const VkCommandPoolCreateInfo pool_info = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .queueFamilyIndex = family,
        .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
    };
    TRY(vkCreateCommandPool(device, &pool_info, NULL, &pool));
    VkCommandBuffer command;
    const VkCommandBufferAllocateInfo alloc = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
        .commandPool = pool, .level = VK_COMMAND_BUFFER_LEVEL_PRIMARY, .commandBufferCount = 1,
    };
    TRY(vkAllocateCommandBuffers(device, &alloc, &command));
    const VkFenceCreateInfo fence_info = {.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO};
    TRY(vkCreateFence(device, &fence_info, NULL, &fence));

    for (unsigned frame = 1; frame <= FRAMES; ++frame) {
        uint32_t index;
        stage = "acquire";
        TRY(vkAcquireNextImageKHR(device, chain, timeout_ns, VK_NULL_HANDLE, fence, &index));
        REQUIRE(index < count);
        TRY(vkWaitForFences(device, 1, &fence, VK_TRUE, timeout_ns));
        TRY(vkResetFences(device, 1, &fence));

        stage = "clear";
        const VkCommandBufferBeginInfo begin = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
        TRY(vkBeginCommandBuffer(command, &begin));
        VkImageMemoryBarrier barrier = {
            .sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .dstAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT,
            .oldLayout = VK_IMAGE_LAYOUT_UNDEFINED, .newLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
            .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
            .image = images[index], .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1},
        };
        vkCmdPipelineBarrier(command, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT,
            0, 0, NULL, 0, NULL, 1, &barrier);
        const VkClearColorValue color = {.float32 = {frame & 1u, (frame & 1u) == 0, 0.0f, 1.0f}};
        vkCmdClearColorImage(command, barrier.image, barrier.newLayout, &color, 1, &barrier.subresourceRange);
        barrier.srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT;
        barrier.dstAccessMask = 0;
        barrier.oldLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
        barrier.newLayout = VK_IMAGE_LAYOUT_PRESENT_SRC_KHR;
        vkCmdPipelineBarrier(command, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT,
            0, 0, NULL, 0, NULL, 1, &barrier);
        TRY(vkEndCommandBuffer(command));
        const VkSubmitInfo submit = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &command};
        TRY(vkQueueSubmit(queue, 1, &submit, fence));
        TRY(vkWaitForFences(device, 1, &fence, VK_TRUE, timeout_ns));
        TRY(vkResetFences(device, 1, &fence));

        stage = "present";
        // The render fence has already completed; there is no present semaphore to recycle.
        const VkPresentInfoKHR present = {
            .sType = VK_STRUCTURE_TYPE_PRESENT_INFO_KHR, .swapchainCount = 1, .pSwapchains = &chain, .pImageIndices = &index,
        };
        TRY(vkQueuePresentKHR(queue, &present));
        printf("G2_WSI_FRAME frame=%u image=%u\n", frame, index);
    }

    stage = "idle";
    TRY(vkDeviceWaitIdle(device));
    status = 0;
done:
    if (device != VK_NULL_HANDLE) vkDeviceWaitIdle(device);
    if (fence != VK_NULL_HANDLE) vkDestroyFence(device, fence, NULL);
    if (pool != VK_NULL_HANDLE) vkDestroyCommandPool(device, pool, NULL);
    if (chain != VK_NULL_HANDLE) vkDestroySwapchainKHR(device, chain, NULL);
    if (device != VK_NULL_HANDLE) vkDestroyDevice(device, NULL);
    if (surface != VK_NULL_HANDLE) vkDestroySurfaceKHR(instance, surface, NULL);
    if (instance != VK_NULL_HANDLE) vkDestroyInstance(instance, NULL);
    if (status == 0) printf("G2_WSI_PASS frames=%d\n", FRAMES);
    return status;
}
