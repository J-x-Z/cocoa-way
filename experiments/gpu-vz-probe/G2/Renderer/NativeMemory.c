#include "NativeMemory.h"
#include "vn_ring.h"
#include <stdio.h>
#include <unistd.h>
#include <time.h>
#include <vn_protocol_driver_instance.h>
#include <vn_protocol_driver_device.h>
#include <vn_protocol_driver_device_memory.h>
#include <vn_protocol_driver_transport.h>
#include <vn_protocol_driver_buffer.h>
#include <vn_protocol_driver_command_pool.h>
#include <vn_protocol_driver_command_buffer.h>
#include <vn_protocol_driver_queue.h>
#include <vn_protocol_driver_fence.h>
#include <vn_protocol_driver_semaphore.h>

_Thread_local const G2RendererCaps *g2_protocol_caps;
enum { CONTEXT = 1, REPLY_RESOURCE = 1, MAX_ALLOCATIONS = 8 };
struct G2NativeMemory {
    struct vn_ring transport;
    G2RendererCaps caps;
    G2NativeMemoryInfo info;
    VkInstance instance;
    VkPhysicalDevice physical;
    VkDevice device;
    bool device_live, instance_live, gated;
    VkSemaphore gate;
    bool gate_live;
    struct { uint64_t id, size; } allocations[MAX_ALLOCATIONS];
    struct {
        VkBuffer buffer;
        VkCommandPool pool;
        VkCommandBuffer command;
        VkQueue queue;
        VkFence fence;
        uint64_t blob, bytes;
        uint32_t resource;
        bool buffer_live, pool_live, fence_live, submitted;
        G2NativeFillInfo info;
    } fill;
};

static int vk_result(G2NativeMemory *m, VkResult result)
{
    m->info.last_vk_result = result;
    if (m->transport.error) return m->transport.error;
    return result == VK_SUCCESS ? 0 : EIO;
}
static void activate(G2NativeMemory *m) { g2_protocol_caps = &m->caps; }
static int discard(G2NativeMemory *m)
{
    G2Renderer *r = m->transport.renderer;
    int ret = 0;
    if (m->transport.reply) ret = g2_renderer_blob_unmap(r, REPLY_RESOURCE);
    if (!ret) ret = g2_renderer_blob_destroy(r, REPLY_RESOURCE);
    if (!ret) ret = g2_renderer_context_destroy(r, CONTEXT);
    if (!ret) ret = g2_renderer_close(r);
    if (!ret) { g2_protocol_caps = NULL; free(m); }
    return ret;
}

