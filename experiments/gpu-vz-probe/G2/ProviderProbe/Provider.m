#define VK_USE_PLATFORM_METAL_EXT
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <CommonCrypto/CommonDigest.h>
#include <dlfcn.h>
#include <mach-o/dyld.h>
#include <mach-o/loader.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <vulkan/vulkan.h>

enum { BufferBytes = 65536, MaximumAllocation = 4 * 1024 * 1024 };
static unsigned liveBuffers, liveMemory, liveMappings, liveSemaphores, liveHostAllocations;
#if G2_KK_ALIAS
#include "SharedAlias.h"
static BOOL sharedAliasPassed;
#endif

static NSString *fileDigest(NSString *path) {
    FILE *file = fopen(path.fileSystemRepresentation, "rb");
    if (!file) return @"";
    CC_SHA256_CTX context; CC_SHA256_Init(&context);
    unsigned char chunk[65536], hash[CC_SHA256_DIGEST_LENGTH]; size_t count;
    while ((count = fread(chunk, 1, sizeof(chunk), file))) CC_SHA256_Update(&context, chunk, (CC_LONG)count);
    BOOL failed = ferror(file); fclose(file);
    if (failed) return @"";
    CC_SHA256_Final(hash, &context);
    NSMutableString *value = [NSMutableString string];
    for (unsigned index = 0; index < sizeof(hash); index++) [value appendFormat:@"%02x", hash[index]];
    return value;
}

