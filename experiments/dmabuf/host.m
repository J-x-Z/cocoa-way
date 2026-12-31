// Compare alias vs explicit copy after an identical Vulkan producer fence.
// Neither importing a host allocation nor creating a Metal view transports a
// Linux dma-buf. Data stays in this process for the lifetime of the test.
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>
#include <stdio.h>
#include <time.h>
#include <unistd.h>
#include <vulkan/vulkan.h>

enum { W = 960, H = 540, ROW = W * 4, BYTES = ROW * H, WARM = 12, MEASURE = 180 };
#include "../gpu-vz-probe/G2/Renderer/HostBuffer.h"

static bool writeFrame(Producer *p, uint32_t color) {
    VK(vkResetCommandBuffer(p->cmd, 0));
    VkCommandBufferBeginInfo begin = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
        .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT
    };
    VK(vkBeginCommandBuffer(p->cmd, &begin));
    vkCmdFillBuffer(p->cmd, p->buffer, 0, BYTES / 2, color);
    vkCmdFillBuffer(p->cmd, p->buffer, BYTES / 2, BYTES / 2, ~color);
    VkMemoryBarrier barrier = {
        .sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER,
        .srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT, .dstAccessMask = VK_ACCESS_HOST_READ_BIT
    };
    vkCmdPipelineBarrier(p->cmd, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_HOST_BIT,
                         0, 1, &barrier, 0, NULL, 0, NULL);
    VK(vkEndCommandBuffer(p->cmd));
    VkSubmitInfo submit = {
        .sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &p->cmd
    };
    VK(vkResetFences(p->device, 1, &p->fence));
    VK(vkQueueSubmit(p->queue, 1, &submit, p->fence));
    VK(finishProducer(p));
    return true;
}

// Return the first bad pixel to the CPU in a four-byte status buffer. Do not
// introduce a full texture readback into either path.
static NSString *const code =
    @"#include <metal_stdlib>\n"
    "using namespace metal;\n"
    "kernel void check(texture2d<uint, access::read> tex [[texture(0)]],"
    "constant uint &expected [[buffer(0)]], device atomic_uint *bad [[buffer(1)]],"
    "uint2 xy [[thread_position_in_grid]]) {"
    " uint4 b = tex.read(xy);"
    " uint actual = b.x | (b.y<<8) | (b.z<<16) | (b.w<<24);"
    " if (actual != (xy.y < tex.get_height()/2 ? expected : ~expected))"
    "   atomic_fetch_min_explicit(bad, xy.y*tex.get_width()+xy.x, memory_order_relaxed);"
    "}";

static uint64_t now(void) {
    return clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW);
}

enum { VULKAN, COPY, METAL, TOTAL, STAGES };
static uint64_t times[2][STAGES][MEASURE];

static int compare(const void *a, const void *b) {
    uint64_t left = *(const uint64_t *)a, right = *(const uint64_t *)b;
    return (left > right) - (left < right);
}

static void report(void) {
    const char *names[] = { "vulkan_fence", "cpu_copy", "metal_complete", "end_to_end" };
    for (int route = 0; route < 2; ++route) {
        printf("path=%s frames=%d explicit_bytes_per_frame=%d checked_pixels=%d errors=0\n",
               route ? "copy" : "shared", MEASURE, route ? BYTES : 0, MEASURE * W * H);
        for (int stage = 0; stage < STAGES; ++stage) {
            uint64_t *samples = times[route][stage];
            qsort(samples, MEASURE, sizeof(*samples), compare);
            printf("%s_us p50=%.3f p95=%.3f p99=%.3f\n", names[stage],
                   samples[(50*MEASURE+99)/100-1] / 1000.,
                   samples[(95*MEASURE+99)/100-1] / 1000.,
                   samples[(99*MEASURE+99)/100-1] / 1000.);
        }
    }
}