static int memory_open(G2NativeMemory **out, G2NativeMemoryInfo *info, bool gated)
{
    if (!out || !info) return EINVAL;
    *out = NULL; memset(info, 0, sizeof(*info));
    G2NativeMemory *m = calloc(1, sizeof(*m));
    if (!m) return ENOMEM;
    m->gated = gated;
    int ret = g2_renderer_open(&m->transport.renderer, 1, &m->caps);
    if (ret) { free(m); return ret; }
    activate(m);
    m->transport.context = CONTEXT;
    ret = g2_renderer_context_create(m->transport.renderer, CONTEXT, 4);
    if (ret) { g2_renderer_close(m->transport.renderer); free(m); return ret; }
    ret = g2_renderer_blob_create(m->transport.renderer, CONTEXT, REPLY_RESOURCE, 0, 16384, 1);
    if (ret) {
        g2_renderer_context_destroy(m->transport.renderer, CONTEXT);
        g2_renderer_close(m->transport.renderer); free(m); return ret;
    }
    void *reply = NULL;
    uint64_t bytes = 0;
    uint32_t cache;
    ret = g2_renderer_blob_map(m->transport.renderer, REPLY_RESOURCE, &reply, &bytes, &cache);
    if (ret) { discard(m); return ret; }
    m->transport.reply = reply; m->transport.reply_size = (size_t)bytes;
    const VkCommandStreamDescriptionMESA description = {
#ifdef __linux__
        .resourceId = g2_renderer_blob_wire_id(m->transport.renderer, REPLY_RESOURCE), .size = (size_t)bytes,
#else
        .resourceId = REPLY_RESOURCE, .size = (size_t)bytes,
#endif
    };
    unsigned char setup[64];
    struct vn_cs_encoder encoder = {.data = setup, .capacity = sizeof(setup)};
    vn_encode_vkSetReplyCommandStreamMESA(&encoder, 0, &description);
    ret = encoder.fatal ? EPROTO : g2_renderer_submit(m->transport.renderer, CONTEXT, setup, encoder.used);
    const VkApplicationInfo app = {
        .sType = VK_STRUCTURE_TYPE_APPLICATION_INFO,
        .pApplicationName = "g2-real-native-memory", .apiVersion = VK_API_VERSION_1_1,
    };
    const VkInstanceCreateInfo instance_info = {
        .sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app,
    };
    m->instance = (VkInstance)(uintptr_t)0x100;
    if (!ret) ret = vk_result(m, vn_call_vkCreateInstance(&m->transport, &instance_info, NULL, &m->instance));
    if (!ret) m->instance_live = true;
    uint32_t count = 0;
    if (!ret) ret = vk_result(m, vn_call_vkEnumeratePhysicalDevices(&m->transport, m->instance, &count, NULL));
    if (!ret && (!count || count > 4)) ret = ENOTSUP;
    VkPhysicalDevice devices[4];
    for (unsigned i = 0; i < 4; ++i) devices[i] = (VkPhysicalDevice)(uintptr_t)(0x200 + i);
    if (!ret) ret = vk_result(m, vn_call_vkEnumeratePhysicalDevices(&m->transport, m->instance, &count, devices));
    if (!ret) {
        m->physical = devices[0];
        VkPhysicalDeviceProperties props = {0};
        vn_call_vkGetPhysicalDeviceProperties(&m->transport, m->physical, &props);
        ret = m->transport.error;
        memcpy(m->info.device_name, props.deviceName, sizeof(m->info.device_name));
        m->info.device_name[sizeof(m->info.device_name) - 1] = 0;
        m->info.api = props.apiVersion; m->info.driver = props.driverVersion;
        m->info.vendor = props.vendorID; m->info.device = props.deviceID; m->info.device_type = props.deviceType;
    }
    uint32_t queues = 0;
    VkQueueFamilyProperties families[16];
    if (!ret) {
        vn_call_vkGetPhysicalDeviceQueueFamilyProperties(&m->transport, m->physical, &queues, NULL);
        ret = m->transport.error;
        if (!ret && (!queues || queues > 16)) ret = ENOTSUP;
    }
    if (!ret) {
        vn_call_vkGetPhysicalDeviceQueueFamilyProperties(&m->transport, m->physical, &queues, families);
        ret = m->transport.error;
        bool found = false;
        for (uint32_t i = 0; !ret && i < queues; ++i) {
            if (families[i].queueCount && (families[i].queueFlags & VK_QUEUE_TRANSFER_BIT)) {
                m->info.queue_family = i; found = true; break;
            }
        }
        if (!found) ret = ENOTSUP;
    }
    VkPhysicalDeviceMemoryProperties properties;
    if (!ret) {
        vn_call_vkGetPhysicalDeviceMemoryProperties(&m->transport, m->physical, &properties);
        ret = m->transport.error;
        bool found = false;
        const uint32_t required = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT |
            VK_MEMORY_PROPERTY_HOST_COHERENT_BIT | VK_MEMORY_PROPERTY_HOST_CACHED_BIT;
        for (uint32_t i = 0; !ret && i < properties.memoryTypeCount; ++i) {
            if ((properties.memoryTypes[i].propertyFlags & required) == required) {
                m->info.memory_type = i; m->info.memory_flags = properties.memoryTypes[i].propertyFlags;
                found = true; break;
            }
        }
        if (!found) ret = ENOTSUP;
    }
    const float priority = 1;
    const VkDeviceQueueCreateInfo queue = {
        .sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueFamilyIndex = m->info.queue_family,
        .queueCount = 1, .pQueuePriorities = &priority,
    };
    VkPhysicalDeviceTimelineSemaphoreFeatures timeline = {
        .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES,
    };
    const char *extension = VK_KHR_TIMELINE_SEMAPHORE_EXTENSION_NAME;
    if (!ret && gated) {
        VkPhysicalDeviceFeatures2 features = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, .pNext = &timeline};
        vn_call_vkGetPhysicalDeviceFeatures2(&m->transport, m->physical, &features);
        ret = m->transport.error;
        if (!ret && !timeline.timelineSemaphore) ret = ENOTSUP;
    }
    const VkDeviceCreateInfo device_info = {
        .sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue,
        .pNext = gated ? &timeline : NULL,
        .enabledExtensionCount = gated ? 1 : 0, .ppEnabledExtensionNames = gated ? &extension : NULL,
    };
    m->device = (VkDevice)(uintptr_t)0x300;
    if (!ret) ret = vk_result(m, vn_call_vkCreateDevice(&m->transport, m->physical, &device_info, NULL, &m->device));
    if (!ret) m->device_live = true;
    if (!ret && gated) {
        const VkSemaphoreTypeCreateInfo type = {.sType = VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO,
            .semaphoreType = VK_SEMAPHORE_TYPE_TIMELINE, .initialValue = 0};
        const VkSemaphoreCreateInfo create = {.sType = VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, .pNext = &type};
        m->gate = (VkSemaphore)(uintptr_t)0x405;
        ret = vk_result(m, vn_call_vkCreateSemaphore(&m->transport, m->device, &create, NULL, &m->gate));
        if (!ret) m->gate_live = true;
    }
    *info = m->info;
    if (ret) { discard(m); return ret; }
    *out = m;
    return 0;
}
int g2_native_memory_open(G2NativeMemory **out, G2NativeMemoryInfo *info) { return memory_open(out, info, false); }
int g2_native_memory_open_gated(G2NativeMemory **out, G2NativeMemoryInfo *info) { return memory_open(out, info, true); }