static NSString *text(const char *value) { return value ? [NSString stringWithUTF8String:value] : @""; }
static void emit(NSString *event, NSDictionary *fields) {
    NSMutableDictionary *record = [fields mutableCopy]; record[@"event"] = event;
    NSData *data = [NSJSONSerialization dataWithJSONObject:record options:NSJSONWritingSortedKeys error:NULL];
    if (!data) { fputs("PROVIDER_JSON_FAILURE\n", stderr); exit(2); }
    fwrite(data.bytes, 1, data.length, stdout); fputc('\n', stdout); fflush(stdout);
}
static NSString *version(uint32_t value) {
    return [NSString stringWithFormat:@"%u.%u.%u", VK_API_VERSION_MAJOR(value), VK_API_VERSION_MINOR(value), VK_API_VERSION_PATCH(value)];
}
static NSString *machVersion(uint32_t value) {
    return [NSString stringWithFormat:@"%u.%u.%u", value >> 16, (value >> 8) & 255, value & 255];
}
static BOOL runtimeIdentity(void) {
    Dl_info loaded = {0};
    if (!dladdr((const void *)(uintptr_t)vkEnumerateInstanceVersion, &loaded) || !loaded.dli_fname) return NO;
    NSString *path = [text(loaded.dli_fname) stringByResolvingSymlinksInPath];
    NSString *binary = [NSBundle.mainBundle.executablePath stringByResolvingSymlinksInPath];
    NSMutableDictionary *record = [@{@"loaded_path": path, @"library_sha256": fileDigest(path),
        @"binary_path": binary, @"binary_sha256": fileDigest(binary)} mutableCopy];
    const struct mach_header_64 *header = loaded.dli_fbase;
    if (header->magic != MH_MAGIC_64 || header->sizeofcmds > 16 * 1024 * 1024) return NO;
    const char *cursor = (const char *)(header + 1), *end = cursor + header->sizeofcmds;
    for (uint32_t index = 0; index < header->ncmds; index++) {
        if ((size_t)(end - cursor) < sizeof(struct load_command)) return NO;
        const struct load_command *command = (const void *)cursor;
        if (command->cmdsize < sizeof(*command) || command->cmdsize > (size_t)(end - cursor)) return NO;
        if (command->cmd == LC_ID_DYLIB && command->cmdsize >= sizeof(struct dylib_command)) {
            const struct dylib_command *identity = (const void *)cursor;
            record[@"mach_current_version"] = machVersion(identity->dylib.current_version);
            record[@"mach_compatibility_version"] = machVersion(identity->dylib.compatibility_version);
        }
        if (command->cmd == LC_UUID && command->cmdsize >= sizeof(struct uuid_command)) {
            const struct uuid_command *uuid = (const void *)cursor;
            record[@"loaded_mach_uuid"] = [[NSUUID alloc] initWithUUIDBytes:uuid->uuid].UUIDString;
        }
        cursor += command->cmdsize;
    }
    emit(@"provider_runtime_identity", record);
    return [record[@"library_sha256"] length] == 64 && [record[@"binary_sha256"] length] == 64;
}
static BOOL has(VkExtensionProperties *extensions, uint32_t count, const char *name) {
    for (uint32_t index = 0; index < count; index++) if (!strcmp(extensions[index].extensionName, name)) return YES;
    return NO;
}
static NSArray *names(VkExtensionProperties *extensions, uint32_t count) {
    NSMutableArray *values = [NSMutableArray array];
    for (uint32_t index = 0; index < count; index++) [values addObject:@{@"name": text(extensions[index].extensionName), @"revision": @(extensions[index].specVersion)}];
    return values;
}
static uint8_t pattern(size_t index, uint32_t seed) { return (uint8_t)((index * 13 + (uint64_t)seed * 29) ^ (index >> 7)); }
static void fill(void *pointer, size_t bytes, uint32_t seed) {
    for (size_t index = 0; index < bytes; index++) ((uint8_t *)pointer)[index] = pattern(index, seed);
    atomic_thread_fence(memory_order_seq_cst);
}
static BOOL verify(const void *pointer, size_t bytes, uint32_t seed) {
    atomic_thread_fence(memory_order_seq_cst);
    for (size_t index = 0; index < bytes; index++) if (((const uint8_t *)pointer)[index] != pattern(index, seed)) return NO;
    return YES;
}
static NSString *digest(const void *pointer, size_t bytes) {
    unsigned char hash[CC_SHA256_DIGEST_LENGTH]; CC_SHA256(pointer, (CC_LONG)bytes, hash);
    NSMutableString *value = [NSMutableString string];
    for (unsigned index = 0; index < sizeof(hash); index++) [value appendFormat:@"%02x", hash[index]];
    return value;
}
static NSDictionary *bufferProperties(VkPhysicalDevice physical, VkExternalMemoryHandleTypeFlagBits handle) {
    VkPhysicalDeviceExternalBufferInfo info = { .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_BUFFER_INFO,
        .usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT, .handleType = handle };
    VkExternalBufferProperties properties = { .sType = VK_STRUCTURE_TYPE_EXTERNAL_BUFFER_PROPERTIES };
    vkGetPhysicalDeviceExternalBufferProperties(physical, &info, &properties);
    VkExternalMemoryProperties value = properties.externalMemoryProperties;
    return @{@"handle": @(handle), @"features": @(value.externalMemoryFeatures),
             @"compatible": @(value.compatibleHandleTypes), @"export_from_imported": @(value.exportFromImportedHandleTypes)};
}
static NSDictionary *syncProperties(VkPhysicalDevice physical, BOOL semaphore, uint32_t handle) {
    if (semaphore) {
        VkPhysicalDeviceExternalSemaphoreInfo info = { .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_SEMAPHORE_INFO, .handleType = handle };
        VkExternalSemaphoreProperties value = { .sType = VK_STRUCTURE_TYPE_EXTERNAL_SEMAPHORE_PROPERTIES };
        vkGetPhysicalDeviceExternalSemaphoreProperties(physical, &info, &value);
        return @{@"features": @(value.externalSemaphoreFeatures), @"compatible": @(value.compatibleHandleTypes),
                 @"export_from_imported": @(value.exportFromImportedHandleTypes)};
    }
    VkPhysicalDeviceExternalFenceInfo info = { .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_FENCE_INFO, .handleType = handle };
    VkExternalFenceProperties value = { .sType = VK_STRUCTURE_TYPE_EXTERNAL_FENCE_PROPERTIES };
    vkGetPhysicalDeviceExternalFenceProperties(physical, &info, &value);
    return @{@"features": @(value.externalFenceFeatures), @"compatible": @(value.compatibleHandleTypes),
             @"export_from_imported": @(value.exportFromImportedHandleTypes)};
}
static NSDictionary *metalBuffer(VkDevice device, VkDeviceMemory memory, PFN_vkExportMetalObjectsEXT exportObjects, uint32_t seed) {
    if (!exportObjects) return @{@"status": @"not enabled"};
    VkExportMetalBufferInfoEXT buffer = { .sType = VK_STRUCTURE_TYPE_EXPORT_METAL_BUFFER_INFO_EXT, .memory = memory };
    VkExportMetalObjectsInfoEXT objects = { .sType = VK_STRUCTURE_TYPE_EXPORT_METAL_OBJECTS_INFO_EXT, .pNext = &buffer };
    exportObjects(device, &objects);
    id<MTLBuffer> native = buffer.mtlBuffer;
    BOOL readable = native && native.contents && native.length >= BufferBytes;
    BOOL match = readable && verify(native.contents, BufferBytes, seed);
    return @{@"status": native ? @"exported" : @"no underlying MTLBuffer", @"length": @(native ? native.length : 0),
             @"storage_mode": @(native ? native.storageMode : NSUIntegerMax), @"every_byte_equal": @(match),
             @"contents_mod_host_page": @(readable ? (uintptr_t)native.contents % (uintptr_t)getpagesize() : UINT64_MAX)};
}
static NSDictionary *ordinaryMemory(VkDevice device, uint32_t type, VkMemoryPropertyFlags flags, PFN_vkExportMetalObjectsEXT exportObjects) {
    VkBuffer buffer = VK_NULL_HANDLE; VkDeviceMemory memory = VK_NULL_HANDLE;
    void *mapped = NULL; BOOL isMapped = NO, pass = NO;
    NSMutableDictionary *record = [@{@"type": @(type), @"flags": @(flags), @"cpu_only": @YES} mutableCopy];
    VkBufferCreateInfo create = { .sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = BufferBytes,
        .usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT, .sharingMode = VK_SHARING_MODE_EXCLUSIVE };
    VkResult result = vkCreateBuffer(device, &create, NULL, &buffer);
    record[@"create_result"] = @(result); if (result != VK_SUCCESS) goto cleanup;
    liveBuffers++;
    VkMemoryRequirements requirements; vkGetBufferMemoryRequirements(device, buffer, &requirements);
    record[@"requirement_bytes"] = @(requirements.size); record[@"requirement_alignment"] = @(requirements.alignment);
    if (!(requirements.memoryTypeBits & (1u << type)) || requirements.size > MaximumAllocation) {
        record[@"status"] = @"incompatible memory type or bounded allocation cap"; goto cleanup;
    }
    VkExportMetalObjectCreateInfoEXT metal = { .sType = VK_STRUCTURE_TYPE_EXPORT_METAL_OBJECT_CREATE_INFO_EXT,
        .exportObjectType = VK_EXPORT_METAL_OBJECT_TYPE_METAL_BUFFER_BIT_EXT };
    VkMemoryAllocateInfo allocation = { .sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .pNext = exportObjects ? &metal : NULL,
        .allocationSize = requirements.size, .memoryTypeIndex = type };
    result = vkAllocateMemory(device, &allocation, NULL, &memory);
    record[@"allocate_result"] = @(result); if (result != VK_SUCCESS) goto cleanup;
    liveMemory++;
    result = vkBindBufferMemory(device, buffer, memory, 0);
    record[@"bind_result"] = @(result); if (result != VK_SUCCESS) goto cleanup;
    for (unsigned round = 0; round < 2; round++) {
        result = vkMapMemory(device, memory, 0, VK_WHOLE_SIZE, 0, &mapped);
        record[@"map_result"] = @(result); if (result != VK_SUCCESS || !mapped) goto cleanup;
        isMapped = YES; liveMappings++;
        VkMappedMemoryRange range = { .sType = VK_STRUCTURE_TYPE_MAPPED_MEMORY_RANGE, .memory = memory, .size = VK_WHOLE_SIZE };
        if (round == 1) {
            result = vkInvalidateMappedMemoryRanges(device, 1, &range);
            if (result != VK_SUCCESS || !verify(mapped, BufferBytes, 100 + type)) goto cleanup;
        }
        fill(mapped, BufferBytes, (round ? 200 : 100) + type);
        result = vkFlushMappedMemoryRanges(device, 1, &range);
        if (result != VK_SUCCESS || !verify(mapped, BufferBytes, (round ? 200 : 100) + type)) goto cleanup;
        if (round == 1) {
            record[@"sha256"] = digest(mapped, BufferBytes);
            record[@"mapped_mod_host_page"] = @((uintptr_t)mapped % (uintptr_t)getpagesize());
            record[@"metal_buffer"] = metalBuffer(device, memory, exportObjects, 200 + type);
        }
        vkUnmapMemory(device, memory); liveMappings--; isMapped = NO; mapped = NULL;
    }
    pass = YES;
cleanup:
    if (isMapped) { vkUnmapMemory(device, memory); liveMappings--; }
    if (buffer) { vkDestroyBuffer(device, buffer, NULL); liveBuffers--; }
    if (memory) { vkFreeMemory(device, memory, NULL); liveMemory--; }
    record[@"pass"] = @(pass); record[@"bytes_checked_each_round"] = @(BufferBytes);
    return record;
}
static NSDictionary *hostImport(VkPhysicalDevice physical, VkDevice device, VkPhysicalDeviceMemoryProperties properties,
                               PFN_vkGetMemoryHostPointerPropertiesEXT getHost, PFN_vkExportMetalObjectsEXT exportObjects,
                               uint32_t family) {
    (void)family;
    if (!getHost) return @{@"status": @"not advertised/enabled"};
    VkPhysicalDeviceExternalMemoryHostPropertiesEXT host = { .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_MEMORY_HOST_PROPERTIES_EXT };
    VkPhysicalDeviceProperties2 physicalProperties = { .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2, .pNext = &host };
    vkGetPhysicalDeviceProperties2(physical, &physicalProperties);
    VkDeviceSize alignment = MAX((VkDeviceSize)getpagesize(), host.minImportedHostPointerAlignment);
    NSMutableDictionary *record = [@{@"alignment": @(alignment), @"minimum_import_alignment": @(host.minImportedHostPointerAlignment), @"cpu_only": @YES} mutableCopy];
    if (!alignment || alignment > MaximumAllocation || (alignment & (alignment - 1))) { record[@"status"] = @"bounded/invalid alignment"; return record; }
    NSDictionary *support = bufferProperties(physical, VK_EXTERNAL_MEMORY_HANDLE_TYPE_HOST_ALLOCATION_BIT_EXT);
    record[@"external_buffer_properties"] = support;
    if (!([support[@"features"] unsignedIntValue] & VK_EXTERNAL_MEMORY_FEATURE_IMPORTABLE_BIT)) { record[@"status"] = @"host allocation not importable"; return record; }
    VkBuffer buffer = VK_NULL_HANDLE; VkDeviceMemory memory = VK_NULL_HANDLE;
    void *source = NULL, *mapped = NULL; BOOL isMapped = NO, pass = NO;
    VkExternalMemoryBufferCreateInfo external = { .sType = VK_STRUCTURE_TYPE_EXTERNAL_MEMORY_BUFFER_CREATE_INFO, .handleTypes = VK_EXTERNAL_MEMORY_HANDLE_TYPE_HOST_ALLOCATION_BIT_EXT };
    VkBufferCreateInfo create = { .sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .pNext = &external, .size = BufferBytes,
        .usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT, .sharingMode = VK_SHARING_MODE_EXCLUSIVE };
    VkResult result = vkCreateBuffer(device, &create, NULL, &buffer);
    record[@"create_result"] = @(result); if (result != VK_SUCCESS) goto cleanup;
    liveBuffers++;
    VkMemoryRequirements requirements; vkGetBufferMemoryRequirements(device, buffer, &requirements);
    if (requirements.size > MaximumAllocation - alignment + 1) goto cleanup;
    VkDeviceSize bytes = (requirements.size + alignment - 1) & ~(alignment - 1);
    record[@"allocation_bytes"] = @(bytes);
    if (posix_memalign(&source, (size_t)alignment, (size_t)bytes)) goto cleanup;
    liveHostAllocations++;
    memset(source, 0, (size_t)bytes); fill(source, BufferBytes, 77);
    VkMemoryHostPointerPropertiesEXT hostPointer = { .sType = VK_STRUCTURE_TYPE_MEMORY_HOST_POINTER_PROPERTIES_EXT };
    result = getHost(device, VK_EXTERNAL_MEMORY_HANDLE_TYPE_HOST_ALLOCATION_BIT_EXT, source, &hostPointer);
    record[@"host_pointer_result"] = @(result); if (result != VK_SUCCESS) goto cleanup;
    uint32_t selected = UINT32_MAX;
    for (uint32_t index = 0; index < properties.memoryTypeCount; index++) {
        VkMemoryPropertyFlags required = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
        if ((hostPointer.memoryTypeBits & requirements.memoryTypeBits & (1u << index)) && (properties.memoryTypes[index].propertyFlags & required) == required) { selected = index; break; }
    }
    if (selected == UINT32_MAX) { record[@"status"] = @"no compatible coherent host type"; goto cleanup; }
    record[@"type"] = @(selected);
    VkExportMetalObjectCreateInfoEXT metal = { .sType = VK_STRUCTURE_TYPE_EXPORT_METAL_OBJECT_CREATE_INFO_EXT, .exportObjectType = VK_EXPORT_METAL_OBJECT_TYPE_METAL_BUFFER_BIT_EXT };
    VkImportMemoryHostPointerInfoEXT import = { .sType = VK_STRUCTURE_TYPE_IMPORT_MEMORY_HOST_POINTER_INFO_EXT,
        .pNext = exportObjects ? &metal : NULL, .handleType = VK_EXTERNAL_MEMORY_HANDLE_TYPE_HOST_ALLOCATION_BIT_EXT, .pHostPointer = source };
    VkMemoryAllocateInfo allocation = { .sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .pNext = &import, .allocationSize = bytes, .memoryTypeIndex = selected };
    result = vkAllocateMemory(device, &allocation, NULL, &memory);
    record[@"allocate_result"] = @(result); if (result != VK_SUCCESS) goto cleanup;
    liveMemory++;
    result = vkBindBufferMemory(device, buffer, memory, 0);
    record[@"bind_result"] = @(result); if (result != VK_SUCCESS) goto cleanup;
    result = vkMapMemory(device, memory, 0, VK_WHOLE_SIZE, 0, &mapped);
    record[@"map_result"] = @(result); if (result != VK_SUCCESS || !mapped) goto cleanup;
    isMapped = YES; liveMappings++;
    if (!verify(mapped, BufferBytes, 77)) goto cleanup;
    fill(mapped, BufferBytes, 78);
    if (!verify(source, BufferBytes, 78)) goto cleanup;
    record[@"same_virtual_address"] = @(source == mapped);
    record[@"mapped_mod_host_page"] = @((uintptr_t)mapped % (uintptr_t)getpagesize());
    record[@"sha256"] = digest(source, BufferBytes);
    record[@"metal_buffer"] = metalBuffer(device, memory, exportObjects, 78);
#if G2_KK_ALIAS
    record[@"cpu_only"] = @NO;
    sharedAliasPassed = gpuSharedAlias(device, family, buffer, source, mapped, bytes);
    record[@"gpu_shared_alias"] = @(sharedAliasPassed);
    if (!sharedAliasPassed) goto cleanup;
#endif
    pass = YES;
cleanup:
    if (isMapped) { vkUnmapMemory(device, memory); liveMappings--; }
    if (buffer) { vkDestroyBuffer(device, buffer, NULL); liveBuffers--; }
    if (memory) { vkFreeMemory(device, memory, NULL); liveMemory--; }
    // The imported allocation outlives every Vulkan and borrowed Metal reference.
    if (source) { free(source); liveHostAllocations--; }
    record[@"pass"] = @(pass); return record;
}
static NSDictionary *metalSemaphore(VkDevice device, PFN_vkExportMetalObjectsEXT exportObjects, BOOL timeline) {
    if (!exportObjects) return @{@"status": @"not enabled"};
    VkExportMetalObjectCreateInfoEXT metal = { .sType = VK_STRUCTURE_TYPE_EXPORT_METAL_OBJECT_CREATE_INFO_EXT,
        .exportObjectType = VK_EXPORT_METAL_OBJECT_TYPE_METAL_SHARED_EVENT_BIT_EXT };
    VkSemaphoreTypeCreateInfo type = { .sType = VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO, .pNext = &metal,
        .semaphoreType = VK_SEMAPHORE_TYPE_TIMELINE, .initialValue = 7 };
    VkSemaphoreCreateInfo create = { .sType = VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, .pNext = timeline ? (const void *)&type : &metal };
    VkSemaphore semaphore; VkResult result = vkCreateSemaphore(device, &create, NULL, &semaphore);
    if (result != VK_SUCCESS) return @{@"create_result": @(result)};
    liveSemaphores++;
    VkExportMetalSharedEventInfoEXT native = { .sType = VK_STRUCTURE_TYPE_EXPORT_METAL_SHARED_EVENT_INFO_EXT, .semaphore = semaphore };
    VkExportMetalObjectsInfoEXT info = { .sType = VK_STRUCTURE_TYPE_EXPORT_METAL_OBJECTS_INFO_EXT, .pNext = &native };
    exportObjects(device, &info);
    BOOL present = native.mtlSharedEvent != nil;
    uint64_t initial = present ? native.mtlSharedEvent.signaledValue : 0;
    NSMutableDictionary *record = [@{@"create_result": @(result), @"timeline": @(timeline), @"exported_shared_event": @(present),
        @"initial_value": @(initial), @"fd_export": @NO, @"signal_wait_tested": @(timeline)} mutableCopy];
    if (timeline) {
        VkSemaphoreSignalInfo signal = { .sType = VK_STRUCTURE_TYPE_SEMAPHORE_SIGNAL_INFO, .semaphore = semaphore, .value = 8 };
        uint64_t target = 8, counter = 0;
        VkSemaphoreWaitInfo wait = { .sType = VK_STRUCTURE_TYPE_SEMAPHORE_WAIT_INFO, .semaphoreCount = 1, .pSemaphores = &semaphore, .pValues = &target };
        record[@"host_signal_result"] = @(vkSignalSemaphore(device, &signal));
        record[@"host_wait_result"] = @(vkWaitSemaphores(device, &wait, 50000000));
        record[@"counter_result"] = @(vkGetSemaphoreCounterValue(device, semaphore, &counter));
        record[@"counter"] = @(counter);
        record[@"metal_value_after_host_signal"] = @(present ? native.mtlSharedEvent.signaledValue : 0);
    }
    vkDestroySemaphore(device, semaphore, NULL); liveSemaphores--;
    return record;
}
int main(void) { @autoreleasepool {
    if (!runtimeIdentity()) return 1;
    uint32_t instanceVersion = VK_API_VERSION_1_0;
    VkResult result = vkEnumerateInstanceVersion(&instanceVersion);
    if (result != VK_SUCCESS || instanceVersion < VK_API_VERSION_1_1) { emit(@"provider_error", @{@"stage": @"instance version", @"result": @(result)}); return 1; }
    uint32_t count = 0; result = vkEnumerateInstanceExtensionProperties(NULL, &count, NULL);
    if (result != VK_SUCCESS || count > 1024) return 1;
    VkExtensionProperties *instanceExtensions = calloc(MAX(count, 1u), sizeof(*instanceExtensions));
    if (!instanceExtensions) return 1;
    result = vkEnumerateInstanceExtensionProperties(NULL, &count, instanceExtensions);
    if (result != VK_SUCCESS) { free(instanceExtensions); return 1; }
    uint32_t api = MIN(instanceVersion, VK_API_VERSION_1_4);
#if G2_KK_ALIAS
    NSString *link = @"libvulkan.1.dylib";
    const BOOL gpuDispatch = YES;
#else
    NSString *link = @"libMoltenVK.dylib";
    const BOOL gpuDispatch = NO;
#endif
    emit(@"provider_instance", @{@"api": version(instanceVersion), @"requested_api": version(api), @"header_api": version(VK_HEADER_VERSION_COMPLETE),
         @"host_page": @(getpagesize()), @"extensions": names(instanceExtensions, count), @"direct_link": link, @"gpu_dispatch": @(gpuDispatch)});
    const char *enabledInstance[1]; uint32_t instanceCount = 0;
    if (has(instanceExtensions, count, VK_KHR_PORTABILITY_ENUMERATION_EXTENSION_NAME)) enabledInstance[instanceCount++] = VK_KHR_PORTABILITY_ENUMERATION_EXTENSION_NAME;
    free(instanceExtensions);
    VkApplicationInfo app = { .sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .pApplicationName = "Cocoa-Way G2 provider prerequisite", .apiVersion = api };
    VkInstanceCreateInfo create = { .sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app,
        .flags = instanceCount ? VK_INSTANCE_CREATE_ENUMERATE_PORTABILITY_BIT_KHR : 0, .enabledExtensionCount = instanceCount, .ppEnabledExtensionNames = enabledInstance };
    VkInstance instance; result = vkCreateInstance(&create, NULL, &instance);
    if (result != VK_SUCCESS) { emit(@"provider_error", @{@"stage": @"instance", @"result": @(result)}); return 1; }
    VkPhysicalDevice devices[8]; count = 8;
    result = vkEnumeratePhysicalDevices(instance, &count, devices);
    if (result != VK_SUCCESS || !count || count > 8) { vkDestroyInstance(instance, NULL); return 1; }
    unsigned totalPasses = 0;
    for (uint32_t deviceIndex = 0; deviceIndex < count; deviceIndex++) {
        VkPhysicalDevice physical = devices[deviceIndex]; VkPhysicalDeviceProperties properties;
        vkGetPhysicalDeviceProperties(physical, &properties);
        uint32_t extensionCount = 0; result = vkEnumerateDeviceExtensionProperties(physical, NULL, &extensionCount, NULL);
        if (result != VK_SUCCESS || extensionCount > 2048) continue;
        VkExtensionProperties *extensions = calloc(MAX(extensionCount, 1u), sizeof(*extensions));
        if (!extensions) continue;
        result = vkEnumerateDeviceExtensionProperties(physical, NULL, &extensionCount, extensions);
        if (result != VK_SUCCESS) { free(extensions); continue; }
        VkPhysicalDeviceDriverProperties driver = { .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES };
        VkPhysicalDeviceProperties2 details = { .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2 };
        if (properties.apiVersion >= VK_API_VERSION_1_2 || has(extensions, extensionCount, "VK_KHR_driver_properties")) details.pNext = &driver;
        vkGetPhysicalDeviceProperties2(physical, &details);
#if G2_KK_ALIAS
        if (count != 1 || driver.driverID != VK_DRIVER_ID_MESA_KOSMICKRISP || properties.vendorID != 0x106b ||
            properties.deviceType != VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU) { free(extensions); continue; }
        for (int linear = 0; linear <= 1; ++linear) {
            VkPhysicalDeviceExternalImageFormatInfo host = {
                .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_EXTERNAL_IMAGE_FORMAT_INFO,
                .handleType = VK_EXTERNAL_MEMORY_HANDLE_TYPE_HOST_ALLOCATION_BIT_EXT };
            VkPhysicalDeviceImageFormatInfo2 format = {
                .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_IMAGE_FORMAT_INFO_2, .pNext = &host,
                .format = VK_FORMAT_R8G8B8A8_UNORM, .type = VK_IMAGE_TYPE_2D,
                .tiling = linear ? VK_IMAGE_TILING_LINEAR : VK_IMAGE_TILING_OPTIMAL,
                .usage = linear ? VK_IMAGE_USAGE_SAMPLED_BIT :
                    (VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT) };
            VkExternalImageFormatProperties external = { .sType = VK_STRUCTURE_TYPE_EXTERNAL_IMAGE_FORMAT_PROPERTIES };
            VkImageFormatProperties2 caps = { .sType = VK_STRUCTURE_TYPE_IMAGE_FORMAT_PROPERTIES_2, .pNext = &external };
            VkResult query = vkGetPhysicalDeviceImageFormatProperties2(physical, &format, &caps);
            emit(@"provider_host_image", @{@"linear": @(linear), @"result": @(query),
                @"features": @(external.externalMemoryProperties.externalMemoryFeatures)});
        }
#endif
        VkPhysicalDeviceMemoryProperties memoryProperties; vkGetPhysicalDeviceMemoryProperties(physical, &memoryProperties);
        NSMutableArray *types = [NSMutableArray array], *heaps = [NSMutableArray array];
        for (uint32_t index = 0; index < memoryProperties.memoryTypeCount; index++) [types addObject:@{@"index": @(index), @"flags": @(memoryProperties.memoryTypes[index].propertyFlags), @"heap": @(memoryProperties.memoryTypes[index].heapIndex)}];
        for (uint32_t index = 0; index < memoryProperties.memoryHeapCount; index++) [heaps addObject:@{@"index": @(index), @"bytes": @(memoryProperties.memoryHeaps[index].size), @"flags": @(memoryProperties.memoryHeaps[index].flags)}];
        emit(@"provider_device", @{@"index": @(deviceIndex), @"device_name": text(properties.deviceName), @"device_type": @(properties.deviceType),
            @"api": version(properties.apiVersion), @"driver_id": @(driver.driverID), @"driver_name": text(driver.driverName), @"driver_info": text(driver.driverInfo),
            @"driver_version_raw": @(properties.driverVersion), @"vendor_id": @(properties.vendorID), @"device_id": @(properties.deviceID),
            @"memory_map_alignment": @(properties.limits.minMemoryMapAlignment), @"noncoherent_atom": @(properties.limits.nonCoherentAtomSize),
            @"extensions": names(extensions, extensionCount), @"memory_types": types, @"memory_heaps": heaps});
        NSDictionary *matrix = @{@"device": @(deviceIndex),
            @"external_memory_fd": @(has(extensions, extensionCount, "VK_KHR_external_memory_fd")),
            @"dma_buf": @(has(extensions, extensionCount, "VK_EXT_external_memory_dma_buf")),
            @"external_fence_fd": @(has(extensions, extensionCount, "VK_KHR_external_fence_fd")),
            @"external_semaphore_fd": @(has(extensions, extensionCount, "VK_KHR_external_semaphore_fd")),
            @"external_memory_host": @(has(extensions, extensionCount, VK_EXT_EXTERNAL_MEMORY_HOST_EXTENSION_NAME)),
            @"metal_objects": @(has(extensions, extensionCount, VK_EXT_METAL_OBJECTS_EXTENSION_NAME)),
            @"external_memory_metal": @(has(extensions, extensionCount, VK_EXT_EXTERNAL_MEMORY_METAL_EXTENSION_NAME)),
            @"opaque_fd_buffer": bufferProperties(physical, VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT),
            @"dma_buf_buffer": bufferProperties(physical, VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT),
            @"opaque_fd_fence": syncProperties(physical, NO, VK_EXTERNAL_FENCE_HANDLE_TYPE_OPAQUE_FD_BIT),
            @"sync_fd_fence": syncProperties(physical, NO, VK_EXTERNAL_FENCE_HANDLE_TYPE_SYNC_FD_BIT),
            @"opaque_fd_semaphore": syncProperties(physical, YES, VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_OPAQUE_FD_BIT),
            @"sync_fd_semaphore": syncProperties(physical, YES, VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT)};
        emit(@"provider_matrix", matrix);
        if (has(extensions, extensionCount, VK_EXT_EXTERNAL_MEMORY_METAL_EXTENSION_NAME))
            emit(@"provider_metal_external_buffer_properties", bufferProperties(physical, VK_EXTERNAL_MEMORY_HANDLE_TYPE_MTLBUFFER_BIT_EXT));
        uint32_t queueCount = 0; vkGetPhysicalDeviceQueueFamilyProperties(physical, &queueCount, NULL);
        if (!queueCount || queueCount > 64) { free(extensions); continue; }
        VkQueueFamilyProperties queues[64]; vkGetPhysicalDeviceQueueFamilyProperties(physical, &queueCount, queues);
        uint32_t family = 0; while (family < queueCount && !queues[family].queueCount) family++;
        if (family == queueCount) { free(extensions); continue; }
        const char *enable[4]; uint32_t enableCount = 0;
        if (has(extensions, extensionCount, "VK_KHR_portability_subset")) enable[enableCount++] = "VK_KHR_portability_subset";
        BOOL metalEnabled = has(extensions, extensionCount, VK_EXT_METAL_OBJECTS_EXTENSION_NAME);
        BOOL hostEnabled = has(extensions, extensionCount, VK_EXT_EXTERNAL_MEMORY_HOST_EXTENSION_NAME);
        if (metalEnabled) enable[enableCount++] = VK_EXT_METAL_OBJECTS_EXTENSION_NAME;
        if (hostEnabled) enable[enableCount++] = VK_EXT_EXTERNAL_MEMORY_HOST_EXTENSION_NAME;
        free(extensions);
        VkPhysicalDeviceTimelineSemaphoreFeatures timeline = { .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_TIMELINE_SEMAPHORE_FEATURES };
        VkPhysicalDeviceFeatures2 features = { .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, .pNext = &timeline };
        BOOL timelineCore = MIN(api, properties.apiVersion) >= VK_API_VERSION_1_2;
        if (timelineCore) vkGetPhysicalDeviceFeatures2(physical, &features);
        float priority = 0;
        VkDeviceQueueCreateInfo queueInfo = { .sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueFamilyIndex = family, .queueCount = 1, .pQueuePriorities = &priority };
        VkDeviceCreateInfo deviceCreate = { .sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = timelineCore ? &timeline : NULL, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queueInfo,
            .enabledExtensionCount = enableCount, .ppEnabledExtensionNames = enable };
        VkDevice device; result = vkCreateDevice(physical, &deviceCreate, NULL, &device);
        if (result != VK_SUCCESS) { emit(@"provider_device_error", @{@"result": @(result)}); continue; }
        PFN_vkExportMetalObjectsEXT exportObjects = metalEnabled ? (PFN_vkExportMetalObjectsEXT)vkGetDeviceProcAddr(device, "vkExportMetalObjectsEXT") : NULL;
        PFN_vkGetMemoryHostPointerPropertiesEXT getHost = hostEnabled ? (PFN_vkGetMemoryHostPointerPropertiesEXT)vkGetDeviceProcAddr(device, "vkGetMemoryHostPointerPropertiesEXT") : NULL;
        for (uint32_t type = 0; type < memoryProperties.memoryTypeCount; type++) {
            VkMemoryPropertyFlags flags = memoryProperties.memoryTypes[type].propertyFlags;
            if (!(flags & VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT)) continue;
            NSDictionary *trial = ordinaryMemory(device, type, flags, exportObjects);
            NSMutableDictionary *row = [trial mutableCopy]; row[@"device"] = @(deviceIndex);
            if ([trial[@"pass"] boolValue]) totalPasses++;
            emit(@"provider_host_visible_memory", row);
        }
        emit(@"provider_host_pointer_import", hostImport(physical, device, memoryProperties, getHost, exportObjects, family));
        emit(@"provider_metal_shared_event", metalSemaphore(device, exportObjects, NO));
        if (timeline.timelineSemaphore) emit(@"provider_metal_shared_event", metalSemaphore(device, exportObjects, YES));
        vkDestroyDevice(device, NULL);
    }
    vkDestroyInstance(instance, NULL);
    NSDictionary *live = @{@"buffers": @(liveBuffers), @"memory": @(liveMemory), @"mappings": @(liveMappings),
        @"semaphores": @(liveSemaphores), @"host_allocations": @(liveHostAllocations)};
    emit(@"provider_probe_complete", @{@"physical_devices": @(count), @"successful_host_visible_types": @(totalPasses),
        @"gpu_dispatch": @(gpuDispatch), @"vm_boot": @NO, @"g2_gate": @"NOT_GO_PARTIAL", @"g3_enabled": @NO,
        @"tracked_live_resources": live, @"device_and_instance_destroyed": @YES});
#if G2_KK_ALIAS
    if (!sharedAliasPassed) return 1;
#endif
    return totalPasses && !(liveBuffers || liveMemory || liveMappings || liveSemaphores || liveHostAllocations) ? 0 : 1;
} }
