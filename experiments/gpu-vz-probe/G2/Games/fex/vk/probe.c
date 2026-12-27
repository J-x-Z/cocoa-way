#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <vulkan/vulkan.h>

#if !defined(__x86_64__) || !defined(__LP64__)
#error x86_64 Linux required
#endif

#define REQUIRE(x) do { if (!(x)) { fprintf(stderr,"CW_VK_FAIL line=%d check=%s\n",__LINE__,#x); return 2; } } while (0)
#define VK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { fprintf(stderr, "CW_VK_FAIL line=%d result=%d cmd=%s\n",__LINE__,r_,#x); return 3; } } while (0)
#define INIT(t) .sType = VK_STRUCTURE_TYPE_##t

// Preserve __LINE__ in both byte-pinned probes when rebuilding the frozen SDKs.
#line 16
#ifdef CW_D3D_CAPS
// DXVK 2.6 GetDeviceFeatures: unconditional bits only. Do not infer that a
// device qualifies from the Vulkan version or extension names alone.
static void d3d_caps(VkPhysicalDevice device, uint32_t api) {
    VkPhysicalDeviceTransformFeedbackFeaturesEXT stream = {
        INIT(PHYSICAL_DEVICE_TRANSFORM_FEEDBACK_FEATURES_EXT)};
    VkPhysicalDeviceShaderDemoteToHelperInvocationFeatures demote = {
        INIT(PHYSICAL_DEVICE_SHADER_DEMOTE_TO_HELPER_INVOCATION_FEATURES), .pNext = &stream};
    VkPhysicalDeviceVulkan12Features v12 = {
        INIT(PHYSICAL_DEVICE_VULKAN_1_2_FEATURES), .pNext = &demote};
    VkPhysicalDeviceFeatures2 query = {INIT(PHYSICAL_DEVICE_FEATURES_2), .pNext = &v12};
    vkGetPhysicalDeviceFeatures2(device, &query);
    VkPhysicalDeviceFeatures f = query.features;
    printf("CW_VK_D3D_BASE api=%u.%u.%u", VK_API_VERSION_MAJOR(api), VK_API_VERSION_MINOR(api),
           VK_API_VERSION_PATCH(api));
#define BIT(s, k) printf(" " #k "=%u", s.k)
    BIT(f,depthBiasClamp); BIT(f,depthClamp); BIT(f,dualSrcBlend); BIT(f,fillModeNonSolid);
    BIT(f,fullDrawIndexUint32); BIT(f,geometryShader); BIT(f,imageCubeArray);
    BIT(f,independentBlend); BIT(f,multiViewport); BIT(f,occlusionQueryPrecise);
    BIT(f,sampleRateShading); BIT(f,shaderClipDistance); BIT(f,shaderCullDistance);
    BIT(f,shaderImageGatherExtended); BIT(f,textureCompressionBC);
    BIT(v12,samplerMirrorClampToEdge); BIT(demote,shaderDemoteToHelperInvocation);
    BIT(stream,transformFeedback); BIT(stream,geometryStreams);
#undef BIT
    putchar('\n');
}
#line 41
#else
#line 15
#endif
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    Dl_info origin;
    REQUIRE(dladdr((void *)vkCreateInstance, &origin) != 0);
    printf("CW_VK_ENTRY arch=x86_64 library=%s\n", origin.dli_fname);
    VkApplicationInfo app = {INIT(APPLICATION_INFO), .pApplicationName="cw-fex-vk", .apiVersion=VK_API_VERSION_1_2};
    VkInstanceCreateInfo ic = {INIT(INSTANCE_CREATE_INFO), .pApplicationInfo=&app};
    VkInstance instance;
    VK(vkCreateInstance(&ic, NULL, &instance));
    // Seed FEX's per-instance host dispatch before creating the device.
    PFN_vkCreateDevice create = (PFN_vkCreateDevice)vkGetInstanceProcAddr(instance, "vkCreateDevice");
    REQUIRE(create);
    VkPhysicalDevice gpu;
    uint32_t n = 0;
    VK(vkEnumeratePhysicalDevices(instance, &n, NULL));
    REQUIRE(n == 1);
    VK(vkEnumeratePhysicalDevices(instance, &n, &gpu));
    REQUIRE(n == 1);
    VkPhysicalDeviceDriverProperties driver = {INIT(PHYSICAL_DEVICE_DRIVER_PROPERTIES)};
    VkPhysicalDeviceProperties2 p = {INIT(PHYSICAL_DEVICE_PROPERTIES_2), .pNext=&driver};
    vkGetPhysicalDeviceProperties2(gpu, &p);
    printf("CW_VK_GPU id=%u vendor=%u type=%u name=%s driver=%s info=%s\n", driver.driverID,
           p.properties.vendorID, p.properties.deviceType, p.properties.deviceName, driver.driverName, driver.driverInfo);
    REQUIRE(driver.driverID == VK_DRIVER_ID_MESA_VENUS && p.properties.deviceType != VK_PHYSICAL_DEVICE_TYPE_CPU);