int g2_native_signal_gate(G2Renderer *renderer, uint32_t context)
{
    const VkSemaphoreSignalInfo signal = {.sType = VK_STRUCTURE_TYPE_SEMAPHORE_SIGNAL_INFO,
        .semaphore = (VkSemaphore)(uintptr_t)0x405, .value = 1};
    unsigned char bytes[128];
    struct vn_cs_encoder encoder = {.data = bytes, .capacity = sizeof(bytes)};
    vn_encode_vkSignalSemaphore(&encoder, 0, (VkDevice)(uintptr_t)0x300, &signal);
    return encoder.fatal ? EPROTO : g2_renderer_submit(renderer, context, bytes, encoder.used);
}

G2Renderer *g2_native_memory_renderer(G2NativeMemory *m) { return m ? m->transport.renderer : NULL; }
uint32_t g2_native_memory_context(G2NativeMemory *m) { return m ? CONTEXT : 0; }
G2NativeMemoryInfo g2_native_memory_info(G2NativeMemory *m) { return m ? m->info : (G2NativeMemoryInfo){0}; }

int g2_native_memory_allocate(G2NativeMemory *m, uint64_t blob, uint64_t size)
{
    if (!m || blob < 0x1000 || !size || size % (uint64_t)getpagesize()) return EINVAL;
    if (size > 1024 * 1024 || m->info.live_bytes > 1024 * 1024 - size) return ENOSPC;
    for (unsigned i = 0; i < MAX_ALLOCATIONS; ++i) if (m->allocations[i].id == blob) return EEXIST;
    for (unsigned i = 0; i < MAX_ALLOCATIONS; ++i) {
        if (m->allocations[i].id) continue;
        activate(m);
        const VkMemoryAllocateInfo info = {
            .sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
            .allocationSize = size, .memoryTypeIndex = m->info.memory_type,
        };
        VkDeviceMemory memory = (VkDeviceMemory)(uintptr_t)blob;
        int ret = vk_result(m, vn_call_vkAllocateMemory(&m->transport, m->device, &info, NULL, &memory));
        if (ret) return ret;
        if ((uint64_t)(uintptr_t)memory != blob) return EPROTO;
        m->allocations[i].id = blob; m->allocations[i].size = size;
        m->info.allocations++; m->info.live_bytes += size;
        return 0;
    }
    return ENOSPC;
}
int g2_native_memory_free(G2NativeMemory *m, uint64_t blob)
{
    if (!m) return EINVAL;
    if (m->fill.blob == blob && m->fill.buffer_live) return EBUSY;
    for (unsigned i = 0; i < MAX_ALLOCATIONS; ++i) {
        if (m->allocations[i].id != blob || !blob) continue;
        if (g2_renderer_blob_references(m->transport.renderer, CONTEXT, blob)) return EBUSY;
        activate(m);
        vn_async_vkFreeMemory(&m->transport, m->device, (VkDeviceMemory)(uintptr_t)blob, NULL);
        if (m->transport.error) return m->transport.error;
        m->info.frees++; m->info.live_bytes -= m->allocations[i].size;
        m->allocations[i].id = 0; m->allocations[i].size = 0;
        return 0;
    }
    return ENOENT;
}
int g2_native_memory_reject_bad_type(G2NativeMemory *m)
{
    if (!m) return EINVAL;
    activate(m);
    const VkMemoryAllocateInfo info = {
        .sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = 16384, .memoryTypeIndex = 32,
    };
    VkDeviceMemory memory = (VkDeviceMemory)(uintptr_t)0x800;
    VkResult result = vn_call_vkAllocateMemory(&m->transport, m->device, &info, NULL, &memory);
    m->info.last_vk_result = result;
    return m->transport.error ? m->transport.error : result == VK_ERROR_UNKNOWN ? 0 : EPROTO;
}
int g2_native_memory_close(G2NativeMemory *m)
{
    if (!m) return EINVAL;
    if (m->info.live_bytes || m->fill.buffer_live || m->fill.pool_live || m->fill.fence_live || m->fill.info.retained) return EBUSY;
    G2RendererCounts counts = g2_renderer_counts(m->transport.renderer);
    if (counts.resources != 1 || counts.maps != 1) return EBUSY;
    activate(m);
    if (m->device_live) {
        vn_async_vkDestroyDevice(&m->transport, m->device, NULL);
        if (m->transport.error) return m->transport.error;
        m->device_live = false;
    }
    if (m->instance_live) {
        vn_async_vkDestroyInstance(&m->transport, m->instance, NULL);
        if (m->transport.error) return m->transport.error;
        m->instance_live = false;
    }
    return discard(m);
}

