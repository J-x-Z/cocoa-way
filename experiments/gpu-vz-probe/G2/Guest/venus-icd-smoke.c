#include <vulkan/vulkan.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

static int result(VkResult value, const char *operation)
{
    printf("G2_ICD_CALL operation=%s result=%d\n", operation, value);
    return value == VK_SUCCESS;
}

int main(void)
{
    setvbuf(stdout, NULL, _IONBF, 0);
    VkInstance instance = VK_NULL_HANDLE;
    VkDevice device = VK_NULL_HANDLE;
    int status = 1;
    uint32_t version = 0;
    if (!result(vkEnumerateInstanceVersion(&version), "vkEnumerateInstanceVersion")) return 1;
    printf("G2_ICD_LOADER version=%u\n", version);
    const VkApplicationInfo application = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO,
        .pApplicationName = "g2-stock-venus-device-smoke", .apiVersion = VK_API_VERSION_1_1};
    const VkInstanceCreateInfo create = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,
        .pApplicationInfo = &application};
    if (!result(vkCreateInstance(&create, NULL, &instance), "vkCreateInstance")) return 1;
    uint32_t count = 0;
    VkPhysicalDevice physical[16];
    if (!result(vkEnumeratePhysicalDevices(instance, &count, NULL), "vkEnumeratePhysicalDevices_count") || !count || count > 16)
        goto done;
    if (!result(vkEnumeratePhysicalDevices(instance, &count, physical), "vkEnumeratePhysicalDevices_list")) goto done;
    VkPhysicalDevice selected = VK_NULL_HANDLE;
    for (uint32_t i = 0; i < count; ++i) {
        VkPhysicalDeviceProperties basic;
        vkGetPhysicalDeviceProperties(physical[i], &basic);
        if (basic.apiVersion < VK_API_VERSION_1_2) {
            uint32_t extensions = 0;
            VkExtensionProperties names[512];
            if (!result(vkEnumerateDeviceExtensionProperties(physical[i], NULL, &extensions, NULL), "device_extensions_count") || extensions > 512)
                goto done;
            if (!result(vkEnumerateDeviceExtensionProperties(physical[i], NULL, &extensions, names), "device_extensions_list")) goto done;
            int has_driver_properties = 0;
            for (uint32_t e = 0; e < extensions; ++e)
                if (!strcmp(names[e].extensionName, VK_KHR_DRIVER_PROPERTIES_EXTENSION_NAME)) has_driver_properties = 1;
            if (!has_driver_properties) { fprintf(stderr, "G2_ICD_FAIL missing_driver_identity_query\n"); goto done; }
        }
        VkPhysicalDeviceDriverProperties driver = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES};
        VkPhysicalDeviceProperties2 properties = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2, .pNext = &driver};
        vkGetPhysicalDeviceProperties2(physical[i], &properties);
        printf("G2_ICD_PHYSICAL name=%s vendor=%u type=%u driver_id=%u driver=%s api=%u\n",
            properties.properties.deviceName, properties.properties.vendorID, properties.properties.deviceType,
            driver.driverID, driver.driverName, properties.properties.apiVersion);
        if (driver.driverID == VK_DRIVER_ID_MESA_VENUS && properties.properties.vendorID == 0x106b &&
            properties.properties.deviceType != VK_PHYSICAL_DEVICE_TYPE_CPU) selected = physical[i];
    }
    if (selected == VK_NULL_HANDLE) { fprintf(stderr, "G2_ICD_FAIL no_native_backed_Mesa_Venus_device\n"); goto done; }
    VkQueueFamilyProperties families[32];
    uint32_t family_count = 0, family = UINT32_MAX;
    vkGetPhysicalDeviceQueueFamilyProperties(selected, &family_count, NULL);
    if (!family_count || family_count > 32) goto done;
    vkGetPhysicalDeviceQueueFamilyProperties(selected, &family_count, families);
    for (uint32_t i = 0; i < family_count; ++i) {
        if (families[i].queueCount && families[i].queueFlags & (VK_QUEUE_GRAPHICS_BIT | VK_QUEUE_COMPUTE_BIT)) { family = i; break; }
    }
    if (family == UINT32_MAX) goto done;
    const float priority = 1.0f;
    const VkDeviceQueueCreateInfo queue = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
        .queueFamilyIndex = family, .queueCount = 1, .pQueuePriorities = &priority};
    const VkDeviceCreateInfo info = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
        .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue};
    if (!result(vkCreateDevice(selected, &info, NULL, &device), "vkCreateDevice")) goto done;
    vkDestroyDevice(device, NULL); device = VK_NULL_HANDLE;
    printf("G2_ICD_DEVICE_DESTROYED\n");
    status = 0;
done:
    if (device != VK_NULL_HANDLE) vkDestroyDevice(device, NULL);
    vkDestroyInstance(instance, NULL);
    printf("G2_ICD_INSTANCE_DESTROYED\n");
    if (!status) printf("G2_ICD_SMOKE_PASS app_memory_allocations=0 app_queue_submits=0 stock_icd=true\n");
    else fprintf(stderr, "G2_ICD_FAIL device_smoke\n");
    return status;
}
