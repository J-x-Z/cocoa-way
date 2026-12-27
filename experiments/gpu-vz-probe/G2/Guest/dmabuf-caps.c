// Guest-local CPU pattern checks. No presentation, GPU submission or Host handoff.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <linux/dma-buf.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>
#include <drm.h>
#include <drm_mode.h>
#include <vulkan/vulkan.h>

#define RENDER "/dev/dri/renderD128"
enum { SIDE = 32, ROW = 4 * SIDE, BYTES = ROW * SIDE };
static int mismatch;

static void pattern(const char *path, void *ptr, unsigned pitch, int write_pixels) {
    unsigned errors = 0;
    uint32_t hash = 2166136261u;
    for (unsigned y = 0; y < SIDE; y++) {
        volatile uint32_t *row = (volatile uint32_t *)((char *)ptr + y * pitch);
        for (unsigned x = 0; x < SIDE; x++) {
            uint32_t expected = 0xff000000u | (x << 19) | (y << 11) | ((x ^ y) << 3);
            if (write_pixels) row[x] = expected;
            else {
                uint32_t got = row[x];
                errors += got != expected;
                hash = (hash ^ got) * 16777619u;
            }
        }
    }
    if (!write_pixels) {
        printf("G2_DMABUF_CHECK path=%s pixels=%u pitch=%u errors=%u word_hash=%08x\n",
               path, SIDE * SIDE, pitch, errors, hash);
        if (errors) mismatch = 1;
    }
}

static int failed(const char *path, const char *stage) {
    printf("G2_DMABUF_UNAVAILABLE path=%s stage=%s errno=%d\n", path, stage, errno);
    return 0;
}

static int sync_fd(int fd, uint64_t flags) {
    struct dma_buf_sync sync = { .flags = flags };
    int rc;
    do rc = ioctl(fd, DMA_BUF_IOCTL_SYNC, &sync);
    while (rc < 0 && (errno == EINTR || errno == EAGAIN));
    return rc;
}

// Use separate mappings for writing and verification. Never mmap an OPAQUE_FD.
static int cpu_access(const char *path, int fd, unsigned pitch, int write_pixels) {
    size_t size = (size_t)pitch * SIDE;
    uint64_t op = write_pixels ? DMA_BUF_SYNC_WRITE : DMA_BUF_SYNC_READ;
    void *p = mmap(NULL, size, write_pixels ? PROT_WRITE : PROT_READ, MAP_SHARED, fd, 0);
    if (p == MAP_FAILED) return failed(path, write_pixels ? "mmap_write" : "mmap_read");
    int ok = 0;
    if (sync_fd(fd, DMA_BUF_SYNC_START | op) < 0) failed(path, "sync_start");
    else {
        pattern(path, p, pitch, write_pixels);
        if (sync_fd(fd, DMA_BUF_SYNC_END | op) < 0) failed(path, "sync_end");
        else ok = 1;
    }
    munmap(p, size);
    printf("G2_DMABUF_CPU path=%s access=%s sync_pair=%d\n", path, write_pixels ? "write" : "read", ok);
    return ok;
}

static int primary_node(void) {
    // CREATE_DUMB is normally denied on render nodes. Only try the matching card.
    for (unsigned i = 0; i < 16; i++) {
        char path[96];
        struct stat st;
        snprintf(path, sizeof(path), "/sys/class/drm/renderD128/device/drm/card%u", i);
        if (stat(path, &st)) continue;
        snprintf(path, sizeof(path), "/dev/dri/card%u", i);
        printf("G2_DMABUF_DRM fallback=%s\n", path);
        return open(path, O_RDWR | O_CLOEXEC);
    }
    errno = ENOENT;
    return -1;
}

