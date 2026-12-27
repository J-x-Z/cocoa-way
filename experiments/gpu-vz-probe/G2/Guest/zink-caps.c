// Identical query on the host and in the guest. No logical device is created.
#include <stdio.h>
#include <string.h>
#include <vulkan/vulkan.h>

int main(void) {
    VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_1};
    VkInstanceCreateInfo create = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
    VkInstance instance;
    if (vkCreateInstance(&create, NULL, &instance) != VK_SUCCESS) return 1;
    VkPhysicalDevice devices[8];
    uint32_t count = 8;
    int rc = 1;
    if (vkEnumeratePhysicalDevices(instance, &count, devices) != VK_SUCCESS || count == 0) goto done;
    for (uint32_t i = 0; i < count; i++) {
        VkExtensionProperties extensions[512];
        uint32_t n = 512;
        if (vkEnumerateDeviceExtensionProperties(devices[i], NULL, &n, extensions) != VK_SUCCESS) goto done;
        unsigned ext = 0, khr = 0;
        for (uint32_t j = 0; j < n; j++) {
            ext |= !strcmp(extensions[j].extensionName, VK_EXT_ROBUSTNESS_2_EXTENSION_NAME);
            khr |= !strcmp(extensions[j].extensionName, VK_KHR_ROBUSTNESS_2_EXTENSION_NAME);
        }
        VkPhysicalDeviceDriverProperties driver = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES};
        VkPhysicalDeviceProperties2 props = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2, .pNext = &driver};
        vkGetPhysicalDeviceProperties2(devices[i], &props);
        VkPhysicalDeviceRobustness2FeaturesEXT rob = {
            .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ROBUSTNESS_2_FEATURES_EXT};
        VkPhysicalDeviceFeatures2 features = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2,
            .pNext = ext || khr ? &rob : NULL};
        vkGetPhysicalDeviceFeatures2(devices[i], &features);
        printf("G2_ZINK_CAPS vendor=%u type=%u driver=%u ext=%u khr=%u null=%u image=%u buffer=%u name=%s\n",
               props.properties.vendorID, props.properties.deviceType, driver.driverID, ext, khr, rob.nullDescriptor,
               rob.robustImageAccess2, rob.robustBufferAccess2, props.properties.deviceName);
    }
    rc = 0;
done:
    vkDestroyInstance(instance, NULL);
    return rc;
}
