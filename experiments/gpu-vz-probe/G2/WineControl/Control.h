/* Platform glue for G2's serial control. No WSI, input, or pacing. */
#include <vulkan/vulkan.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

#if defined(_WIN32) && defined(__x86_64__)
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#ifndef G2_VERIFY
static uint64_t frequency;
#endif

static int identify(void)
{
    typedef const char *(__cdecl *version_fn)(void);
    version_fn version = (version_fn)GetProcAddress(GetModuleHandleA("ntdll.dll"), "wine_get_version");
#ifdef G2_VERIFY
    if (!version) return 0;
    printf("CONTROL untimed wine-x64 version=%s\n", version());
#else
    LARGE_INTEGER hz;
    if (!version || !QueryPerformanceFrequency(&hz) || hz.QuadPart <= 0 || hz.QuadPart > 1000000000)
        return 0;
    frequency = (uint64_t)hz.QuadPart;
    printf("CONTROL wine-x64 version=%s qpc_hz=%llu\n", version(), (unsigned long long)frequency);
#endif
    return 1;
}

#ifndef G2_VERIFY
static uint64_t monotonic_ns(void)
{
    LARGE_INTEGER now;
    if (!QueryPerformanceCounter(&now) || now.QuadPart < 0) return 0;
    uint64_t ticks = (uint64_t)now.QuadPart;
    return (ticks / frequency) * UINT64_C(1000000000) +
           (ticks % frequency) * UINT64_C(1000000000) / frequency;
}
#endif
#elif defined(__APPLE__) && (defined(__arm64__) || defined(G2_VERIFY))
#include <time.h>
static int identify(void)
{
#ifdef G2_VERIFY
    puts("CONTROL untimed macOS");
#else
    puts("CONTROL native-arm64 clock=monotonic");
#endif
    return 1;
}
#else
#error "This control pairs macOS arm64 with Wine x86-64"
#endif

/* Wine can filter the portability extension. Enable it whenever advertised. */
static int portability(VkPhysicalDevice gpu)
{
    VkExtensionProperties list[512];
    uint32_t count = sizeof(list) / sizeof(list[0]);
    if (vkEnumerateDeviceExtensionProperties(gpu, NULL, &count, list) != VK_SUCCESS) return -1;
    for (uint32_t i = 0; i < count; ++i)
        if (!strcmp(list[i].extensionName, "VK_KHR_portability_subset")) return 1;
#ifdef _WIN32
    return 0;
#else
    return -1;
#endif
}