static void drm_probe(void) {
    int fd = open(RENDER, O_RDWR | O_CLOEXEC);
    if (fd < 0) { failed("drm", "open_renderD128"); return; }
    char driver[64] = {0};
    struct drm_version ver = { .name_len = sizeof(driver) - 1, .name = driver };
    if (ioctl(fd, DRM_IOCTL_VERSION, &ver)) { failed("drm", "version"); goto done; }
    printf("G2_DMABUF_DRM node=renderD128 driver=%s\n", driver);
    if (strcmp(driver, "virtio_gpu")) { puts("G2_DMABUF_SKIP path=drm reason=not_virtio_gpu"); goto done; }
    struct drm_get_cap cap = { .capability = DRM_CAP_PRIME };
    if (ioctl(fd, DRM_IOCTL_GET_CAP, &cap)) failed("drm", "prime_caps");
    else printf("G2_DMABUF_PRIME import=%d export=%d\n", !!(cap.value & DRM_PRIME_CAP_IMPORT),
                !!(cap.value & DRM_PRIME_CAP_EXPORT));

    struct drm_mode_create_dumb dumb = { .width = SIDE, .height = SIDE, .bpp = 32 };
    if (ioctl(fd, DRM_IOCTL_MODE_CREATE_DUMB, &dumb)) {
        failed("drm", "create_dumb_render");
        close(fd);
        fd = primary_node();
        if (fd < 0) { failed("drm", "open_matching_card"); return; }
        if (ioctl(fd, DRM_IOCTL_MODE_CREATE_DUMB, &dumb)) { failed("drm", "create_dumb_card"); goto done; }
    }
    printf("G2_DMABUF_DUMB pitch=%u bytes=%" PRIu64 "\n", dumb.pitch, (uint64_t)dumb.size);
    struct drm_prime_handle prime = { .handle = dumb.handle, .flags = DRM_CLOEXEC | DRM_RDWR, .fd = -1 };
    if (ioctl(fd, DRM_IOCTL_PRIME_HANDLE_TO_FD, &prime)) { failed("drm", "handle_to_fd"); goto destroy; }
    puts("G2_DMABUF_EXPORT path=drm handle=DMA_BUF result=ok");
    int peer = open(RENDER, O_RDWR | O_CLOEXEC);
    if (peer < 0) failed("drm", "open_import");
    else {
        struct drm_prime_handle in = { .fd = prime.fd };
        if (ioctl(peer, DRM_IOCTL_PRIME_FD_TO_HANDLE, &in)) failed("drm", "fd_to_handle");
        else puts("G2_DMABUF_IMPORT path=drm handle=DMA_BUF result=ok");
        close(peer); // Releases the imported GEM handle on this separate DRM file.
    }
    if (dumb.pitch < ROW || dumb.pitch > 65536 || dumb.pitch % 4 || dumb.size < (uint64_t)dumb.pitch * SIDE)
        puts("G2_DMABUF_SKIP path=drm reason=invalid_layout");
    else if (cpu_access("drm", prime.fd, dumb.pitch, 1)) cpu_access("drm", prime.fd, dumb.pitch, 0);
    close(prime.fd);
destroy:
    {
        struct drm_mode_destroy_dumb destroy = { .handle = dumb.handle };
        if (ioctl(fd, DRM_IOCTL_MODE_DESTROY_DUMB, &destroy)) failed("drm", "destroy_dumb");
    }
done:
    close(fd);
}

#define INIT(t) .sType = VK_STRUCTURE_TYPE_##t
#define DMA VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT
#define OPAQUE VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT
#define USAGE (VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT)
#define TRY(fn, ...) do { \
    VkResult result_ = fn(__VA_ARGS__); \
    if (result_ != VK_SUCCESS) { \
        printf("G2_DMABUF_UNAVAILABLE path=%s stage=%s vk=%d\n", path, #fn, result_); \
        goto done; \
    } \
} while (0)

static void memory_caps(VkExternalMemoryProperties m) {
    printf(" import=%d export=%d dedicated_only=%d features=%#x compatible=%#x export_from_imported=%#x\n",
           !!(m.externalMemoryFeatures & VK_EXTERNAL_MEMORY_FEATURE_IMPORTABLE_BIT),
           !!(m.externalMemoryFeatures & VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT),
           !!(m.externalMemoryFeatures & VK_EXTERNAL_MEMORY_FEATURE_DEDICATED_ONLY_BIT),
           m.externalMemoryFeatures, m.compatibleHandleTypes, m.exportFromImportedHandleTypes);
}

