#define _POSIX_C_SOURCE 200809L
#include <vulkan/vulkan.h>
#include <errno.h>
#ifdef __linux__
#include "venus-present.h"
#include <sys/random.h>
#endif
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>

#ifndef G2_BENCH
#define G2_BENCH 0
#endif
#ifndef G2_FULL_HD
#define G2_FULL_HD 0
#endif
enum { WIDTH = G2_BENCH ? (G2_FULL_HD ? 1920 : 1280) : 32, HEIGHT = G2_BENCH ? (G2_FULL_HD ? 1080 : 720) : 32,
       FRAMES = 8, BYTES = WIDTH * HEIGHT * 4, MAX_SHARED = (G2_BENCH ? (G2_FULL_HD ? 8 : 4) : 1) * 1024 * 1024,
       MAX_TILED = G2_BENCH && G2_FULL_HD ? 9 * 1024 * 1024 : MAX_SHARED,
       PRESENT_FRAMES = G2_BENCH ? 600 : 1200 };
#define COLOR_FORMAT VK_FORMAT_R8G8B8A8_UNORM

static uint64_t monotonic_ns(void)
{
    struct timespec now;
    if (clock_gettime(CLOCK_MONOTONIC, &now)) return 0;
    return (uint64_t)now.tv_sec * UINT64_C(1000000000) + now.tv_nsec;
}

static int corners_match(const uint8_t *pixels, unsigned frame)
{
    for (unsigned i = 0; i < 4; ++i) {
        const unsigned x = (i & 1) ? WIDTH - 1 : 0, y = (i & 2) ? HEIGHT - 1 : 0;
        const uint8_t *p = pixels + (y * WIDTH + x) * 4;
        int red = ((x == 0) != (y == 0)) != (frame & 1u);
        if (p[0] != (red ? 255 : 0) || p[1] != (red ? 0 : 255) || p[2] || p[3] != 255) return 0;
    }
    return 1;
}

#define CHECK(call) do { \
    VkResult result_ = (call); \
    if (result_ != VK_SUCCESS) { \
        fprintf(stderr, "G2_GRAPHICS_FAIL %s result=%d\n", #call, result_); \
        goto done; \
    } \
} while (0)

static VkShaderModule shader(VkDevice device, const char *path)
{
    uint32_t code[2048];
    FILE *file = fopen(path, "rb");
    if (!file) return VK_NULL_HANDLE;
    size_t bytes = fread(code, 1, sizeof(code), file);
    int valid = bytes >= 20 && bytes % 4 == 0 && feof(file) && !ferror(file) && code[0] == 0x07230203u;
    fclose(file);
    if (!valid) return VK_NULL_HANDLE;
    const VkShaderModuleCreateInfo info = {
        .sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = bytes, .pCode = code,
    };
    VkShaderModule module = VK_NULL_HANDLE;
    return vkCreateShaderModule(device, &info, NULL, &module) == VK_SUCCESS ? module : VK_NULL_HANDLE;
}

static uint32_t memory_type(VkPhysicalDevice device, VkMemoryRequirements req, VkMemoryPropertyFlags flags, uint32_t cap)
{
    VkPhysicalDeviceMemoryProperties properties;
    vkGetPhysicalDeviceMemoryProperties(device, &properties);
    if (req.size > cap) {
        fprintf(stderr, "G2_GRAPHICS_FAIL allocation bytes=%llu alignment=%llu flags=%u cap=%u\n",
                (unsigned long long)req.size, (unsigned long long)req.alignment, flags, cap);
        return UINT32_MAX;
    }
    for (uint32_t i = 0; i < properties.memoryTypeCount; ++i) {
        if ((req.memoryTypeBits & (1u << i)) &&
                (properties.memoryTypes[i].propertyFlags & flags) == flags) return i;
    }
    fprintf(stderr, "G2_GRAPHICS_FAIL memory type bits=%u flags=%u\n", req.memoryTypeBits, flags);
    return UINT32_MAX;
}

