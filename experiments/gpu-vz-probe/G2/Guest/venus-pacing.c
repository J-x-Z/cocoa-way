// Explicit Vulkan layer only for the isolated, single-threaded, one-surface
// vkcube test. No system installation, application changes or input hooks.
#define _POSIX_C_SOURCE 200809L
#define VK_USE_PLATFORM_WAYLAND_KHR
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#include <vulkan/vk_layer.h>
#include <wayland-client.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#ifndef G2_SUSTAINED
#define G2_SUSTAINED 0
#endif

static PFN_vkGetInstanceProcAddr next_instance;
static PFN_vkGetDeviceProcAddr next_device;
static PFN_vkAcquireNextImageKHR acquire;
static PFN_vkQueuePresentKHR present;
static VkInstance instance;
static struct wl_display *display;
static struct wl_surface *surface;
static struct wl_event_queue *events;
static int paced;
enum { LIMIT = G2_SUSTAINED ? 1449 : 128 };
static struct sample { uint64_t start, submit, returned, done; } samples[LIMIT];
static unsigned count;

static uint64_t now(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) return 0;
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static VkResult create_instance(const VkInstanceCreateInfo *info, const VkAllocationCallbacks *alloc,
                                VkInstance *out) {
    const char *mode = getenv("G2_PACING");
    if (instance || !mode || (strcmp(mode, "trace") && strcmp(mode, "pace")))
        return VK_ERROR_INITIALIZATION_FAILED;
    paced = !strcmp(mode, "pace");
    const VkLayerInstanceCreateInfo *link = info->pNext;
    while (link && (link->sType != VK_STRUCTURE_TYPE_LOADER_INSTANCE_CREATE_INFO ||
                    link->function != VK_LAYER_LINK_INFO)) link = link->pNext;
    if (!link || !link->u.pLayerInfo) return VK_ERROR_INITIALIZATION_FAILED;
    next_instance = link->u.pLayerInfo->pfnNextGetInstanceProcAddr;
    ((VkLayerInstanceCreateInfo *)link)->u.pLayerInfo = link->u.pLayerInfo->pNext;
    PFN_vkCreateInstance create = (PFN_vkCreateInstance)next_instance(NULL, "vkCreateInstance");
    if (!create) return VK_ERROR_INITIALIZATION_FAILED;
    VkResult result = create(info, alloc, out);
    if (result == VK_SUCCESS) instance = *out;
    return result;
}

static VkResult create_device(VkPhysicalDevice gpu, const VkDeviceCreateInfo *info,
                              const VkAllocationCallbacks *alloc, VkDevice *out) {
    const VkLayerDeviceCreateInfo *link = info->pNext;
    while (link && (link->sType != VK_STRUCTURE_TYPE_LOADER_DEVICE_CREATE_INFO ||
                    link->function != VK_LAYER_LINK_INFO)) link = link->pNext;
    if (!link || !link->u.pLayerInfo || present) return VK_ERROR_INITIALIZATION_FAILED;
    next_device = link->u.pLayerInfo->pfnNextGetDeviceProcAddr;
    PFN_vkCreateDevice create = (PFN_vkCreateDevice)link->u.pLayerInfo->pfnNextGetInstanceProcAddr(
        instance, "vkCreateDevice");
    ((VkLayerDeviceCreateInfo *)link)->u.pLayerInfo = link->u.pLayerInfo->pNext;
    if (!create) return VK_ERROR_INITIALIZATION_FAILED;
    VkResult result = create(gpu, info, alloc, out);
    if (result == VK_SUCCESS) {
        acquire = (PFN_vkAcquireNextImageKHR)next_device(*out, "vkAcquireNextImageKHR");
        present = (PFN_vkQueuePresentKHR)next_device(*out, "vkQueuePresentKHR");
    }
    return result;
}

static VkResult create_surface(VkInstance inst, const VkWaylandSurfaceCreateInfoKHR *info,
                               const VkAllocationCallbacks *alloc, VkSurfaceKHR *out) {
    PFN_vkCreateWaylandSurfaceKHR create = (PFN_vkCreateWaylandSurfaceKHR)
        next_instance(inst, "vkCreateWaylandSurfaceKHR");
    if (display || !create) return VK_ERROR_INITIALIZATION_FAILED;
    VkResult result = create(inst, info, alloc, out);
    if (result == VK_SUCCESS) {
        surface = info->surface;
        display = info->display;
    }
    return result;
}

static void destroy_surface(VkInstance inst, VkSurfaceKHR handle, const VkAllocationCallbacks *alloc) {
    PFN_vkDestroySurfaceKHR destroy = (PFN_vkDestroySurfaceKHR)next_instance(inst, "vkDestroySurfaceKHR");
    if (events) wl_event_queue_destroy(events);
    events = NULL;
    destroy(inst, handle, alloc);
    // Don't write to the serial console in the measured path.
    for (unsigned i = 0; i < count; ++i) {
        struct sample s = samples[i];
        if (G2_SUSTAINED) {
            printf("%s%u:%llu:%llu:%llu:%llu%s", i % 6 ? " " : "G2_PCS ", i + 1,
                   (unsigned long long)s.start, (unsigned long long)s.submit,
                   (unsigned long long)s.returned, (unsigned long long)s.done,
                   i % 6 == 5 || i + 1 == count ? "\n" : "");
            continue;
        }
        printf("G2_PACE index=%u start=%llu submit=%llu returned=%llu done=%llu\n",
               i + 1, (unsigned long long)s.start, (unsigned long long)s.submit,
               (unsigned long long)s.returned, (unsigned long long)s.done);
    }
    printf("G2_PACE_END frames=%u paced=%d\n", count, paced);
}

