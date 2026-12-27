// Same-process KK lab, no window. A Metal heap handle is not a texture handle.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#define VK_USE_PLATFORM_METAL_EXT
#include <vulkan/vulkan.h>
#include <dlfcn.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { W = 960, H = 540, BYTES = W * H * 4 };
static const VkExternalMemoryHandleTypeFlagBits heapBit = VK_EXTERNAL_MEMORY_HANDLE_TYPE_MTLHEAP_BIT_EXT;
static const VkImageUsageFlags usage = VK_IMAGE_USAGE_SAMPLED_BIT |
    VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT;

#define REQUIRE(cond, reason) do { if (!(cond)) { fprintf(stderr, "%s\n", reason); return 0; } } while (0)
#define VK(expr) do { VkResult rc = (expr); if (rc != VK_SUCCESS) { \
    fprintf(stderr, "%s: VkResult=%d\n", #expr, rc); return 0; } } while (0)

static VkInstance instance;
static VkPhysicalDevice gpu;
static VkDevice dev;
static uint32_t family;
static VkQueue queue;
static VkImage image[2];
static VkDeviceMemory memory[2];
static VkCommandPool pool;
static VkBuffer staging;
static VkDeviceMemory host;
static uint32_t *mapped;

static int init(void) {
    const char *icd = getenv("VK_DRIVER_FILES"), *loader = getenv("COCOA_WAY_VULKAN_LOADER");
    Dl_info loaded;
    char want[PATH_MAX], got[PATH_MAX];
    REQUIRE(icd && *icd && !strchr(icd, ':') && loader && realpath(loader, want) &&
            dladdr((void *)vkCreateInstance, &loaded) && realpath(loaded.dli_fname, got) &&
            !strcmp(want, got), "select one KK ICD and its private loader");
    VkApplicationInfo app = { VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_2 };
    VkInstanceCreateInfo ci = { VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app };
    VK(vkCreateInstance(&ci, NULL, &instance));
    uint32_t n = 1;
    VK(vkEnumeratePhysicalDevices(instance, &n, &gpu));
    REQUIRE(n == 1, "expected exactly one physical device");
    VkPhysicalDeviceDriverProperties driver = { VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES };
    VkPhysicalDeviceProperties2 props = { VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2, &driver };
    vkGetPhysicalDeviceProperties2(gpu, &props);
    printf("gpu=%s driver=%s id=%d\n", props.properties.deviceName, driver.driverName, driver.driverID);
    REQUIRE(driver.driverID == VK_DRIVER_ID_MESA_KOSMICKRISP, "not KosmicKrisp");
    VkQueueFamilyProperties q[32];
    n = 32;
    vkGetPhysicalDeviceQueueFamilyProperties(gpu, &n, q);
    for (family = 0; family < n && !(q[family].queueFlags & VK_QUEUE_GRAPHICS_BIT); ++family) {}
    REQUIRE(family < n, "no graphics queue");
    float priority = 1;
    VkDeviceQueueCreateInfo qi = { VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
        .queueFamilyIndex = family, .queueCount = 1, .pQueuePriorities = &priority };
    const char *ext = VK_EXT_EXTERNAL_MEMORY_METAL_EXTENSION_NAME;
    VkDeviceCreateInfo di = { VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .queueCreateInfoCount = 1,
        .pQueueCreateInfos = &qi, .enabledExtensionCount = 1, .ppEnabledExtensionNames = &ext };
    VK(vkCreateDevice(gpu, &di, NULL, &dev));
    vkGetDeviceQueue(dev, family, 0, &queue);
    return 1;
}

static int supports(VkFormat fmt, VkImageTiling tiling, VkExternalMemoryHandleTypeFlagBits handle) {
    VkPhysicalDeviceExternalImageFormatInfo ext = {
        VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_IMAGE_FORMAT_INFO, .handleType = handle };
    VkPhysicalDeviceImageFormatInfo2 in = { VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_IMAGE_FORMAT_INFO_2, &ext,
        .format = fmt, .type = VK_IMAGE_TYPE_2D, .tiling = tiling, .usage = usage,
        .flags = handle == heapBit ? VK_IMAGE_CREATE_ALIAS_BIT : 0 };
    VkExternalImageFormatProperties out = { VK_STRUCTURE_TYPE_EXTERNAL_IMAGE_FORMAT_PROPERTIES };
    VkImageFormatProperties2 props = { VK_STRUCTURE_TYPE_IMAGE_FORMAT_PROPERTIES_2, &out };
    VkResult rc = vkGetPhysicalDeviceImageFormatProperties2(gpu, &in, &props);
    VkExternalMemoryProperties p = out.externalMemoryProperties;
    printf("%s image=%d tiling=%d usage=%#x alias=%d rc=%d features=%#x compatible=%#x\n",
           handle == heapBit ? "MTLHEAP" : "MTLTEXTURE", fmt, tiling, usage, !!in.flags, rc,
           p.externalMemoryFeatures, p.compatibleHandleTypes);
    VkExternalMemoryFeatureFlags both = VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT |
                                        VK_EXTERNAL_MEMORY_FEATURE_IMPORTABLE_BIT;
    VkImageFormatProperties lim = props.imageFormatProperties;
    return rc == VK_SUCCESS && (p.compatibleHandleTypes & handle) &&
        (p.externalMemoryFeatures & both) == both &&
        !(p.externalMemoryFeatures & VK_EXTERNAL_MEMORY_FEATURE_DEDICATED_ONLY_BIT) &&
        lim.maxExtent.width >= W && lim.maxExtent.height >= H &&
        (lim.sampleCounts & VK_SAMPLE_COUNT_1_BIT) && lim.maxResourceSize >= BYTES;
}

static uint32_t memory_type(uint32_t bits, VkMemoryPropertyFlags need) {
    VkPhysicalDeviceMemoryProperties props;
    vkGetPhysicalDeviceMemoryProperties(gpu, &props);
    for (uint32_t i = 0; i < props.memoryTypeCount; ++i) {
        VkMemoryPropertyFlags flags = props.memoryTypes[i].propertyFlags;
        if ((bits & (1u << i)) && (flags & need) == need &&
            !(flags & (VK_MEMORY_PROPERTY_LAZILY_ALLOCATED_BIT | VK_MEMORY_PROPERTY_PROTECTED_BIT)))
            return i;
    }
    return UINT32_MAX;
}

static int bind_aliases(VkFormat format) {
    PFN_vkGetMemoryMetalHandleEXT get = (PFN_vkGetMemoryMetalHandleEXT)
        vkGetDeviceProcAddr(dev, "vkGetMemoryMetalHandleEXT");
    REQUIRE(get, "vkGetMemoryMetalHandleEXT unavailable");
    VkExternalMemoryImageCreateInfo ext = {
        VK_STRUCTURE_TYPE_EXTERNAL_MEMORY_IMAGE_CREATE_INFO, .handleTypes = heapBit };
    VkImageCreateInfo ci = { VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, &ext,
        .flags = VK_IMAGE_CREATE_ALIAS_BIT, .imageType = VK_IMAGE_TYPE_2D, .format = format,
        .extent = { W, H, 1 }, .mipLevels = 1, .arrayLayers = 1, .samples = VK_SAMPLE_COUNT_1_BIT,
        .tiling = VK_IMAGE_TILING_OPTIMAL, .usage = usage, .sharingMode = VK_SHARING_MODE_EXCLUSIVE,
        .initialLayout = VK_IMAGE_LAYOUT_UNDEFINED };
    VkMemoryRequirements req = {0};
    for (int i = 0; i < 2; ++i) {
        VK(vkCreateImage(dev, &ci, NULL, &image[i]));
        VkImageMemoryRequirementsInfo2 in = {
            VK_STRUCTURE_TYPE_IMAGE_MEMORY_REQUIREMENTS_INFO_2, .image = image[i] };
        VkMemoryDedicatedRequirements dedicated = { VK_STRUCTURE_TYPE_MEMORY_DEDICATED_REQUIREMENTS };
        VkMemoryRequirements2 out = { VK_STRUCTURE_TYPE_MEMORY_REQUIREMENTS_2, &dedicated };
        vkGetImageMemoryRequirements2(dev, &in, &out);
        VkMemoryRequirements r = out.memoryRequirements;
        REQUIRE(!dedicated.requiresDedicatedAllocation && r.size && r.size <= (64u << 20),
                "unexpected image allocation requirements");
        if (!i) req = r;
        REQUIRE(req.size == r.size && req.alignment == r.alignment, "incompatible placements");
        req.memoryTypeBits &= r.memoryTypeBits;
    }
    uint32_t type = memory_type(req.memoryTypeBits, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT);
    REQUIRE(type != UINT32_MAX, "no compatible device memory type");
    printf("image=%d size=%dx%d bytes=%llu align=%llu type=%u offset=0\n",
           format, W, H, req.size, req.alignment, type);
    VkExportMemoryAllocateInfo exportInfo = {
        VK_STRUCTURE_TYPE_EXPORT_MEMORY_ALLOCATE_INFO, .handleTypes = heapBit };
    VkMemoryAllocateInfo alloc = { VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, &exportInfo,
        .allocationSize = req.size, .memoryTypeIndex = type };
    VK(vkAllocateMemory(dev, &alloc, NULL, &memory[0]));
    VK(vkBindImageMemory(dev, image[0], memory[0], 0));
    VkMemoryGetMetalHandleInfoEXT handleInfo = {
        VK_STRUCTURE_TYPE_MEMORY_GET_METAL_HANDLE_INFO_EXT, .memory = memory[0], .handleType = heapBit };
    void *handle = NULL;
    VK(get(dev, &handleInfo, &handle));
    id<MTLHeap> heap = (__bridge id<MTLHeap>)handle;
    REQUIRE([heap conformsToProtocol:@protocol(MTLHeap)], "not an MTLHeap");
    printf("export=MTLHeap device=%s type=%lu storage=%lu heap_bytes=%lu\n",
           heap.device.name.UTF8String, (unsigned long)heap.type,
           (unsigned long)heap.storageMode, (unsigned long)heap.size);
    REQUIRE(heap.type == MTLHeapTypePlacement && heap.size >= req.size, "no compatible placement heap");
    // Placement feasibility only: neither equal size nor offset proves that
    // another Metal texture has the driver's layout or preserves its contents.
    MTLPixelFormat metalFormat = format == VK_FORMAT_B8G8R8A8_UNORM
        ? MTLPixelFormatBGRA8Unorm : MTLPixelFormatRGBA8Unorm;
    MTLTextureDescriptor *desc = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:metalFormat
        width:W height:H mipmapped:NO];
    desc.resourceOptions = heap.resourceOptions;
    desc.usage = MTLTextureUsageShaderRead;
    MTLSizeAndAlign native = [heap.device heapTextureSizeAndAlignWithDescriptor:desc];
    printf("native_descriptor_bytes=%lu align=%lu fits_at_zero=%d layout_equivalence=unknown\n",
           (unsigned long)native.size, (unsigned long)native.align,
           native.size && native.align && native.size <= heap.size);

    // Vulkan-origin handle: keep the original allocation alive, reuse its exact
    // size and type on the same device. Do not allocate a native texture over it.
    VkImportMemoryMetalHandleInfoEXT importInfo = {
        VK_STRUCTURE_TYPE_IMPORT_MEMORY_METAL_HANDLE_INFO_EXT, .handleType = heapBit, .handle = handle };
    alloc.pNext = &importInfo;
    VK(vkAllocateMemory(dev, &alloc, NULL, &memory[1]));
    VK(vkBindImageMemory(dev, image[1], memory[1], 0));
    printf("import=ok separate_memory=%d\n", memory[0] != memory[1]);
    return 1;
}