static VkExternalMemoryFeatureFlags buffer_caps(VkPhysicalDevice gpu, VkExternalMemoryHandleTypeFlagBits type) {
    VkPhysicalDeviceExternalBufferInfo info = { INIT(PHYSICAL_DEVICE_EXTERNAL_BUFFER_INFO),
        .usage = USAGE, .handleType = type };
    VkExternalBufferProperties props = { INIT(EXTERNAL_BUFFER_PROPERTIES) };
    vkGetPhysicalDeviceExternalBufferProperties(gpu, &info, &props);
    printf("G2_DMABUF_BUFFER handle=%s usage=transfer_src_dst", type == DMA ? "DMA_BUF" : "OPAQUE_FD");
    memory_caps(props.externalMemoryProperties);
    return props.externalMemoryProperties.externalMemoryFeatures;
}

static void image_caps(VkPhysicalDevice gpu, VkFormat format, VkImageTiling tiling,
                       const VkDrmFormatModifierPropertiesEXT *mod) {
    VkPhysicalDeviceImageDrmFormatModifierInfoEXT drm = { INIT(PHYSICAL_DEVICE_IMAGE_DRM_FORMAT_MODIFIER_INFO_EXT),
        .drmFormatModifier = mod ? mod->drmFormatModifier : 0, .sharingMode = VK_SHARING_MODE_EXCLUSIVE };
    VkPhysicalDeviceExternalImageFormatInfo ext = { INIT(PHYSICAL_DEVICE_EXTERNAL_IMAGE_FORMAT_INFO),
        .pNext = mod ? &drm : NULL, .handleType = DMA };
    VkPhysicalDeviceImageFormatInfo2 info = { INIT(PHYSICAL_DEVICE_IMAGE_FORMAT_INFO_2), .pNext = &ext,
        .format = format, .type = VK_IMAGE_TYPE_2D, .tiling = tiling, .usage = VK_IMAGE_USAGE_TRANSFER_SRC_BIT };
    VkExternalImageFormatProperties external = { INIT(EXTERNAL_IMAGE_FORMAT_PROPERTIES) };
    VkImageFormatProperties2 props = { INIT(IMAGE_FORMAT_PROPERTIES_2), .pNext = &external };
    VkResult rc = vkGetPhysicalDeviceImageFormatProperties2(gpu, &info, &props);
    printf("G2_DMABUF_IMAGE handle=DMA_BUF format=%s usage=transfer_src tiling=%s vk=%d",
           format == VK_FORMAT_B8G8R8A8_UNORM ? "BGRA8" : "RGBA8",
           mod ? "drm" : tiling == VK_IMAGE_TILING_LINEAR ? "linear" : "optimal", rc);
    if (mod) printf(" modifier=%#" PRIx64 " planes=%u", mod->drmFormatModifier, mod->drmFormatModifierPlaneCount);
    if (rc == VK_SUCCESS) memory_caps(external.externalMemoryProperties);
    else putchar('\n');
}

static void formats(VkPhysicalDevice gpu, VkFormat format, int dma, int modifiers) {
    if (dma) {
        image_caps(gpu, format, VK_IMAGE_TILING_LINEAR, NULL);
        image_caps(gpu, format, VK_IMAGE_TILING_OPTIMAL, NULL);
    }
    if (!modifiers) return;
    VkDrmFormatModifierPropertiesEXT entries[16];
    VkDrmFormatModifierPropertiesListEXT list = { INIT(DRM_FORMAT_MODIFIER_PROPERTIES_LIST_EXT) };
    VkFormatProperties2 props = { INIT(FORMAT_PROPERTIES_2), .pNext = &list };
    vkGetPhysicalDeviceFormatProperties2(gpu, format, &props);
    uint32_t total = list.drmFormatModifierCount;
    list.drmFormatModifierCount = total < 16 ? total : 16;
    list.pDrmFormatModifierProperties = entries;
    if (total) vkGetPhysicalDeviceFormatProperties2(gpu, format, &props);
    printf("G2_DMABUF_MODIFIERS format=%s total=%u listed=%u\n",
           format == VK_FORMAT_B8G8R8A8_UNORM ? "BGRA8" : "RGBA8", total, list.drmFormatModifierCount);
    for (uint32_t i = 0; i < list.drmFormatModifierCount; i++) {
        if (dma) image_caps(gpu, format, VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT, &entries[i]);
        else printf("G2_DMABUF_MODIFIER value=%#" PRIx64 " dma_buf=absent\n", entries[i].drmFormatModifier);
    }
}