static int fill_result(G2NativeMemory *m, VkResult result)
{
    m->fill.info.last_vk_result = result;
    return vk_result(m, result);
}
int g2_native_fill_prepare(G2NativeMemory *m, uint64_t blob, uint32_t resource, uint64_t bytes)
{
    if (!m || !bytes || bytes % 4 || m->fill.buffer_live || m->fill.info.retained) return EINVAL;
    uint64_t allocation = 0;
    for (unsigned i = 0; i < MAX_ALLOCATIONS; ++i)
        if (m->allocations[i].id == blob) allocation = m->allocations[i].size;
    if (!allocation || bytes > allocation) return EINVAL;
    activate(m);
    m->fill.blob = blob; m->fill.resource = resource; m->fill.bytes = bytes;
    const VkPhysicalDeviceExternalBufferInfo query = {
        .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_BUFFER_INFO,
        .usage = VK_BUFFER_USAGE_TRANSFER_DST_BIT,
        .handleType = VK_EXTERNAL_MEMORY_HANDLE_TYPE_MTLBUFFER_BIT_EXT,
    };
    VkExternalBufferProperties external = {.sType = VK_STRUCTURE_TYPE_EXTERNAL_BUFFER_PROPERTIES};
    m->fill.info.stage = 1;
    vn_call_vkGetPhysicalDeviceExternalBufferProperties(&m->transport, m->physical, &query, &external);
    if (m->transport.error) return m->transport.error;
    m->fill.info.external_features = external.externalMemoryProperties.externalMemoryFeatures;
    m->fill.info.compatible_handles = external.externalMemoryProperties.compatibleHandleTypes;
    if (!(m->fill.info.external_features & VK_EXTERNAL_MEMORY_FEATURE_IMPORTABLE_BIT) ||
        !(m->fill.info.compatible_handles & VK_EXTERNAL_MEMORY_HANDLE_TYPE_MTLBUFFER_BIT_EXT) ||
        (m->fill.info.external_features & VK_EXTERNAL_MEMORY_FEATURE_DEDICATED_ONLY_BIT)) return ENOTSUP;
    const VkExternalMemoryBufferCreateInfo external_create = {
        .sType = VK_STRUCTURE_TYPE_EXTERNAL_MEMORY_BUFFER_CREATE_INFO,
        .handleTypes = VK_EXTERNAL_MEMORY_HANDLE_TYPE_MTLBUFFER_BIT_EXT,
    };
    const VkBufferCreateInfo buffer = {
        .sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .pNext = &external_create,
        .size = bytes, .usage = VK_BUFFER_USAGE_TRANSFER_DST_BIT, .sharingMode = VK_SHARING_MODE_EXCLUSIVE,
    };
    m->fill.buffer = (VkBuffer)(uintptr_t)0x400;
    m->fill.info.stage = 2;
    int ret = fill_result(m, vn_call_vkCreateBuffer(&m->transport, m->device, &buffer, NULL, &m->fill.buffer));
    if (ret) return ret;
    m->fill.buffer_live = true;
    VkMemoryRequirements requirements = {0};
    m->fill.info.stage = 3;
    vn_call_vkGetBufferMemoryRequirements(&m->transport, m->device, m->fill.buffer, &requirements);
    if (m->transport.error) return m->transport.error;
    m->fill.info.requirement_size = requirements.size;
    m->fill.info.requirement_alignment = requirements.alignment;
    m->fill.info.memory_bits = requirements.memoryTypeBits;
    if (!requirements.alignment || requirements.size > allocation || m->info.memory_type >= 32 ||
        !(requirements.memoryTypeBits & (1u << m->info.memory_type))) return ENOTSUP;
    m->fill.info.stage = 4;
    ret = fill_result(m, vn_call_vkBindBufferMemory(&m->transport, m->device, m->fill.buffer,
                                                   (VkDeviceMemory)(uintptr_t)blob, 0));
    if (ret) return ret;
    const VkCommandPoolCreateInfo pool = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .queueFamilyIndex = m->info.queue_family,
    };
    m->fill.pool = (VkCommandPool)(uintptr_t)0x401;
    m->fill.info.stage = 5;
    ret = fill_result(m, vn_call_vkCreateCommandPool(&m->transport, m->device, &pool, NULL, &m->fill.pool));
    if (ret) return ret;
    m->fill.pool_live = true;
    const VkCommandBufferAllocateInfo commands = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = m->fill.pool,
        .level = VK_COMMAND_BUFFER_LEVEL_PRIMARY, .commandBufferCount = 1,
    };
    m->fill.command = (VkCommandBuffer)(uintptr_t)0x402;
    m->fill.info.stage = 6;
    ret = fill_result(m, vn_call_vkAllocateCommandBuffers(&m->transport, m->device, &commands, &m->fill.command));
    if (ret) return ret;
    m->fill.queue = (VkQueue)(uintptr_t)0x403;
    m->fill.info.stage = 7;
    const VkDeviceQueueTimelineInfoMESA timeline = {
        .sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_TIMELINE_INFO_MESA, .ringIdx = 1,
    };
    const VkDeviceQueueInfo2 queue_info = {
        .sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_INFO_2,
        .pNext = &timeline, .queueFamilyIndex = m->info.queue_family, .queueIndex = 0,
    };
    vn_call_vkGetDeviceQueue2(&m->transport, m->device, &queue_info, &m->fill.queue);
    if (m->transport.error) return m->transport.error;
    const VkFenceCreateInfo fence = {.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO};
    m->fill.fence = (VkFence)(uintptr_t)0x404;
    m->fill.info.stage = 8;
    ret = fill_result(m, vn_call_vkCreateFence(&m->transport, m->device, &fence, NULL, &m->fill.fence));
    if (!ret) m->fill.fence_live = true;
    return ret;
}
int g2_native_fill_submit(G2NativeMemory *m, uint32_t pattern)
{
    if (!m || !m->fill.buffer_live || !m->fill.pool_live || !m->fill.fence_live || m->fill.submitted) return EINVAL;
    activate(m);
    const VkCommandBufferBeginInfo begin = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
    };
    int ret = fill_result(m, vn_call_vkBeginCommandBuffer(&m->transport, m->fill.command, &begin));
    if (ret) return ret;
    vn_async_vkCmdFillBuffer(&m->transport, m->fill.command, m->fill.buffer, 0, m->fill.bytes, pattern);
    if (m->transport.error) return m->transport.error;
    const VkMemoryBarrier visible = {
        .sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER,
        .srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT, .dstAccessMask = VK_ACCESS_HOST_READ_BIT,
    };
    vn_async_vkCmdPipelineBarrier(&m->transport, m->fill.command,
        VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_HOST_BIT, 0, 1, &visible, 0, NULL, 0, NULL);
    if (m->transport.error) return m->transport.error;
    ret = fill_result(m, vn_call_vkEndCommandBuffer(&m->transport, m->fill.command));
    if (ret) return ret;
    ret = g2_renderer_blob_pin(m->transport.renderer, m->fill.resource, CONTEXT, m->fill.blob);
    if (ret) return ret;
    m->fill.info.retained = 1;
    /* Submission is potentially in flight even if its transport reply is lost. */
    m->fill.submitted = true;
    const uint64_t value = 1;
    const VkPipelineStageFlags stage = VK_PIPELINE_STAGE_TRANSFER_BIT;
    const VkTimelineSemaphoreSubmitInfo gate = {.sType = VK_STRUCTURE_TYPE_TIMELINE_SEMAPHORE_SUBMIT_INFO,
        .waitSemaphoreValueCount = 1, .pWaitSemaphoreValues = &value};
    const VkSubmitInfo submit = {
        .sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &m->fill.command,
        .pNext = m->gated ? &gate : NULL, .waitSemaphoreCount = m->gated ? 1 : 0,
        .pWaitSemaphores = m->gated ? &m->gate : NULL, .pWaitDstStageMask = m->gated ? &stage : NULL,
    };
    ret = fill_result(m, vn_call_vkQueueSubmit(&m->transport, m->fill.queue, 1, &submit, m->fill.fence));
    if (ret) { m->fill.info.cleanup_debt = 1; return ret; }
    m->fill.info.submissions++;
    return 0;
}
int g2_native_fill_wait(G2NativeMemory *m, uint32_t milliseconds)
{
    if (!m || !m->fill.submitted || milliseconds > 3000) return EINVAL;
    if (m->fill.info.fence_complete) return 0;
    /* Zero budget deliberately does not poll. It tests fail-closed retention,
     * not that a fast GPU was actually stalled in flight. */
    if (!milliseconds) { m->fill.info.cleanup_debt = 1; return ETIMEDOUT; }
    activate(m);
    struct timespec begin, now;
    clock_gettime(CLOCK_MONOTONIC, &begin);
    do {
        VkResult result = vn_call_vkGetFenceStatus(&m->transport, m->device, m->fill.fence);
        m->fill.info.last_vk_result = result;
        if (m->transport.error) { m->fill.info.cleanup_debt = 1; return m->transport.error; }
        if (result == VK_SUCCESS) {
            m->fill.info.fence_complete = 1; m->fill.info.cleanup_debt = 0;
            return 0;
        }
        if (result != VK_NOT_READY) { m->fill.info.cleanup_debt = 1; return EIO; }
        clock_gettime(CLOCK_MONOTONIC, &now);
        uint64_t elapsed = (uint64_t)(now.tv_sec - begin.tv_sec) * 1000000000;
        if (now.tv_nsec >= begin.tv_nsec) elapsed += (uint64_t)(now.tv_nsec - begin.tv_nsec);
        else elapsed -= (uint64_t)(begin.tv_nsec - now.tv_nsec);
        if (elapsed >= (uint64_t)milliseconds * 1000000) break;
        const struct timespec pause = {.tv_nsec = 1000000};
        nanosleep(&pause, NULL);
    } while (true);
    m->fill.info.cleanup_debt = 1;
    return ETIMEDOUT;
}
int g2_native_fill_cleanup(G2NativeMemory *m)
{
    if (!m) return EINVAL;
    if (m->fill.submitted && !m->fill.info.fence_complete) { m->fill.info.cleanup_debt = 1; return EBUSY; }
    activate(m);
    if (m->gate_live) {
        vn_async_vkDestroySemaphore(&m->transport, m->device, m->gate, NULL);
        if (m->transport.error) return m->transport.error;
        m->gate_live = false;
    }
    if (m->fill.fence_live) {
        vn_async_vkDestroyFence(&m->transport, m->device, m->fill.fence, NULL);
        if (m->transport.error) return m->transport.error;
        m->fill.fence_live = false;
    }
    if (m->fill.pool_live) {
        vn_async_vkDestroyCommandPool(&m->transport, m->device, m->fill.pool, NULL);
        if (m->transport.error) return m->transport.error;
        m->fill.pool_live = false;
    }
    if (m->fill.buffer_live) {
        vn_async_vkDestroyBuffer(&m->transport, m->device, m->fill.buffer, NULL);
        if (m->transport.error) return m->transport.error;
        m->fill.buffer_live = false;
    }
    if (m->fill.info.retained) {
        int ret = g2_renderer_blob_unpin(m->transport.renderer, m->fill.resource);
        if (ret) return ret;
        m->fill.info.retained = 0;
    }
    return 0;
}
G2NativeFillInfo g2_native_fill_info(G2NativeMemory *m)
{
    if (!m) return (G2NativeFillInfo){0};
    G2NativeFillInfo info = m->fill.info;
    info.live_objects = m->fill.buffer_live + m->fill.pool_live + m->fill.fence_live;
    if (m->transport.error && info.live_objects) info.cleanup_debt = 1;
    return info;
}
int g2_native_fill_release_probe(G2NativeMemory *m)
{
    if (!m || !m->fill.info.retained) return EINVAL;
    if (g2_renderer_blob_unmap(m->transport.renderer, m->fill.resource) != EBUSY ||
        g2_renderer_blob_destroy(m->transport.renderer, m->fill.resource) != EBUSY ||
        g2_native_memory_free(m, m->fill.blob) != EBUSY || g2_native_memory_close(m) != EBUSY) return EPROTO;
    return 0;
}