static uint32_t pixel(unsigned pos, unsigned frame) {
    unsigned x = pos % W, y = pos / W;
    return 0xff000000u | (((x ^ y ^ (frame * 97)) & 255) << 16) |
           (((y * 3 + frame * 11) & 255) << 8) | ((x + frame * 47) & 255);
}

static void transfer_barrier(VkCommandBuffer cb) {
    // A global dependency covers both handles, including write -> alias read.
    VkMemoryBarrier barrier = { VK_STRUCTURE_TYPE_MEMORY_BARRIER,
        .srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT,
        .dstAccessMask = VK_ACCESS_TRANSFER_READ_BIT | VK_ACCESS_TRANSFER_WRITE_BIT };
    vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT,
                         0, 1, &barrier, 0, NULL, 0, NULL);
}

static int verify_pixels(void) {
    enum { FRAMES = 3, PIXELS = W * H };
    VkBufferCreateInfo bi = { VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = 2 * FRAMES * BYTES,
        .usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT,
        .sharingMode = VK_SHARING_MODE_EXCLUSIVE };
    VK(vkCreateBuffer(dev, &bi, NULL, &staging));
    VkMemoryRequirements r;
    vkGetBufferMemoryRequirements(dev, staging, &r);
    uint32_t type = memory_type(r.memoryTypeBits, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT |
                                                 VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
    REQUIRE(type != UINT32_MAX, "no coherent staging type");
    VkMemoryDedicatedAllocateInfo dedicated = {
        VK_STRUCTURE_TYPE_MEMORY_DEDICATED_ALLOCATE_INFO, .buffer = staging };
    VkMemoryAllocateInfo alloc = { VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, &dedicated,
        .allocationSize = r.size, .memoryTypeIndex = type };
    VK(vkAllocateMemory(dev, &alloc, NULL, &host));
    VK(vkBindBufferMemory(dev, staging, host, 0));
    void *ptr = NULL;
    VK(vkMapMemory(dev, host, 0, VK_WHOLE_SIZE, 0, &ptr));
    mapped = ptr;
    memset(mapped + FRAMES * PIXELS, 0, FRAMES * BYTES);
    for (unsigned f = 0; f < FRAMES; ++f)
        for (unsigned p = 0; p < PIXELS; ++p) mapped[f * PIXELS + p] = pixel(p, f);

    VkCommandPoolCreateInfo pi = { VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .queueFamilyIndex = family };
    VK(vkCreateCommandPool(dev, &pi, NULL, &pool));
    VkCommandBufferAllocateInfo ai = { VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
        .commandPool = pool, .level = VK_COMMAND_BUFFER_LEVEL_PRIMARY, .commandBufferCount = 1 };
    VkCommandBuffer cb;
    VK(vkAllocateCommandBuffers(dev, &ai, &cb));
    VkCommandBufferBeginInfo begin = { VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
        .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT };
    VK(vkBeginCommandBuffer(cb, &begin));
    // Both initial discards precede the first write. No external queue accesses
    // this payload: only identical Vulkan aliases on one queue, kept GENERAL.
    for (int i = 0; i < 2; ++i) {
        VkImageMemoryBarrier init = { VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
            .srcAccessMask = VK_ACCESS_MEMORY_WRITE_BIT,
            .dstAccessMask = VK_ACCESS_MEMORY_READ_BIT | VK_ACCESS_MEMORY_WRITE_BIT,
            .oldLayout = VK_IMAGE_LAYOUT_UNDEFINED, .newLayout = VK_IMAGE_LAYOUT_GENERAL,
            .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
            .image = image[i], .subresourceRange = { VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1 } };
        vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT,
                             0, 0, NULL, 0, NULL, 1, &init);
    }
    for (unsigned f = 0; f < FRAMES; ++f) {
        VkBufferImageCopy region = { .bufferOffset = f * BYTES,
            .imageSubresource = { VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1 }, .imageExtent = { W, H, 1 } };
        vkCmdCopyBufferToImage(cb, staging, image[f % 2], VK_IMAGE_LAYOUT_GENERAL, 1, &region);
        transfer_barrier(cb);
        region.bufferOffset = (FRAMES + f) * BYTES;
        vkCmdCopyImageToBuffer(cb, image[1 - f % 2], VK_IMAGE_LAYOUT_GENERAL, staging, 1, &region);
        if (f + 1 < FRAMES) transfer_barrier(cb);
    }
    VkMemoryBarrier read = { VK_STRUCTURE_TYPE_MEMORY_BARRIER,
        .srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT, .dstAccessMask = VK_ACCESS_HOST_READ_BIT };
    vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_HOST_BIT,
                         0, 1, &read, 0, NULL, 0, NULL);
    VK(vkEndCommandBuffer(cb));
    VkSubmitInfo submit = { VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb };
    VK(vkQueueSubmit(queue, 1, &submit, VK_NULL_HANDLE));
    VK(vkQueueWaitIdle(queue));
    unsigned errors = 0;
    for (unsigned f = 0; f < FRAMES; ++f) {
        const uint32_t *out = mapped + (FRAMES + f) * PIXELS;
        unsigned mismatches = 0;
        for (unsigned p = 0; p < PIXELS; ++p) mismatches += out[p] != pixel(p, f);
        printf("frame=%u writer=%u reader=%u first=%08x pixels=%u mismatches=%u\n",
               f, f % 2, 1 - f % 2, out[0], PIXELS, mismatches);
        errors += mismatches;
    }
    printf("vk_alias_pixels=%s native_MTLTexture=not_tested\n", errors ? "fail" : "pass");
    return !errors;
}

