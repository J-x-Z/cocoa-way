#ifndef CW_HOST_BUFFER_H
#define CW_HOST_BUFFER_H
#include <stdbool.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <vulkan/vulkan.h>

static const VkExternalMemoryHandleTypeFlagBits hostType =
    VK_EXTERNAL_MEMORY_HANDLE_TYPE_HOST_ALLOCATION_BIT_EXT;

typedef struct {
    VkInstance instance;
    VkPhysicalDevice physical;
    VkDevice device;
    VkQueue queue;
    VkBuffer buffer;
    VkDeviceMemory memory;
    VkCommandPool pool;
    VkCommandBuffer cmd;
    VkFence fence;
    size_t size;
    void *pages;
} Producer;

#define REQUIRE(test) do { if (!(test)) { fprintf(stderr, "failed: %s\n", #test); return false; } } while (0)
#define VK(call) do { VkResult r = (call); if (r != VK_SUCCESS) { fprintf(stderr, "%s: %d\n", #call, r); return false; } } while (0)

// When pages is non-null, it is borrowed, not reallocated or cleared. The
// caller must retain the mapping through closeProducer, including on failure.
static bool openProducer(Producer *p, void *pages, size_t capacity, size_t bytes, VkBufferUsageFlags usage) {
    VkApplicationInfo ai = { .sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_1 };
    VkInstanceCreateInfo ic = { .sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &ai };
    VK(vkCreateInstance(&ic, NULL, &p->instance));
    uint32_t count = 1;
    VK(vkEnumeratePhysicalDevices(p->instance, &count, &p->physical));
    REQUIRE(count == 1);
    VkPhysicalDeviceExternalMemoryHostPropertiesEXT host = {
        .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_MEMORY_HOST_PROPERTIES_EXT
    };
    VkPhysicalDeviceProperties2 props = { .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2, .pNext = &host };
    vkGetPhysicalDeviceProperties2(p->physical, &props);
    REQUIRE(props.properties.vendorID == 0x106b && props.properties.apiVersion >= VK_API_VERSION_1_1);
    VkQueueFamilyProperties families[32];
    count = 32;
    vkGetPhysicalDeviceQueueFamilyProperties(p->physical, &count, families);
    uint32_t family = 0;
    VkQueueFlags required = (usage & VK_BUFFER_USAGE_STORAGE_BUFFER_BIT)
        ? VK_QUEUE_COMPUTE_BIT : VK_QUEUE_GRAPHICS_BIT;
    while (family < count && !(families[family].queueFlags & required)) ++family;
    REQUIRE(family < count);
    float priority = 1;
    VkDeviceQueueCreateInfo q = {
        .sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueFamilyIndex = family,
        .queueCount = 1, .pQueuePriorities = &priority
    };
    const char *extension = VK_EXT_EXTERNAL_MEMORY_HOST_EXTENSION_NAME;
    VkDeviceCreateInfo dc = {
        .sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .queueCreateInfoCount = 1,
        .pQueueCreateInfos = &q, .enabledExtensionCount = 1, .ppEnabledExtensionNames = &extension
    };
    VK(vkCreateDevice(p->physical, &dc, NULL, &p->device));
    vkGetDeviceQueue(p->device, family, 0, &p->queue);

    VkPhysicalDeviceExternalBufferInfo info = {
        .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_BUFFER_INFO, .handleType = hostType,
        .usage = usage
    };
    VkExternalBufferProperties bp = { .sType = VK_STRUCTURE_TYPE_EXTERNAL_BUFFER_PROPERTIES };
    vkGetPhysicalDeviceExternalBufferProperties(p->physical, &info, &bp);
    VkExternalMemoryProperties caps = bp.externalMemoryProperties;
    REQUIRE((caps.compatibleHandleTypes & hostType) &&
            (caps.externalMemoryFeatures & VK_EXTERNAL_MEMORY_FEATURE_IMPORTABLE_BIT));
    VkExternalMemoryBufferCreateInfo ext = {
        .sType = VK_STRUCTURE_TYPE_EXTERNAL_MEMORY_BUFFER_CREATE_INFO, .handleTypes = hostType
    };
    VkBufferCreateInfo bc = {
        .sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .pNext = &ext,
        .size = bytes, .usage = info.usage, .sharingMode = VK_SHARING_MODE_EXCLUSIVE
    };
    VK(vkCreateBuffer(p->device, &bc, NULL, &p->buffer));
    VkMemoryRequirements req;
    vkGetBufferMemoryRequirements(p->device, p->buffer, &req);
    REQUIRE(req.size >= bytes && req.size <= (32 << 20) && host.minImportedHostPointerAlignment > 0);
    size_t align = (size_t)getpagesize();
    if (align < host.minImportedHostPointerAlignment) align = host.minImportedHostPointerAlignment;
    REQUIRE(align <= (16 << 20) && !(align & (align - 1)));
    p->size = (req.size + align - 1) & ~(align - 1);
    if (pages) {
        REQUIRE(p->size <= capacity && ((uintptr_t)pages % align) == 0);
        p->pages = pages;
    } else {
        REQUIRE(posix_memalign(&p->pages, align, p->size) == 0);
        memset(p->pages, 0, p->size);
    }

    PFN_vkGetMemoryHostPointerPropertiesEXT getProperties =
        (PFN_vkGetMemoryHostPointerPropertiesEXT)vkGetDeviceProcAddr(p->device, "vkGetMemoryHostPointerPropertiesEXT");
    REQUIRE(getProperties);
    VkMemoryHostPointerPropertiesEXT hp = { .sType = VK_STRUCTURE_TYPE_MEMORY_HOST_POINTER_PROPERTIES_EXT };
    VK(getProperties(p->device, hostType, p->pages, &hp));
    VkPhysicalDeviceMemoryProperties mem;
    vkGetPhysicalDeviceMemoryProperties(p->physical, &mem);
    uint32_t compatible = req.memoryTypeBits & hp.memoryTypeBits;
    VkMemoryPropertyFlags needed = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
    uint32_t type = 0;
    while (type < mem.memoryTypeCount &&
            (!(compatible & (1u << type)) || (mem.memoryTypes[type].propertyFlags & needed) != needed)) ++type;
    REQUIRE(type < mem.memoryTypeCount);
    VkMemoryDedicatedAllocateInfo dedicated = {
        .sType = VK_STRUCTURE_TYPE_MEMORY_DEDICATED_ALLOCATE_INFO, .buffer = p->buffer
    };
    VkImportMemoryHostPointerInfoEXT imp = {
        .sType = VK_STRUCTURE_TYPE_IMPORT_MEMORY_HOST_POINTER_INFO_EXT,
        .handleType = hostType, .pHostPointer = p->pages
    };
    if (caps.externalMemoryFeatures & VK_EXTERNAL_MEMORY_FEATURE_DEDICATED_ONLY_BIT) {
        REQUIRE(req.size == p->size);
        imp.pNext = &dedicated;
    }
    VkMemoryAllocateInfo ma = {
        .sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .pNext = &imp,
        .allocationSize = p->size, .memoryTypeIndex = type
    };
    VK(vkAllocateMemory(p->device, &ma, NULL, &p->memory));
    VK(vkBindBufferMemory(p->device, p->buffer, p->memory, 0));
    VkCommandPoolCreateInfo pool = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
        .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT, .queueFamilyIndex = family
    };
    VK(vkCreateCommandPool(p->device, &pool, NULL, &p->pool));
    VkCommandBufferAllocateInfo ca = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = p->pool,
        .level = VK_COMMAND_BUFFER_LEVEL_PRIMARY, .commandBufferCount = 1
    };
    VK(vkAllocateCommandBuffers(p->device, &ca, &p->cmd));
    VkFenceCreateInfo fi = { .sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO };
    VK(vkCreateFence(p->device, &fi, NULL, &p->fence));
    fprintf(stderr, "host-buffer device=%s payload=%zu allocation=%zu align=%zu coherent=1 memory_type=%u\n",
            props.properties.deviceName, bytes, p->size, align, type);
    return true;
}

static VkResult finishProducer(Producer *p) {
    VkResult r = vkWaitForFences(p->device, 1, &p->fence, VK_TRUE, 3000000000ull);
    if (r != VK_SUCCESS && r != VK_ERROR_DEVICE_LOST) {
        // Any failed wait can leave a submission pending. Never unmap its pages.
        VkResult idle = vkDeviceWaitIdle(p->device);
        if (idle != VK_SUCCESS && idle != VK_ERROR_DEVICE_LOST) abort();
    }
    return r;
}

static void closeProducer(Producer *p) {
    if (p->device) {
        vkDestroyFence(p->device, p->fence, NULL);
        vkDestroyCommandPool(p->device, p->pool, NULL);
        vkDestroyBuffer(p->device, p->buffer, NULL);
        vkFreeMemory(p->device, p->memory, NULL);
        vkDestroyDevice(p->device, NULL);
    }
    if (p->instance) vkDestroyInstance(p->instance, NULL);
}
#endif
