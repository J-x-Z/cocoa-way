#pragma once

// Opt-in GPU test only. Import the same page-aligned allocation into Vulkan
// and Metal. Compare data, never pointer identity: the ICD can map an alias.
static BOOL matchHalves(const uint8_t *p, uint8_t first, uint8_t second) {
    for (NSUInteger i = 0; i < BufferBytes; ++i)
        if (p[i] != (i < BufferBytes / 2 ? first : second)) return NO;
    return YES;
}

static BOOL gpuSharedAlias(VkDevice device, uint32_t family, VkBuffer buffer,
                           void *source, void *mapping, VkDeviceSize size) {
    id<MTLDevice> metal = MTLCreateSystemDefaultDevice();
    if (!metal.hasUnifiedMemory || size < BufferBytes || size > MaximumAllocation) return NO;
    id<MTLBuffer> alias = [metal newBufferWithBytesNoCopy:source length:size
                                                options:MTLResourceStorageModeShared deallocator:nil];
    id<MTLCommandQueue> commands = [metal newCommandQueue];
    if (alias.contents != source || !commands) return NO;
    VkQueue queue;
    vkGetDeviceQueue(device, family, 0, &queue);
    VkCommandPool pool = VK_NULL_HANDLE;
    VkFence fence = VK_NULL_HANDLE;
    VkCommandBuffer command;
    const VkCommandPoolCreateInfo create = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .queueFamilyIndex = family,
        .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
    };
    if (vkCreateCommandPool(device, &create, NULL, &pool) != VK_SUCCESS) return NO;
    const VkCommandBufferAllocateInfo alloc = {
        .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool,
        .level = VK_COMMAND_BUFFER_LEVEL_PRIMARY, .commandBufferCount = 1,
    };
    const VkFenceCreateInfo fenceInfo = { .sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO };
    BOOL pass = NO;
    if (vkAllocateCommandBuffers(device, &alloc, &command) != VK_SUCCESS ||
        vkCreateFence(device, &fenceInfo, NULL, &fence) != VK_SUCCESS) goto cleanup;
    for (unsigned round = 0; round < 8; ++round) {
        const uint8_t a = 0x41 + round, b = 0x91 + round;
        const VkDeviceSize half = BufferBytes / 2;
        if (round && (vkResetFences(device, 1, &fence) != VK_SUCCESS ||
                      vkResetCommandBuffer(command, 0) != VK_SUCCESS)) goto cleanup;
        const VkCommandBufferBeginInfo begin = {
            .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
        };
        if (vkBeginCommandBuffer(command, &begin) != VK_SUCCESS) goto cleanup;
        // Read Metal's previous second half back through the Vulkan queue.
        if (round) {
            VkBufferCopy copy = { .srcOffset = half, .size = half };
            vkCmdCopyBuffer(command, buffer, buffer, 1, &copy);
            vkCmdPipelineBarrier(command, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT,
                                 0, 0, NULL, 0, NULL, 0, NULL);
        } else {
            vkCmdFillBuffer(command, buffer, 0, half, 0);
        }
        vkCmdFillBuffer(command, buffer, half, half, a * 0x01010101u);
        VkMemoryBarrier host = { .sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER,
            .srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT, .dstAccessMask = VK_ACCESS_HOST_READ_BIT };
        vkCmdPipelineBarrier(command, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_HOST_BIT,
                             0, 1, &host, 0, NULL, 0, NULL);
        if (vkEndCommandBuffer(command) != VK_SUCCESS) goto cleanup;
        VkSubmitInfo submit = { .sType = VK_STRUCTURE_TYPE_SUBMIT_INFO,
            .commandBufferCount = 1, .pCommandBuffers = &command };
        if (vkQueueSubmit(queue, 1, &submit, fence) != VK_SUCCESS) goto cleanup;
        // Do not free memory still in use on a timeout. The supervisor owns
        // the probe process and treats any incomplete run as a failed check.
        if (vkWaitForFences(device, 1, &fence, VK_TRUE, 3000000000ULL) != VK_SUCCESS) _exit(74);
        if (!matchHalves(source, round ? b - 1 : 0, a) || !matchHalves(mapping, round ? b - 1 : 0, a))
            goto cleanup;
        @autoreleasepool {
            id<MTLCommandBuffer> batch = [commands commandBuffer];
            id<MTLBlitCommandEncoder> blit = [batch blitCommandEncoder];
            if (!blit) goto cleanup;
            [blit copyFromBuffer:alias sourceOffset:half toBuffer:alias destinationOffset:0 size:half];
            [blit fillBuffer:alias range:NSMakeRange(half, half) value:b];
            [blit endEncoding];
            dispatch_semaphore_t done = dispatch_semaphore_create(0);
            [batch addCompletedHandler:^(id<MTLCommandBuffer> unused) {
                (void)unused;
                dispatch_semaphore_signal(done);
            }];
            [batch commit];
            if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC))) _exit(75);
            if (batch.status != MTLCommandBufferStatusCompleted ||
                !matchHalves(source, a, b) || !matchHalves(mapping, a, b)) goto cleanup;
        }
    }
    pass = YES;
cleanup:
    if (fence) vkDestroyFence(device, fence, NULL);
    vkDestroyCommandPool(device, pool, NULL);
    return pass;
}
