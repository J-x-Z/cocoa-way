// Diagnostic only. One imported allocation, one reusable command, one fence.
// Neither Vulkan handles nor host pointers are exposed to the guest.
#include "NativeMemory.h"
#include "HostBuffer.h"

enum { PIXELS = 640 * 360, PAYLOAD = PIXELS * 4 };
static const uint32_t program[] =
#include "slot.spv.inc"
;

struct G2SlotVK {
    Producer producer;
    VkDescriptorSetLayout layout;
    VkPipelineLayout pipelineLayout;
    VkDescriptorPool descriptors;
    VkShaderModule module;
    VkPipeline pipeline;
};

static bool prepare(G2SlotVK *s) {
    Producer *p = &s->producer;
    VkDevice d = p->device;
    VkDescriptorSetLayoutBinding binding = {
        .binding = 0, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER,
        .stageFlags = VK_SHADER_STAGE_COMPUTE_BIT
    };
    VkDescriptorSetLayoutCreateInfo layout = {
        .sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO,
        .bindingCount = 1, .pBindings = &binding
    };
    VK(vkCreateDescriptorSetLayout(d, &layout, NULL, &s->layout));
    VkPipelineLayoutCreateInfo pl = {
        .sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &s->layout
    };
    VK(vkCreatePipelineLayout(d, &pl, NULL, &s->pipelineLayout));
    VkShaderModuleCreateInfo module = {
        .sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = sizeof(program), .pCode = program
    };
    VK(vkCreateShaderModule(d, &module, NULL, &s->module));
    VkComputePipelineCreateInfo pipeline = {
        .sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO,
        .stage = { .sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO,
                   .stage = VK_SHADER_STAGE_COMPUTE_BIT, .module = s->module, .pName = "main" },
        .layout = s->pipelineLayout
    };
    VK(vkCreateComputePipelines(d, VK_NULL_HANDLE, 1, &pipeline, NULL, &s->pipeline));
    VkDescriptorPoolSize size = { VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1 };
    VkDescriptorPoolCreateInfo pool = {
        .sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 1, .poolSizeCount = 1, .pPoolSizes = &size
    };
    VK(vkCreateDescriptorPool(d, &pool, NULL, &s->descriptors));
    VkDescriptorSetAllocateInfo alloc = {
        .sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = s->descriptors,
        .descriptorSetCount = 1, .pSetLayouts = &s->layout
    };
    VkDescriptorSet set;
    VK(vkAllocateDescriptorSets(d, &alloc, &set));
    VkDescriptorBufferInfo buffer = { .buffer = p->buffer, .range = PAYLOAD };
    VkWriteDescriptorSet write = {
        .sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .descriptorCount = 1,
        .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &buffer
    };
    vkUpdateDescriptorSets(d, 1, &write, 0, NULL);

    VkCommandBufferBeginInfo begin = { .sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO };
    VK(vkBeginCommandBuffer(p->cmd, &begin));
    VkMemoryBarrier before = {
        .sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_HOST_WRITE_BIT,
        .dstAccessMask = VK_ACCESS_SHADER_READ_BIT | VK_ACCESS_SHADER_WRITE_BIT
    };
    vkCmdPipelineBarrier(p->cmd, VK_PIPELINE_STAGE_HOST_BIT, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT,
                         0, 1, &before, 0, NULL, 0, NULL);
    vkCmdBindPipeline(p->cmd, VK_PIPELINE_BIND_POINT_COMPUTE, s->pipeline);
    vkCmdBindDescriptorSets(p->cmd, VK_PIPELINE_BIND_POINT_COMPUTE, s->pipelineLayout, 0, 1, &set, 0, NULL);
    vkCmdDispatch(p->cmd, 640 / 8, 360 / 8, 1);
    VkMemoryBarrier after = {
        .sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_SHADER_WRITE_BIT,
        .dstAccessMask = VK_ACCESS_HOST_READ_BIT
    };
    vkCmdPipelineBarrier(p->cmd, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_HOST_BIT,
                         0, 1, &after, 0, NULL, 0, NULL);
    VK(vkEndCommandBuffer(p->cmd));
    return true;
}

void g2_slot_vk_close(G2SlotVK *s) {
    if (!s) return;
    VkDevice d = s->producer.device;
    if (d) {
        vkDestroyPipeline(d, s->pipeline, NULL);
        vkDestroyShaderModule(d, s->module, NULL);
        vkDestroyDescriptorPool(d, s->descriptors, NULL);
        vkDestroyPipelineLayout(d, s->pipelineLayout, NULL);
        vkDestroyDescriptorSetLayout(d, s->layout, NULL);
    }
    closeProducer(&s->producer);
    free(s);
}

G2SlotVK *g2_slot_vk_open(void *pages, size_t size) {
    if (!pages || size != (1u << 20)) return NULL;
    G2SlotVK *s = calloc(1, sizeof(*s));
    if (s && (!openProducer(&s->producer, pages, size, PAYLOAD, VK_BUFFER_USAGE_STORAGE_BUFFER_BIT)
              || !prepare(s))) {
        g2_slot_vk_close(s);
        return NULL;
    }
    return s;
}

int g2_slot_vk_run(G2SlotVK *s) {
    Producer *p = &s->producer;
    VkSubmitInfo submit = {
        .sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &p->cmd
    };
    VkResult r = vkResetFences(p->device, 1, &p->fence);
    if (!r) r = vkQueueSubmit(p->queue, 1, &submit, p->fence);
    return r == VK_SUCCESS ? finishProducer(p) : r;
}