static VkResult next_image(VkDevice dev, VkSwapchainKHR chain, uint64_t timeout,
                           VkSemaphore semaphore, VkFence fence, uint32_t *index) {
    if (!acquire || count >= LIMIT || samples[count].start) return VK_ERROR_INITIALIZATION_FAILED;
    samples[count].start = now();
    return acquire(dev, chain, timeout, semaphore, fence, index);
}

static void frame_done(void *data, struct wl_callback *callback, uint32_t ms) {
    (void)callback;
    (void)ms;
    ((struct sample *)data)->done = now();
}

static VkResult queue_present(VkQueue queue, const VkPresentInfoKHR *info) {
    static const struct wl_callback_listener listener = { .done = frame_done };
    if (!present || !display || count >= LIMIT || !samples[count].start || info->swapchainCount != 1)
        return VK_ERROR_INITIALIZATION_FAILED;
    struct sample *s = &samples[count];
    struct wl_callback *callback = NULL;
    if (paced) {
        // Request feedback on Mesa's upcoming commit, never commit another
        // buffer or dispatch the application's event queue from the driver.
        if (!events) events = wl_display_create_queue(display);
        if (!events) return VK_ERROR_OUT_OF_HOST_MEMORY;
        struct wl_surface *wrapper = wl_proxy_create_wrapper(surface);
        if (!wrapper) return VK_ERROR_OUT_OF_HOST_MEMORY;
        wl_proxy_set_queue((struct wl_proxy *)wrapper, events);
        callback = wl_surface_frame(wrapper);
        wl_proxy_wrapper_destroy(wrapper);
        if (!callback) return VK_ERROR_OUT_OF_HOST_MEMORY;
        if (wl_callback_add_listener(callback, &listener, s)) {
            wl_callback_destroy(callback);
            return VK_ERROR_INITIALIZATION_FAILED;
        }
    }
    s->submit = now();
    VkResult result = present(queue, info);
    s->returned = now();
    if (callback) {
        // A socket read can fill another queue before our callback arrives.
        // Block again only for the time remaining in the same deadline.
        while (result == VK_SUCCESS && !s->done) {
            uint64_t elapsed = now() - s->returned;
            if (elapsed >= UINT64_C(2000000000)) {
                result = VK_ERROR_SURFACE_LOST_KHR;
                break;
            }
            uint64_t left = UINT64_C(2000000000) - elapsed;
            struct timespec timeout = { .tv_sec = left / 1000000000, .tv_nsec = left % 1000000000 };
            if (wl_display_dispatch_queue_timeout(display, events, &timeout) < 0)
                result = VK_ERROR_SURFACE_LOST_KHR;
        }
        wl_callback_destroy(callback);
    }
    ++count;
    return result;
}

static PFN_vkVoidFunction device_proc(VkDevice dev, const char *name) {
    if (!strcmp(name, "vkGetDeviceProcAddr")) return (PFN_vkVoidFunction)device_proc;
    if (!strcmp(name, "vkAcquireNextImageKHR")) return (PFN_vkVoidFunction)next_image;
    if (!strcmp(name, "vkQueuePresentKHR")) return (PFN_vkVoidFunction)queue_present;
    return next_device ? next_device(dev, name) : NULL;
}

static PFN_vkVoidFunction instance_proc(VkInstance inst, const char *name) {
    if (!strcmp(name, "vkGetInstanceProcAddr")) return (PFN_vkVoidFunction)instance_proc;
    if (!strcmp(name, "vkCreateInstance")) return (PFN_vkVoidFunction)create_instance;
    if (!strcmp(name, "vkCreateDevice")) return (PFN_vkVoidFunction)create_device;
    if (!strcmp(name, "vkCreateWaylandSurfaceKHR")) return (PFN_vkVoidFunction)create_surface;
    if (!strcmp(name, "vkDestroySurfaceKHR")) return (PFN_vkVoidFunction)destroy_surface;
    if (!strcmp(name, "vkGetDeviceProcAddr") || !strcmp(name, "vkAcquireNextImageKHR") ||
        !strcmp(name, "vkQueuePresentKHR")) return device_proc(NULL, name);
    return next_instance ? next_instance(inst, name) : NULL;
}

__attribute__((visibility("default")))
VkResult vkNegotiateLoaderLayerInterfaceVersion(VkNegotiateLayerInterface *iface) {
    if (!iface || iface->loaderLayerInterfaceVersion < 2) return VK_ERROR_INITIALIZATION_FAILED;
    iface->loaderLayerInterfaceVersion = 2;
    iface->pfnGetInstanceProcAddr = instance_proc;
    iface->pfnGetDeviceProcAddr = device_proc;
    iface->pfnGetPhysicalDeviceProcAddr = NULL;
    return VK_SUCCESS;
}