static int probe(void) {
    VkFormat formats[] = { VK_FORMAT_B8G8R8A8_UNORM, VK_FORMAT_R8G8B8A8_UNORM };
    VkFormat selected = VK_FORMAT_UNDEFINED;
    for (int i = 0; i < 2; ++i) {
        if (supports(formats[i], VK_IMAGE_TILING_OPTIMAL, heapBit) && !selected) selected = formats[i];
        supports(formats[i], VK_IMAGE_TILING_LINEAR, heapBit);
    }
    REQUIRE(selected, "no compatible optimal image");
    supports(selected, VK_IMAGE_TILING_OPTIMAL, VK_EXTERNAL_MEMORY_HANDLE_TYPE_MTLTEXTURE_BIT_EXT);
    return bind_aliases(selected) && verify_pixels();
}

int main(void) {
    @autoreleasepool {
        int ok = init() && probe();
        if (dev) {
            if (mapped) vkUnmapMemory(dev, host);
            vkDestroyCommandPool(dev, pool, NULL);
            vkDestroyBuffer(dev, staging, NULL);
            vkFreeMemory(dev, host, NULL);
            for (int i = 1; i >= 0; --i) {
                vkDestroyImage(dev, image[i], NULL);
                vkFreeMemory(dev, memory[i], NULL);
            }
            vkDestroyDevice(dev, NULL);
        }
        if (instance) vkDestroyInstance(instance, NULL);
        return ok ? 0 : 1;
    }
}