static int write_verified(const uint8_t *pixels, FILE *output, uint32_t frame)
{
    for (uint32_t y = 0; y < HEIGHT; ++y) {
        for (uint32_t x = 0; x < WIDTH; ++x) {
            int red = ((x < WIDTH / 2) != (y < HEIGHT / 2)) != (frame & 1u);
            const uint8_t *p = pixels + (y * WIDTH + x) * 4;
            if (p[0] != (red ? 255 : 0) || p[1] != (red ? 0 : 255) || p[2] != 0 || p[3] != 255) {
                fprintf(stderr, "G2_GRAPHICS_FAIL frame=%u pixel=%u,%u actual=%u,%u,%u,%u\n",
                        frame, x, y, (unsigned)p[0], (unsigned)p[1], (unsigned)p[2], (unsigned)p[3]);
                return 0;
            }
        }
    }
    return fwrite(pixels, 1, BYTES, output) == BYTES;
}

int main(int argc, char **argv)
{
    if (argc != 4) return 64;
    const int latency = G2_BENCH && strcmp(argv[3], "--latency") == 0;
#ifdef __APPLE__
    const int kk = strcmp(argv[3], "--native-kk") == 0;
    if (!G2_BENCH || (!kk && strcmp(argv[3], "--native"))) return 64;
    const int present = 0;
    const uint32_t required_driver = kk ? VK_DRIVER_ID_MESA_KOSMICKRISP : VK_DRIVER_ID_MOLTENVK;
#else
    const int present = latency || strcmp(argv[3], "--present") == 0;
    if (G2_BENCH && !present && strcmp(argv[3], "--offscreen")) return 64;
    const uint32_t required_driver = VK_DRIVER_ID_MESA_VENUS;
#endif
    const VkDeviceSize buffer_size = BYTES + (present || G2_BENCH ? sizeof(uint64_t) : 0);
    setvbuf(stdout, NULL, _IONBF, 0);
    VkInstance instance = VK_NULL_HANDLE;
    VkDevice device = VK_NULL_HANDLE;
    VkImage image = VK_NULL_HANDLE;
    VkImageView view = VK_NULL_HANDLE;
    VkBuffer buffer = VK_NULL_HANDLE;
    VkDeviceMemory image_memory = VK_NULL_HANDLE, host_memory = VK_NULL_HANDLE;
    VkRenderPass pass = VK_NULL_HANDLE;
    VkFramebuffer framebuffer = VK_NULL_HANDLE;
    VkShaderModule vertex = VK_NULL_HANDLE, fragment = VK_NULL_HANDLE;
    VkPipelineLayout layout = VK_NULL_HANDLE;
    VkPipeline pipeline = VK_NULL_HANDLE;
    VkCommandPool pool = VK_NULL_HANDLE;
    VkFence fence = VK_NULL_HANDLE;
    void *mapping = NULL;
    FILE *output = NULL;
    int status = 1, pending = 0, channel = -1;
#ifdef __linux__
    uint64_t marker = 0;
#endif
    uint32_t clicks = 0, drags = 0, location = 0;
    const VkApplicationInfo app = {
        .sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .pApplicationName = "g2-venus-graphics",
        .apiVersion = VK_API_VERSION_1_2,
    };
    const VkInstanceCreateInfo create = {
        .sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app,
    };
    CHECK(vkCreateInstance(&create, NULL, &instance));
    uint32_t count = 0;
    CHECK(vkEnumeratePhysicalDevices(instance, &count, NULL));
    if (count != 1) goto done;
    VkPhysicalDevice gpu = VK_NULL_HANDLE;
    CHECK(vkEnumeratePhysicalDevices(instance, &count, &gpu));
    VkPhysicalDeviceDriverProperties driver = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_DRIVER_PROPERTIES};
    VkPhysicalDeviceProperties2 properties = {
        .sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2, .pNext = &driver,
    };
    vkGetPhysicalDeviceProperties2(gpu, &properties);
    printf("G2_GRAPHICS_DEVICE vendor=%u type=%u driver_id=%u name=%s\n",
        properties.properties.vendorID, properties.properties.deviceType, driver.driverID,
        properties.properties.deviceName);
    if (properties.properties.vendorID != 0x106b || driver.driverID != required_driver ||
            properties.properties.deviceType == VK_PHYSICAL_DEVICE_TYPE_CPU) goto done;

    VkQueueFamilyProperties families[32];
    vkGetPhysicalDeviceQueueFamilyProperties(gpu, &count, NULL);
    if (count == 0 || count > 32) goto done;
    vkGetPhysicalDeviceQueueFamilyProperties(gpu, &count, families);
    uint32_t family = 0;
    for (; family < count; ++family) {
        if (families[family].queueCount && (families[family].queueFlags & VK_QUEUE_GRAPHICS_BIT)) break;
    }
    if (family == count) goto done;
    const float priority = 1;
    const VkDeviceQueueCreateInfo queue_info = {
        .sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO,
        .queueFamilyIndex = family, .queueCount = 1, .pQueuePriorities = &priority,
    };
    const VkDeviceCreateInfo device_info = {
        .sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info,
#ifdef __APPLE__
        .enabledExtensionCount = kk ? 0 : 1,
        .ppEnabledExtensionNames = (const char *[]){"VK_KHR_portability_subset"},
#endif
    };
    CHECK(vkCreateDevice(gpu, &device_info, NULL, &device));
    VkQueue queue = VK_NULL_HANDLE;
    vkGetDeviceQueue(device, family, 0, &queue);
    const VkImageCreateInfo image_info = {
        .sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D,
        .format = COLOR_FORMAT, .extent = {WIDTH, HEIGHT, 1}, .mipLevels = 1, .arrayLayers = 1,
        .samples = VK_SAMPLE_COUNT_1_BIT, .tiling = VK_IMAGE_TILING_OPTIMAL,
        .usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT,
        .sharingMode = VK_SHARING_MODE_EXCLUSIVE,
    };
    VkImageFormatProperties format_properties;
    CHECK(vkGetPhysicalDeviceImageFormatProperties(gpu, image_info.format, image_info.imageType,
        image_info.tiling, image_info.usage, 0, &format_properties));
    if (format_properties.maxExtent.width < WIDTH || format_properties.maxExtent.height < HEIGHT) goto done;
    CHECK(vkCreateImage(device, &image_info, NULL, &image));
    VkMemoryRequirements requirements;
    vkGetImageMemoryRequirements(device, image, &requirements);
    VkMemoryAllocateInfo allocation = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
        .allocationSize = requirements.size,
        .memoryTypeIndex = memory_type(gpu, requirements, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT, MAX_TILED)};
    if (allocation.memoryTypeIndex == UINT32_MAX) goto done;
    CHECK(vkAllocateMemory(device, &allocation, NULL, &image_memory));
    CHECK(vkBindImageMemory(device, image, image_memory, 0));
    const VkImageViewCreateInfo view_info = {
        .sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = image, .viewType = VK_IMAGE_VIEW_TYPE_2D,
        .format = COLOR_FORMAT, .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1},
    };
    CHECK(vkCreateImageView(device, &view_info, NULL, &view));
    const VkBufferCreateInfo buffer_info = {
        .sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = buffer_size,
        .usage = VK_BUFFER_USAGE_TRANSFER_DST_BIT, .sharingMode = VK_SHARING_MODE_EXCLUSIVE,
    };
    CHECK(vkCreateBuffer(device, &buffer_info, NULL, &buffer));
    vkGetBufferMemoryRequirements(device, buffer, &requirements);
    allocation.allocationSize = requirements.size;
    allocation.memoryTypeIndex = memory_type(gpu, requirements,
        VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT, MAX_SHARED);
    if (allocation.memoryTypeIndex == UINT32_MAX) goto done;
    CHECK(vkAllocateMemory(device, &allocation, NULL, &host_memory));
    CHECK(vkBindBufferMemory(device, buffer, host_memory, 0));
    printf("G2_GRAPHICS_RESOURCES image_and_readback_buffer=true\n");

    const VkAttachmentDescription attachment = {
        .format = COLOR_FORMAT, .samples = VK_SAMPLE_COUNT_1_BIT,
        .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE,
        .stencilLoadOp = VK_ATTACHMENT_LOAD_OP_DONT_CARE, .stencilStoreOp = VK_ATTACHMENT_STORE_OP_DONT_CARE,
        .initialLayout = VK_IMAGE_LAYOUT_UNDEFINED, .finalLayout = VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
    };
    const VkAttachmentReference ref = {0, VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL};
    const VkSubpassDescription subpass = {
        .pipelineBindPoint = VK_PIPELINE_BIND_POINT_GRAPHICS,
        .colorAttachmentCount = 1, .pColorAttachments = &ref,
    };
    const VkSubpassDependency transfer = {
        .srcSubpass = 0, .dstSubpass = VK_SUBPASS_EXTERNAL,
        .srcStageMask = VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, .dstStageMask = VK_PIPELINE_STAGE_TRANSFER_BIT,
        .srcAccessMask = VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT, .dstAccessMask = VK_ACCESS_TRANSFER_READ_BIT,
    };
    const VkRenderPassCreateInfo pass_info = {
        .sType = VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO, .attachmentCount = 1, .pAttachments = &attachment,
        .subpassCount = 1, .pSubpasses = &subpass, .dependencyCount = 1, .pDependencies = &transfer,
    };
    CHECK(vkCreateRenderPass(device, &pass_info, NULL, &pass));
    const VkFramebufferCreateInfo fb_info = {
        .sType = VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO, .renderPass = pass, .attachmentCount = 1,
        .pAttachments = &view, .width = WIDTH, .height = HEIGHT, .layers = 1,
    };
    CHECK(vkCreateFramebuffer(device, &fb_info, NULL, &framebuffer));
    vertex = shader(device, argv[1]);
    fragment = shader(device, argv[2]);
    if (!vertex || !fragment) goto done;
    const VkPipelineShaderStageCreateInfo stages[] = {
        {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_VERTEX_BIT, .module = vertex, .pName = "main"},
        {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_FRAGMENT_BIT, .module = fragment, .pName = "main"},
    };
    const VkPushConstantRange pattern = {.stageFlags = VK_SHADER_STAGE_FRAGMENT_BIT, .size = sizeof(uint32_t)};
    const VkPipelineLayoutCreateInfo layout_info = {
        .sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .pushConstantRangeCount = 1,
        .pPushConstantRanges = &pattern,
    };
    CHECK(vkCreatePipelineLayout(device, &layout_info, NULL, &layout));
    const VkPipelineVertexInputStateCreateInfo vertices = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO};
    const VkPipelineInputAssemblyStateCreateInfo assembly = {
        .sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, .topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST,
    };
    const VkViewport viewport = {0, 0, WIDTH, HEIGHT, 0, 1};
    const VkRect2D area = {{0, 0}, {WIDTH, HEIGHT}};
    const VkPipelineViewportStateCreateInfo viewport_info = {
        .sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO,
        .viewportCount = 1, .pViewports = &viewport, .scissorCount = 1, .pScissors = &area,
    };
    const VkPipelineRasterizationStateCreateInfo raster = {
        .sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, .polygonMode = VK_POLYGON_MODE_FILL, .lineWidth = 1,
    };
    const VkPipelineMultisampleStateCreateInfo samples = {
        .sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, .rasterizationSamples = VK_SAMPLE_COUNT_1_BIT,
    };
    const VkPipelineColorBlendAttachmentState components = {
        .colorWriteMask = VK_COLOR_COMPONENT_R_BIT | VK_COLOR_COMPONENT_G_BIT | VK_COLOR_COMPONENT_B_BIT | VK_COLOR_COMPONENT_A_BIT,
    };
    const VkPipelineColorBlendStateCreateInfo blend = {
        .sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, .attachmentCount = 1, .pAttachments = &components,
    };
    const VkGraphicsPipelineCreateInfo pipeline_info = {
        .sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, .stageCount = 2, .pStages = stages,
        .pVertexInputState = &vertices, .pInputAssemblyState = &assembly, .pViewportState = &viewport_info,
        .pRasterizationState = &raster, .pMultisampleState = &samples, .pColorBlendState = &blend,
        .layout = layout, .renderPass = pass, .basePipelineIndex = -1,
    };
    CHECK(vkCreateGraphicsPipelines(device, VK_NULL_HANDLE, 1, &pipeline_info, NULL, &pipeline));
    printf("G2_GRAPHICS_PIPELINE stages=vertex,fragment\n");

    const VkCommandPoolCreateInfo pool_info = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .queueFamilyIndex = family,
        .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
    };
    CHECK(vkCreateCommandPool(device, &pool_info, NULL, &pool));
    VkCommandBuffer commands[8] = {VK_NULL_HANDLE};
    const VkCommandBufferAllocateInfo cmd_info = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool,
        .level = VK_COMMAND_BUFFER_LEVEL_PRIMARY, .commandBufferCount = latency ? 8 : G2_BENCH ? 2 : 1,
    };
    CHECK(vkAllocateCommandBuffers(device, &cmd_info, commands));
    const VkCommandBufferBeginInfo begin = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
        .flags = present || G2_BENCH ? 0 : VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
    };
    const VkClearValue clear = {.color = {{0, 0, 0, 1}}};
    const VkRenderPassBeginInfo render = {
        .sType = VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO, .renderPass = pass, .framebuffer = framebuffer,
        .renderArea = area, .clearValueCount = 1, .pClearValues = &clear,
    };
    const VkBufferImageCopy copy = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {WIDTH, HEIGHT, 1}};
    const VkBufferMemoryBarrier readback = {
        .sType = VK_STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT,
        .dstAccessMask = VK_ACCESS_HOST_READ_BIT, .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
        .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .buffer = buffer, .size = BYTES,
    };
    const VkFenceCreateInfo fence_info = {.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO};
    CHECK(vkCreateFence(device, &fence_info, NULL, &fence));
    if (present || G2_BENCH) {
        CHECK(vkMapMemory(device, host_memory, 0, buffer_size, 0, &mapping));
#ifdef __linux__
        if (present) {
            channel = presentation_socket();
            if (channel < 0) { perror("G2_PRESENT_FAIL vsock"); goto done; }
            if (getrandom(&marker, sizeof(marker), 0) != sizeof(marker) || marker == 0) goto done;
            memcpy((uint8_t *)mapping + BYTES, &marker, sizeof(marker));
        }
#endif
    } else {
        output = fopen(argv[3], "wbx");
        if (!output) goto done;
    }
    uint32_t recorded[8];
    memset(recorded, 0xff, sizeof(recorded));
    struct timing { uint64_t submit, wait, exchange, period; };
    struct timing timings[G2_BENCH ? PRESENT_FRAMES : 1];
    uint64_t previous = G2_BENCH ? monotonic_ns() : 0;
    for (uint32_t frame = 0; frame < (present || G2_BENCH ? PRESENT_FRAMES : FRAMES); ++frame) {
        // ABBA: the deliberate 30 ms delay belongs only to the historical control.
        if (G2_BENCH && present && !latency && (frame < PRESENT_FRAMES / 4 || frame >= 3 * PRESENT_FRAMES / 4)) {
            struct timespec pace = {.tv_nsec = 30000000L};
            while (nanosleep(&pace, &pace) != 0) if (errno != EINTR) goto done;
        }
        if (frame != 0) CHECK(vkResetFences(device, 1, &fence));
        // A two-bit Host challenge selects the next frame's center patch.
        // Keep parity independent so the four corners still reject stale frames.
        if (latency && location >= 4) goto done;
        const unsigned slot = G2_BENCH ? (frame & 1u) | (latency ? location << 1 : 0) : 0;
        VkCommandBuffer cmd = commands[slot];
        const VkSubmitInfo submit = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO,
            .commandBufferCount = 1, .pCommandBuffers = &cmd};
        const uint32_t pattern = G2_BENCH ? slot : present ? ((frame / 12) & 1u) | (location << 1) |
            ((clicks || drags) ? UINT32_C(0x80000000) : 0) : frame;
        if (pattern != recorded[slot]) {
            // Avoid spending an entire Mesa command-stream slice per refresh.
            if (recorded[slot] != UINT32_MAX) CHECK(vkResetCommandBuffer(cmd, 0));
            CHECK(vkBeginCommandBuffer(cmd, &begin));
            vkCmdBeginRenderPass(cmd, &render, VK_SUBPASS_CONTENTS_INLINE);
            vkCmdBindPipeline(cmd, VK_PIPELINE_BIND_POINT_GRAPHICS, pipeline);
            vkCmdPushConstants(cmd, layout, VK_SHADER_STAGE_FRAGMENT_BIT, 0, sizeof(pattern), &pattern);
            vkCmdDraw(cmd, 3, 1, 0, 0);
            vkCmdEndRenderPass(cmd);
            vkCmdCopyImageToBuffer(cmd, image, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, buffer, 1, &copy);
            vkCmdPipelineBarrier(cmd, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_HOST_BIT, 0, 0, NULL, 1, &readback, 0, NULL);
            CHECK(vkEndCommandBuffer(cmd));
            recorded[slot] = pattern;
        }
        const uint64_t start = G2_BENCH ? monotonic_ns() : 0;
        CHECK(vkQueueSubmit(queue, 1, &submit, fence));
        pending = 1;
        const uint64_t submitted = G2_BENCH ? monotonic_ns() : 0;
        CHECK(vkWaitForFences(device, 1, &fence, VK_TRUE, UINT64_C(8000000000)));
        pending = 0;
        const uint64_t fenced = G2_BENCH ? monotonic_ns() : 0;
        if (G2_BENCH && !corners_match(mapping, frame)) {
            fprintf(stderr, "G2_GRAPHICS_FAIL stale corners at frame=%u\n", frame + 1);
            goto done;
        }