static int mapped_pattern(VkDevice dev, VkDeviceMemory memory, const char *path, int write_pixels) {
    VkMappedMemoryRange range = { INIT(MAPPED_MEMORY_RANGE), .memory = memory, .size = VK_WHOLE_SIZE };
    void *p = NULL;
    int ok = 0;
    TRY(vkMapMemory, dev, memory, 0, VK_WHOLE_SIZE, 0, &p);
    if (!write_pixels) TRY(vkInvalidateMappedMemoryRanges, dev, 1, &range);
    pattern(path, p, ROW, write_pixels);
    if (write_pixels) TRY(vkFlushMappedMemoryRanges, dev, 1, &range);
    ok = 1;
done:
    if (p) vkUnmapMemory(dev, memory);
    return ok;
}

static void roundtrip(VkPhysicalDevice gpu, VkDevice dev, VkExternalMemoryHandleTypeFlagBits type,
                      VkExternalMemoryFeatureFlags features) {
    const char *path = type == DMA ? "vk_dma_buf" : "vk_opaque_fd";
    VkBuffer src = VK_NULL_HANDLE, dst = VK_NULL_HANDLE;
    VkDeviceMemory memory = VK_NULL_HANDLE, imported = VK_NULL_HANDLE;
    int fd = -1;
    PFN_vkGetMemoryFdKHR get_fd = (PFN_vkGetMemoryFdKHR)vkGetDeviceProcAddr(dev, "vkGetMemoryFdKHR");
    if (!get_fd) { printf("G2_DMABUF_SKIP path=%s reason=no_vkGetMemoryFdKHR\n", path); return; }
    VkExternalMemoryBufferCreateInfo external = { INIT(EXTERNAL_MEMORY_BUFFER_CREATE_INFO), .handleTypes = type };
    VkBufferCreateInfo info = { INIT(BUFFER_CREATE_INFO), .pNext = &external, .size = BYTES,
        .usage = USAGE, .sharingMode = VK_SHARING_MODE_EXCLUSIVE };
    TRY(vkCreateBuffer, dev, &info, NULL, &src);
    VkMemoryRequirements req;
    VkPhysicalDeviceMemoryProperties mem;
    vkGetBufferMemoryRequirements(dev, src, &req);
    vkGetPhysicalDeviceMemoryProperties(gpu, &mem);
    uint32_t index = UINT32_MAX;
    for (uint32_t i = 0; i < mem.memoryTypeCount; i++) {
        VkMemoryPropertyFlags flags = mem.memoryTypes[i].propertyFlags;
        if (!(req.memoryTypeBits & (1u << i)) ||
            (flags & (VK_MEMORY_PROPERTY_PROTECTED_BIT | VK_MEMORY_PROPERTY_LAZILY_ALLOCATED_BIT))) continue;
        if (index == UINT32_MAX) index = i;
        if (flags & VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT) { index = i; break; }
    }
    if (index == UINT32_MAX || req.size < BYTES || req.size > (16u << 20)) {
        printf("G2_DMABUF_SKIP path=%s reason=memory_requirements bits=%#x size=%" PRIu64 "\n",
               path, req.memoryTypeBits, req.size);
        goto done;
    }
    int visible = !!(mem.memoryTypes[index].propertyFlags & VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT);
    VkMemoryDedicatedAllocateInfo dedicated = { INIT(MEMORY_DEDICATED_ALLOCATE_INFO), .buffer = src };
    VkExportMemoryAllocateInfo out = { INIT(EXPORT_MEMORY_ALLOCATE_INFO), .pNext = &dedicated, .handleTypes = type };
    VkMemoryAllocateInfo alloc = { INIT(MEMORY_ALLOCATE_INFO), .pNext = &out,
        .allocationSize = req.size, .memoryTypeIndex = index };
    TRY(vkAllocateMemory, dev, &alloc, NULL, &memory);
    TRY(vkBindBufferMemory, dev, src, memory, 0);
    int written = visible && mapped_pattern(dev, memory, path, 1);
    VkMemoryGetFdInfoKHR get = { INIT(MEMORY_GET_FD_INFO_KHR), .memory = memory, .handleType = type };
    int exported = -1;
    TRY(get_fd, dev, &get, &exported);
    if (fcntl(exported, F_GETFD) < 0) { failed(path, "export_fd_validity"); goto done; }
    fd = exported;
    printf("G2_DMABUF_EXPORT path=%s result=ok bytes=%u alloc=%" PRIu64 " visible=%d vk_written=%d\n",
           path, BYTES, req.size, visible, written);
    if (type == DMA) {
        if (!written) written = cpu_access(path, fd, ROW, 1);
        if (written) cpu_access(path, fd, ROW, 0);
    }
    if (!(features & VK_EXTERNAL_MEMORY_FEATURE_IMPORTABLE_BIT)) {
        printf("G2_DMABUF_SKIP path=%s reason=not_importable\n", path);
        goto done;
    }
    // Reuse the exact allocation parameters and an identical dedicated buffer.
    TRY(vkCreateBuffer, dev, &info, NULL, &dst);
    dedicated.buffer = dst;
    VkImportMemoryFdInfoKHR in = { INIT(IMPORT_MEMORY_FD_INFO_KHR), .pNext = &dedicated,
        .handleType = type, .fd = fd };
    alloc.pNext = &in;
    TRY(vkAllocateMemory, dev, &alloc, NULL, &imported);
    fd = -1; // Vulkan owns the FD only after successful import.
    TRY(vkBindBufferMemory, dev, dst, imported, 0);
    printf("G2_DMABUF_IMPORT path=%s result=ok\n", path);
    if (written && visible)
        mapped_pattern(dev, imported, type == DMA ? "vk_dma_buf_reimport" : "vk_opaque_fd_reimport", 0);
    else printf("G2_DMABUF_SKIP path=%s reason=no_vk_readback written=%d visible=%d\n", path, written, visible);
done:
    if (fd >= 0) close(fd);
    vkDestroyBuffer(dev, dst, NULL);
    vkFreeMemory(dev, imported, NULL);
    vkDestroyBuffer(dev, src, NULL);
    vkFreeMemory(dev, memory, NULL);
}