#ifdef CW_D3D_CAPS
    d3d_caps(gpu, p.properties.apiVersion);
#line 68
#else
#line 39
#endif
    VkQueueFamilyProperties families[64];
    n = 64;
    vkGetPhysicalDeviceQueueFamilyProperties(gpu, &n, families);
    uint32_t family = 0;
    while (family < n && (!families[family].queueCount ||
           !(families[family].queueFlags & (VK_QUEUE_GRAPHICS_BIT | VK_QUEUE_COMPUTE_BIT)))) ++family;
    REQUIRE(family < n);
    float priority = 1.0f;
    VkDeviceQueueCreateInfo qi = {INIT(DEVICE_QUEUE_CREATE_INFO), .queueFamilyIndex=family,
        .queueCount=1, .pQueuePriorities=&priority};
    VkDeviceCreateInfo di = {INIT(DEVICE_CREATE_INFO), .queueCreateInfoCount=1, .pQueueCreateInfos=&qi};
    VkDevice dev;
    VK(create(gpu, &di, NULL, &dev));
    VkQueue queue;
    vkGetDeviceQueue(dev, family, 0, &queue);
    REQUIRE(queue);
    enum { WORDS=4096, BYTES=WORDS*4 };
    VkBufferCreateInfo bi = {INIT(BUFFER_CREATE_INFO), .size=BYTES, .usage=VK_BUFFER_USAGE_TRANSFER_DST_BIT,
                              .sharingMode=VK_SHARING_MODE_EXCLUSIVE};
    VkBuffer buf;
    VK(vkCreateBuffer(dev, &bi, NULL, &buf));
    VkMemoryRequirements req;
    vkGetBufferMemoryRequirements(dev, buf, &req);
    VkPhysicalDeviceMemoryProperties mem;
    vkGetPhysicalDeviceMemoryProperties(gpu, &mem);
    uint32_t mt = 0;
    while (mt < mem.memoryTypeCount && (!(req.memoryTypeBits & (1u << mt)) ||
           !(mem.memoryTypes[mt].propertyFlags & VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT))) ++mt;
    REQUIRE(mt < mem.memoryTypeCount && req.size >= BYTES && req.size <= 16u*1024u*1024u);
    printf("CW_VK_DEVICE queue=%u memtype=%u flags=%#x alloc=%llu\n",family, mt,
           mem.memoryTypes[mt].propertyFlags, (unsigned long long)req.size);
    VkMemoryAllocateInfo alloc = {INIT(MEMORY_ALLOCATE_INFO), .allocationSize=req.size, .memoryTypeIndex=mt};
    VkDeviceMemory memory;
    VK(vkAllocateMemory(dev, &alloc, NULL, &memory));
    VK(vkBindBufferMemory(dev, buf, memory, 0));
    void *ptr = NULL;
    VK(vkMapMemory(dev, memory, 0, VK_WHOLE_SIZE, 0, &ptr));
    REQUIRE(ptr);
    memset(ptr, 0x3c, BYTES);
    VkMappedMemoryRange range = {INIT(MAPPED_MEMORY_RANGE), .memory=memory, .size=VK_WHOLE_SIZE};
    VK(vkFlushMappedMemoryRanges(dev, 1, &range));
    VkCommandPoolCreateInfo pi = {INIT(COMMAND_POOL_CREATE_INFO), .queueFamilyIndex=family};
    VkCommandPool pool;
    VK(vkCreateCommandPool(dev, &pi, NULL, &pool));
    VkCommandBufferAllocateInfo ca = {INIT(COMMAND_BUFFER_ALLOCATE_INFO), .commandPool=pool,
        .level=VK_COMMAND_BUFFER_LEVEL_PRIMARY, .commandBufferCount=1};
    VkCommandBuffer cmd;
    VK(vkAllocateCommandBuffers(dev, &ca, &cmd));
    VkCommandBufferBeginInfo begin = {INIT(COMMAND_BUFFER_BEGIN_INFO), .flags=VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
    VK(vkBeginCommandBuffer(cmd, &begin));
    const uint32_t a=0x6acd1205u, b=0xa53ef197u;
    vkCmdFillBuffer(cmd, buf, 64, BYTES/2-64, a);
    vkCmdFillBuffer(cmd, buf, BYTES/2, BYTES/2-64, b);
    VkMemoryBarrier barrier = {INIT(MEMORY_BARRIER), .srcAccessMask=VK_ACCESS_TRANSFER_WRITE_BIT,
                              .dstAccessMask=VK_ACCESS_HOST_READ_BIT};
    vkCmdPipelineBarrier(cmd, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_HOST_BIT,
                         0, 1, &barrier, 0, NULL, 0, NULL);
    VK(vkEndCommandBuffer(cmd));
    VkFenceCreateInfo fi = {INIT(FENCE_CREATE_INFO)};
    VkFence fence;
    VK(vkCreateFence(dev, &fi, NULL, &fence));
    VkSubmitInfo submit = {INIT(SUBMIT_INFO), .commandBufferCount=1, .pCommandBuffers=&cmd};
    VK(vkQueueSubmit(queue, 1, &submit, fence));
    puts("CW_VK_SUBMITTED");
    VK(vkWaitForFences(dev, 1, &fence, VK_TRUE, 10000000000ull));
    VK(vkGetFenceStatus(dev, fence));
    VK(vkInvalidateMappedMemoryRanges(dev, 1, &range));
    const volatile uint32_t *data = ptr;
    uint32_t hash = 2166136261u;
    for (unsigned i=0; i<WORDS; ++i) {
        uint32_t want = (i<16 || i>=WORDS-16) ? 0x3c3c3c3cu : (i<WORDS/2 ? a : b);
        uint32_t got = data[i];
        if (got != want) {
            fprintf(stderr, "CW_VK_MISMATCH word=%u got=%08x want=%08x\n", i, got, want);
            return 4;
        }
        hash=(hash ^ got)*16777619u;
    }
    printf("CW_VK_READBACK submit=1 fence=1 words=4096 guard=32 fnv=%08x\n", hash);
    // The parent inspects the live process from native Linux, not FEX's view of procfs.
    REQUIRE(getchar() == 'Y');
    vkDestroyFence(dev, fence, NULL);
    vkDestroyCommandPool(dev, pool, NULL);
    vkUnmapMemory(dev, memory);
    vkDestroyBuffer(dev, buf, NULL);
    vkFreeMemory(dev, memory, NULL);
    vkDestroyDevice(dev, NULL);
    vkDestroyInstance(instance, NULL);
    puts("CW_VK_DESTROYED");
    return 0;
}