#ifdef __linux__
        if (present) {
            uint32_t ack[5];
            if (!publish_frame(channel, frame + 1, marker) || !receive_ack(channel, frame + 1, ack) ||
                ack[2] < clicks || ack[3] < drags) {
                fprintf(stderr, "G2_PRESENT_FAIL frame=%u acknowledgement\n", frame + 1);
                goto done;
            }
            if (clicks != ack[2] || drags != ack[3]) {
                printf("G2_PRESENT_INPUT frame=%u clicks=%u drags=%u location=%u\n", frame + 1, ack[2], ack[3], ack[4]);
            }
            if ((frame + 1) % 120 == 0) printf("G2_PRESENT_PROGRESS frame=%u\n", frame + 1);
            clicks = ack[2]; drags = ack[3]; location = ack[4];
            if (!G2_BENCH) continue;
        }
#endif
        if (G2_BENCH) {
            uint64_t end = monotonic_ns();
            if (!previous || previous > start || start > submitted || submitted > fenced || fenced > end) goto done;
            timings[frame] = (struct timing){submitted - start, fenced - submitted, end - fenced, end - previous};
            previous = end;
            continue;
        }
        CHECK(vkMapMemory(device, host_memory, 0, BYTES, 0, &mapping));
        if (!write_verified(mapping, output, frame)) goto done;
        vkUnmapMemory(device, host_memory);
        mapping = NULL;
        printf("G2_GRAPHICS_FRAME frame=%u fence=complete pixels=%d\n", frame, WIDTH * HEIGHT);
    }
    if (G2_BENCH) {
        for (unsigned i = 0; i < PRESENT_FRAMES; ++i) {
            const struct timing *t = &timings[i];
            printf("G2_TIMING %u %llu %llu %llu %llu\n", i + 1,
                (unsigned long long)t->submit, (unsigned long long)t->wait,
                (unsigned long long)t->exchange, (unsigned long long)t->period);
        }
        printf("G2_TIMING_PASS width=%u height=%u frames=%u corners=%u\n",
               WIDTH, HEIGHT, PRESENT_FRAMES, PRESENT_FRAMES * 4);
        if (latency) puts("G2_LATENCY_PASS challenge_bits=2");
#ifdef __linux__
        if (!present) puts("G2_OFFSCREEN_PASS");
#endif
    }
    if (output) {
        status = fclose(output) != 0;
        output = NULL;
    } else status = 0;