static void probe_device(VkPhysicalDevice gpu, uint32_t id) {
    const char *path = "venus";
    VkPhysicalDeviceDriverProperties driver = { INIT(PHYSICAL_DEVICE_DRIVER_PROPERTIES) };
    VkPhysicalDeviceProperties2 props = { INIT(PHYSICAL_DEVICE_PROPERTIES_2), .pNext = &driver };
    vkGetPhysicalDeviceProperties2(gpu, &props);
    printf("G2_DMABUF_GPU index=%u vendor=%#x device=%#x type=%u driver=%u api=%#x name=%s\n",
           id, props.properties.vendorID, props.properties.deviceID, props.properties.deviceType,
           driver.driverID, props.properties.apiVersion, props.properties.deviceName);
    if (driver.driverID != VK_DRIVER_ID_MESA_VENUS || props.properties.deviceType == VK_PHYSICAL_DEVICE_TYPE_CPU) {
        puts("G2_DMABUF_SKIP path=venus reason=not_venus_gpu");
        return;
    }
    VkDevice dev = VK_NULL_HANDLE;
    VkExtensionProperties exts[512];
    uint32_t n = 512;
    TRY(vkEnumerateDeviceExtensionProperties, gpu, NULL, &n, exts);
    int fd = 0, dma = 0, mod = 0, sem = 0;
    for (uint32_t i = 0; i < n; i++) {
        const char *name = exts[i].extensionName;
        fd |= !strcmp(name, VK_KHR_EXTERNAL_MEMORY_FD_EXTENSION_NAME);
        dma |= !strcmp(name, VK_EXT_EXTERNAL_MEMORY_DMA_BUF_EXTENSION_NAME);
        mod |= !strcmp(name, VK_EXT_IMAGE_DRM_FORMAT_MODIFIER_EXTENSION_NAME);
        sem |= !strcmp(name, VK_KHR_EXTERNAL_SEMAPHORE_FD_EXTENSION_NAME);
    }
    printf("G2_DMABUF_EXT memory_fd=%d dma_buf=%d drm_modifier=%d semaphore_fd=%d\n", fd, dma, mod, sem);
    VkPhysicalDeviceExternalSemaphoreInfo si = { INIT(PHYSICAL_DEVICE_EXTERNAL_SEMAPHORE_INFO),
        .handleType = VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT };
    VkExternalSemaphoreProperties sp = { INIT(EXTERNAL_SEMAPHORE_PROPERTIES) };
    vkGetPhysicalDeviceExternalSemaphoreProperties(gpu, &si, &sp);
    printf("G2_DMABUF_SEMAPHORE handle=SYNC_FD query_only=1 import=%d export=%d features=%#x compatible=%#x\n",
           !!(sp.externalSemaphoreFeatures & VK_EXTERNAL_SEMAPHORE_FEATURE_IMPORTABLE_BIT),
           !!(sp.externalSemaphoreFeatures & VK_EXTERNAL_SEMAPHORE_FEATURE_EXPORTABLE_BIT),
           sp.externalSemaphoreFeatures, sp.compatibleHandleTypes);
    VkExternalMemoryFeatureFlags buf = buffer_caps(gpu, DMA), opaque = buffer_caps(gpu, OPAQUE);
    formats(gpu, VK_FORMAT_B8G8R8A8_UNORM, dma, mod);
    formats(gpu, VK_FORMAT_R8G8B8A8_UNORM, dma, mod);
    int use_dma = fd && dma && (buf & VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT);
    int use_opaque = fd && (opaque & VK_EXTERNAL_MEMORY_FEATURE_EXPORTABLE_BIT);
    if (!use_dma) puts("G2_DMABUF_SKIP path=vk_dma_buf reason=no_exportable_buffer_or_extension");
    if (!use_opaque) puts("G2_DMABUF_SKIP path=vk_opaque_fd reason=no_exportable_buffer_or_extension");
    if (!use_dma && !use_opaque) return;
    const char *names[] = { VK_KHR_EXTERNAL_MEMORY_FD_EXTENSION_NAME, VK_EXT_EXTERNAL_MEMORY_DMA_BUF_EXTENSION_NAME };
    float priority = 1.0f;
    VkDeviceQueueCreateInfo queue = { INIT(DEVICE_QUEUE_CREATE_INFO), .queueFamilyIndex = 0,
        .queueCount = 1, .pQueuePriorities = &priority };
    VkDeviceCreateInfo info = { INIT(DEVICE_CREATE_INFO), .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue,
        .enabledExtensionCount = use_dma ? 2 : 1, .ppEnabledExtensionNames = names };
    TRY(vkCreateDevice, gpu, &info, NULL, &dev);
    if (use_dma) roundtrip(gpu, dev, DMA, buf);
    if (use_opaque) roundtrip(gpu, dev, OPAQUE, opaque);
done:
    if (dev) vkDestroyDevice(dev, NULL);
}

static void venus_probe(void) {
    const char *path = "venus";
    VkApplicationInfo app = { INIT(APPLICATION_INFO), .apiVersion = VK_API_VERSION_1_2 };
    VkInstanceCreateInfo info = { INIT(INSTANCE_CREATE_INFO), .pApplicationInfo = &app };
    VkInstance instance = VK_NULL_HANDLE;
    TRY(vkCreateInstance, &info, NULL, &instance);
    VkPhysicalDevice devices[8];
    uint32_t count = 8;
    TRY(vkEnumeratePhysicalDevices, instance, &count, devices);
    printf("G2_DMABUF_DEVICES count=%u\n", count);
    for (uint32_t i = 0; i < count; i++) probe_device(devices[i], i);
done:
    if (instance) vkDestroyInstance(instance, NULL);
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc != 2 || !geteuid() || getuid() != geteuid()) return 2;
    if (!strcmp(argv[1], "drm")) drm_probe();
    else if (!strcmp(argv[1], "venus")) venus_probe();
    else return 2;
    return mismatch;
}
