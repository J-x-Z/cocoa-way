#import <Metal/Metal.h>
#include "internal.h"

bool cwsi_validate_device(void *device,uint64_t luid) {
    id<MTLDevice> d=(__bridge id<MTLDevice>)device;
    return d && d.registryID && (!luid || __builtin_bswap64(d.registryID)==luid);
}

bool cwsi_hold(cwsi_view *v, uint32_t width, uint32_t height) {
    id<MTLDevice> device=(__bridge id<MTLDevice>)v->device;
    id<MTLTexture> tex=(__bridge id<MTLTexture>)v->texture;
    id<MTLCommandQueue> queue=(__bridge id<MTLCommandQueue>)v->queue;
    const MTLTextureUsage needed=MTLTextureUsageShaderRead|MTLTextureUsageRenderTarget;
    if (!device || !tex || !queue || device!=queue.device || device!=tex.device ||
        tex.textureType!=MTLTextureType2D || tex.pixelFormat!=MTLPixelFormatRGBA8Unorm ||
        tex.width!=width || tex.height!=height || tex.depth!=1 ||
        tex.sampleCount!=1 || tex.arrayLength!=1 || tex.mipmapLevelCount!=1 ||
        tex.storageMode!=MTLStorageModePrivate || (tex.usage&needed)!=needed) return false;
    v->device=(__bridge_retained void *)device;
    v->queue=(__bridge_retained void *)queue;
    v->texture=(__bridge_retained void *)tex;
    return true;
}

void cwsi_drop(cwsi_view *v) {
    (void)(__bridge_transfer id)v->texture;
    (void)(__bridge_transfer id)v->queue;
    (void)(__bridge_transfer id)v->device;
    *v=(cwsi_view){0};
}

bool cwsi_buffer_matches(void *queue,void *command_buffer) {
    id<MTLCommandBuffer> cb=(__bridge id<MTLCommandBuffer>)command_buffer;
    return cb && cb.commandQueue==(__bridge id<MTLCommandQueue>)queue &&
           cb.status==MTLCommandBufferStatusNotEnqueued;
}

void cwsi_submit(void *command_buffer,atomic_int *done,cwsi_returned notify,
                 void *user,uint64_t serial) {
    id<MTLCommandBuffer> cb=(__bridge id<MTLCommandBuffer>)command_buffer;
    [cb addCompletedHandler:^(id<MTLCommandBuffer> b) {
        int status=b.status==MTLCommandBufferStatusCompleted && !b.error?1:-1;
        atomic_store_explicit(done,status,memory_order_release);
        if (notify) notify(user,serial);
    }];
    [cb commit];
}