done:
    // On timeout, do not destroy allocations still in flight. The bounded VM
    // supervisor will report failure and exercise the renderer's teardown.
    if (channel >= 0) close(channel);
    if (output) fclose(output);
    if (pending) return 1;
    if (mapping) vkUnmapMemory(device, host_memory);
    if (fence) vkDestroyFence(device, fence, NULL);
    if (pool) vkDestroyCommandPool(device, pool, NULL);
    if (pipeline) vkDestroyPipeline(device, pipeline, NULL);
    if (layout) vkDestroyPipelineLayout(device, layout, NULL);
    if (fragment) vkDestroyShaderModule(device, fragment, NULL);
    if (vertex) vkDestroyShaderModule(device, vertex, NULL);
    if (framebuffer) vkDestroyFramebuffer(device, framebuffer, NULL);
    if (pass) vkDestroyRenderPass(device, pass, NULL);
    if (view) vkDestroyImageView(device, view, NULL);
    if (buffer) vkDestroyBuffer(device, buffer, NULL);
    if (image) vkDestroyImage(device, image, NULL);
    if (host_memory) vkFreeMemory(device, host_memory, NULL);
    if (image_memory) vkFreeMemory(device, image_memory, NULL);
    if (device) vkDestroyDevice(device, NULL);
    if (instance) vkDestroyInstance(instance, NULL);
    if (status) puts("G2_GRAPHICS_FAIL workload");
    else if (present) printf("G2_PRESENT_GUEST_PASS frames=%d clicks=%u drags=%u\n", PRESENT_FRAMES, clicks, drags);
    else if (!G2_BENCH) printf("G2_GRAPHICS_PIXEL_PASS frames=%d pixels=%d reused=true\n", FRAMES, FRAMES * WIDTH * HEIGHT);
    return status;
}