static bool consume(Producer *p) {
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    REQUIRE(device && device.hasUnifiedMemory);
    MTLPixelFormat format = MTLPixelFormatRGBA8Uint;
    NSUInteger alignment = [device minimumLinearTextureAlignmentForPixelFormat:format];
    REQUIRE(alignment && ROW % alignment == 0);
    id<MTLBuffer> shared = [device newBufferWithBytesNoCopy:p->pages length:p->size
                    options:MTLResourceStorageModeShared deallocator:nil];
    id<MTLBuffer> staging = [device newBufferWithLength:p->size options:MTLResourceStorageModeShared];
    REQUIRE(shared && shared.contents == p->pages && staging && staging.contents != p->pages);
    MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format
                                              width:W height:H mipmapped:NO];
    td.storageMode = MTLStorageModeShared;
    td.usage = MTLTextureUsageShaderRead;
    id<MTLTexture> alias = [shared newTextureWithDescriptor:td offset:0 bytesPerRow:ROW];
    id<MTLTexture> copy = [staging newTextureWithDescriptor:td offset:0 bytesPerRow:ROW];
    REQUIRE(alias && copy && alias.buffer == shared && copy.buffer == staging);
    NSError *error = nil;
    id<MTLLibrary> library = [device newLibraryWithSource:code options:nil error:&error];
    id<MTLComputePipelineState> pipeline = [device newComputePipelineStateWithFunction:
                                            [library newFunctionWithName:@"check"] error:&error];
    if (!pipeline) fprintf(stderr, "Metal compiler: %s\n", error.localizedDescription.UTF8String);
    REQUIRE(pipeline);
    id<MTLCommandQueue> queue = [device newCommandQueue];
    id<MTLBuffer> status = [device newBufferWithLength:4 options:MTLResourceStorageModeShared];
    REQUIRE(queue && status);
    // AB/BA pairs use a fresh pattern on every submission. The Metal status
    // must be consumed before either API can reuse the one live slot.
    for (int pair = -WARM; pair < MEASURE; ++pair) {
        for (unsigned side = 0; side < 2; ++side) @autoreleasepool {
            int route = side ^ ((pair + WARM) & 1);
            uint32_t color = 0x9e3779b9u * (2u * (pair + WARM) + 1u + side);
            *(uint32_t *)status.contents = UINT32_MAX;
            uint64_t start = now();
            REQUIRE(writeFrame(p, color));
            uint64_t ready = now();
            if (route) memcpy(staging.contents, p->pages, BYTES);
            uint64_t encoded = route ? now() : ready;
            id<MTLCommandBuffer> buffer = [queue commandBuffer];
            id<MTLComputeCommandEncoder> encoder = [buffer computeCommandEncoder];
            REQUIRE(buffer && encoder);
            [encoder setComputePipelineState:pipeline];
            [encoder setTexture:route ? copy : alias atIndex:0];
            [encoder setBytes:&color length:sizeof(color) atIndex:0];
            [encoder setBuffer:status offset:0 atIndex:1];
            [encoder dispatchThreads:MTLSizeMake(W,H,1) threadsPerThreadgroup:MTLSizeMake(16,8,1)];
            [encoder endEncoding];
            [buffer commit];
            [buffer waitUntilCompleted];
            uint64_t completed = now();
            REQUIRE(buffer.status == MTLCommandBufferStatusCompleted);
            uint32_t bad = *(uint32_t *)status.contents;
            if (bad != UINT32_MAX) {
                fprintf(stderr, "mismatch pixel=%u pair=%d copy=%d\n", bad, pair, route);
                return false;
            }
            if (pair >= 0) {
                times[route][VULKAN][pair] = ready - start;
                times[route][COPY][pair] = encoded - ready;
                times[route][METAL][pair] = completed - encoded;
                times[route][TOTAL][pair] = completed - start;
            }
        }
    }
    report();
    return true;
}

int main(void) {
    if (!getenv("VK_DRIVER_FILES") || !*getenv("VK_DRIVER_FILES")) return 2;
    Producer p = {0};
    bool ok;
    @autoreleasepool {
        ok = openProducer(&p, NULL, 0, BYTES, VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT)
            && consume(&p);
    }
    if (p.device && vkDeviceWaitIdle(p.device) != VK_SUCCESS) return 1;
    closeProducer(&p);
    free(p.pages);
    return ok ? 0 : 1;
}
