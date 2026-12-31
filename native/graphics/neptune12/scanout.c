/* vkd3d 1.18 + VK_EXT_metal_objects. No Vulkan loader, surface or present swapchain. */
#include "host.h"
#include "../core/extent.h"
#include <pthread.h>
#include <stdlib.h>

#ifndef CW_NEPTUNE_REQUIRE_MDI
#define CW_NEPTUNE_REQUIRE_MDI 0
#endif
#if CW_NEPTUNE_REQUIRE_MDI
#include <stdio.h>
#endif
_Static_assert((CW_NEPTUNE_REQUIRE_MDI)==0 ||
               ((CW_NEPTUNE_REQUIRE_MDI)>=2 && (CW_NEPTUNE_REQUIRE_MDI)<=UINT32_MAX),
               "MDI requires zero or a valid multi-draw count");

static _Thread_local const char *stage="init";
const char *cwsi_stage(void) { return stage; }
static PFN_vkGetInstanceProcAddr gipa;
static PFN_vkCreateInstance real_create;
static pthread_once_t module_once=PTHREAD_ONCE_INIT;
static atomic_uint_fast64_t next_generation=1;

static void load_mvk(void) {
    gipa=cwsi_mvk();
    if (gipa) real_create=(PFN_vkCreateInstance)gipa(NULL,"vkCreateInstance");
}

static VkResult VKAPI_CALL export_instance(const VkInstanceCreateInfo *src,
        const VkAllocationCallbacks *a,VkInstance *out) {
    return cwsi_create_vk(real_create,src,a,out);
}

#if CW_NEPTUNE_REQUIRE_MDI
/* vkd3d 1.18 creates the VkDevice synchronously. Bind the witness to this
 * open only; another thread or a skipped create cannot authorize a device. */
struct mdi_open {
    VkPhysicalDevice gpu;
    PFN_vkCreateDevice create;
    VkDevice created;
};
static _Thread_local struct mdi_open *pending_mdi;

static VkResult VKAPI_CALL check_create_device(VkPhysicalDevice gpu,
        const VkDeviceCreateInfo *info,const VkAllocationCallbacks *a,VkDevice *out) {
    struct mdi_open *m=pending_mdi;
    stage="mdi.vkCreateDevice";
    if (!m || !m->create || m->gpu!=gpu || !out || !info ||
        info->sType!=VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO) return VK_ERROR_INITIALIZATION_FAILED;
    PFN_vkCreateDevice create=m->create;
    m->create=NULL;
    /* Do not add features. Reject an unrecognized enablement path as well. */
    if (!info->pEnabledFeatures || info->pEnabledFeatures->multiDrawIndirect!=VK_TRUE) {
        stage="mdi.multiDrawIndirect";
        return VK_ERROR_FEATURE_NOT_PRESENT;
    }
    VkResult rc=create(gpu,info,a,out);
    if (rc==VK_SUCCESS) m->created=*out;
    return rc;
}
#endif

static PFN_vkVoidFunction VKAPI_CALL lookup(VkInstance i,const char *name) {
    if (!i && !strcmp(name,"vkCreateInstance")) return (PFN_vkVoidFunction)export_instance;
#if CW_NEPTUNE_REQUIRE_MDI
    if (i && !strcmp(name,"vkCreateDevice")) return (PFN_vkVoidFunction)check_create_device;
#endif
    return gipa(i,name);
}

/* This instance serves the guest's DIRECT queue as well as scanout.
 * NPT resolves guest tokens to renderer-owned Darwin event proxies. */
extern HRESULT cw_signal(HANDLE);

struct cwsi_context {
    ID3D12Device *device;
    VkDevice vk;
    VkPhysicalDevice gpu;
    VkPhysicalDeviceMemoryProperties memory;
    uint64_t luid;
    uint32_t width, height, supported_modes, resize_modes;
    unsigned images;
#if CW_NEPTUNE_REQUIRE_MDI
    uint32_t max_draw_indirect_count;
#endif
#define PROC(name) PFN_##name name;
    PROC(vkCreateImage)
    PROC(vkDestroyImage)
    PROC(vkGetImageMemoryRequirements)
    PROC(vkAllocateMemory)
    PROC(vkFreeMemory)
    PROC(vkBindImageMemory)
    PROC(vkExportMetalObjectsEXT)
#undef PROC
};

#if CW_NEPTUNE_BORROW_RT
#include "borrow.h"
/* The opt-in renderer owns one context on this thread. Other vkd3d
 * devices must not receive creation flags for an unenabled extension. */
static _Thread_local const cwsi_context *export_owner;
bool cwsi_allows_export(VkDevice vk) {
    return export_owner && export_owner->vk==vk;
}
bool cwsi_export_extent(VkDevice vk,uint32_t width,uint32_t height) {
    /* A producer preallocates replacements before RESIZE. Mark only
     * owner-approved candidates; bind and borrow still check active size. */
    return cwsi_allows_export(vk) && (cwsi_matches_extent(export_owner,width,height) ||
        cwn_extent_granted(export_owner->resize_modes,width,height));
}
enum { CWSI_SOURCES=2 };
#else
enum { CWSI_SOURCES=1 };
#endif

struct cwsi_source {
    ID3D12Resource *resource;
    cwsi_view held;
};

struct cwsi_image {
    cwsi_context *ctx;
    ID3D12CommandQueue *direct;
    ID3D12Fence *fence;
    /* Nonzero only if the adapter owns a private copy target. */
    VkImage image;
    VkDeviceMemory memory;
    CWReadLease lease;
    atomic_int done;
    struct cwsi_source source[CWSI_SOURCES];
};

static bool choose_adapter(cwsi_context *ctx,VkInstance inst) {
#define GET(name) PFN_##name name=(PFN_##name)gipa(inst,#name); if (!name) return false
    GET(vkEnumeratePhysicalDevices);
    GET(vkGetPhysicalDeviceProperties);
    GET(vkEnumerateDeviceExtensionProperties);
    GET(vkGetPhysicalDeviceMemoryProperties);
    GET(vkGetPhysicalDeviceImageFormatProperties);
#undef GET
    VkPhysicalDevice gpus[8];
    uint32_t n=8;
    if (vkEnumeratePhysicalDevices(inst,&n,gpus)!=VK_SUCCESS || n>8) return false;
    for (uint32_t i=0;i<n;i++) {
        VkPhysicalDeviceProperties p;
        vkGetPhysicalDeviceProperties(gpus[i],&p);
        if (p.deviceType!=VK_PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU || p.vendorID!=0x106b ||
            strcmp(p.deviceName,"Apple M4")) continue;
        if (ctx->gpu) return false;
        ctx->gpu=gpus[i];
#if CW_NEPTUNE_REQUIRE_MDI
        ctx->max_draw_indirect_count=p.limits.maxDrawIndirectCount;
#endif
    }
    if (!ctx->gpu) return false;
#if CW_NEPTUNE_REQUIRE_MDI
    stage="mdi.maxDrawIndirectCount";
    if (ctx->max_draw_indirect_count<(CW_NEPTUNE_REQUIRE_MDI)) return false;
#endif
    stage="advertise.VK_EXT_metal_objects";
    VkExtensionProperties extensions[512];
    n=512;
    if (vkEnumerateDeviceExtensionProperties(ctx->gpu,NULL,&n,extensions)!=VK_SUCCESS || n>512) return false;
    bool found=false;
    for (uint32_t i=0;i<n;i++) {
        if (!strcmp(extensions[i].extensionName,VK_EXT_METAL_OBJECTS_EXTENSION_NAME)) found=true;
    }
    if (!found) return false;
    stage="RGBA8.support";
    VkExportMetalObjectCreateInfoEXT e;
    VkImageCreateInfo info=cwsi_image_info(&e,ctx->width,ctx->height);
    VkImageFormatProperties props;
    if (vkGetPhysicalDeviceImageFormatProperties(ctx->gpu,info.format,info.imageType,info.tiling,
            info.usage,info.flags,&props)!=VK_SUCCESS ||
        props.maxExtent.width<ctx->width || props.maxExtent.height<ctx->height ||
        !(props.sampleCounts&VK_SAMPLE_COUNT_1_BIT) ||
        vkd3d_get_vk_format(DXGI_FORMAT_R8G8B8A8_UNORM)!=info.format) return false;
    for (unsigned i=0;i<CWN_MODE_COUNT;++i)
        if (cwn_modes[i].w<=props.maxExtent.width && cwn_modes[i].h<=props.maxExtent.height)
            ctx->supported_modes|=1u<<i;
    vkGetPhysicalDeviceMemoryProperties(ctx->gpu,&ctx->memory);
    return true;
}

int cwsi_open(IUnknown *parent,uint64_t luid,cwsi_context **out) {
    return cwsi_open_extent(parent,luid,CWSI_WIDTH,CWSI_HEIGHT,out);
}

int cwsi_matches_extent(const cwsi_context *ctx,uint64_t width,uint32_t height) {
    return ctx && ctx->width==width && ctx->height==height;
}

int cwsi_grant_modes(cwsi_context *ctx,uint32_t modes) {
    if (!ctx || ctx->images || ctx->resize_modes ||
        !cwn_extent_granted(modes,ctx->width,ctx->height)) return CWSI_INVALID;
    if (modes & ~ctx->supported_modes) return CWSI_UNSUPPORTED;
    ctx->resize_modes=modes;
    return CWSI_OK;
}

int cwsi_select_extent(cwsi_context *ctx,uint32_t width,uint32_t height) {
    if (!ctx || !cwn_extent_granted(ctx->resize_modes,width,height)) return CWSI_INVALID;
    if (ctx->images) return CWSI_AGAIN;
    ctx->width=width;
    ctx->height=height;
    return CWSI_OK;
}

int cwsi_open_extent(IUnknown *parent,uint64_t luid,uint32_t width,uint32_t height,
                     cwsi_context **out) {
    stage="arguments";
    if (!out || *out || (!!parent!=!!luid) || !cwn_valid_extent(width,height)) return CWSI_INVALID;
    stage="MoltenVK.vkGetInstanceProcAddr";
    if (pthread_once(&module_once,load_mvk) || !real_create) return CWSI_UNSUPPORTED;
    cwsi_context *ctx=calloc(1,sizeof(*ctx));
    if (!ctx) return CWSI_ERROR;
    ctx->width=width;
    ctx->height=height;
    struct vkd3d_application_info app={.type=VKD3D_STRUCTURE_TYPE_APPLICATION_INFO,
        .application_name="cwsi-r8",.api_version=VKD3D_API_VERSION_1_18};
    struct vkd3d_instance_create_info ic={.type=VKD3D_STRUCTURE_TYPE_INSTANCE_CREATE_INFO,.next=&app,
        .wchar_size=2,.pfn_signal_event=cw_signal,.pfn_vkGetInstanceProcAddr=lookup};
    struct vkd3d_instance *instance=NULL;
    stage="vkd3d_create_instance";
    if (FAILED(vkd3d_create_instance(&ic,&instance)) || !instance) goto fail;
    VkInstance vk_instance=vkd3d_instance_get_vk_instance(instance);
    stage="M4";
    if (!vk_instance || !choose_adapter(ctx,vk_instance)) goto fail;
    const char *required[]={VK_EXT_METAL_OBJECTS_EXTENSION_NAME};
    struct vkd3d_device_create_info dc={.type=VKD3D_STRUCTURE_TYPE_DEVICE_CREATE_INFO,
        .instance=instance,.vk_physical_device=ctx->gpu,.minimum_feature_level=D3D_FEATURE_LEVEL_11_0,
        .device_extensions=required,.device_extension_count=1,.parent=parent};
    _Static_assert(sizeof(dc.adapter_luid)==sizeof(luid),"LUID");
    memcpy(&dc.adapter_luid,&luid,sizeof(luid));
    ctx->luid=luid;
#if CW_NEPTUNE_REQUIRE_MDI
    stage="mdi.vkCreateDevice.resolve";
    struct mdi_open mdi={.gpu=ctx->gpu,
        .create=(PFN_vkCreateDevice)gipa(vk_instance,"vkCreateDevice")};
    if (!mdi.create || pending_mdi) goto fail;
    pending_mdi=&mdi;
#endif
    stage="vkd3d_create_device.VK_EXT_metal_objects";
    HRESULT hr=vkd3d_create_device(&dc,&IID_ID3D12Device,(void **)&ctx->device);
#if CW_NEPTUNE_REQUIRE_MDI
    pending_mdi=NULL;
#endif
    if (FAILED(hr) || !ctx->device) goto fail;
    ctx->vk=vkd3d_get_vk_device(ctx->device);
    stage="vkd3d.same_device";
    if (!ctx->vk || vkd3d_get_vk_physical_device(ctx->device)!=ctx->gpu ||
        vkd3d_get_device_parent(ctx->device)!=parent) goto fail;
    PFN_vkGetDeviceProcAddr gdpa=(PFN_vkGetDeviceProcAddr)gipa(vk_instance,"vkGetDeviceProcAddr");
    if (!gdpa) goto fail;
#if CW_NEPTUNE_REQUIRE_MDI
    stage="mdi.same_device";
    if (mdi.created!=ctx->vk) goto fail;
    stage="mdi.vkCmdDrawIndexedIndirect";
    if (!gdpa(ctx->vk,"vkCmdDrawIndexedIndirect")) goto fail;
#endif
#define GET(name) do { stage=#name; ctx->name=(PFN_##name)gdpa(ctx->vk,#name); if (!ctx->name) goto fail; } while (0)
    GET(vkCreateImage);
    GET(vkDestroyImage);
    GET(vkGetImageMemoryRequirements);
    GET(vkAllocateMemory);
    GET(vkFreeMemory);
    GET(vkBindImageMemory);
    GET(vkExportMetalObjectsEXT);
#undef GET
    VkExportMetalDeviceInfoEXT md={.sType=VK_STRUCTURE_TYPE_EXPORT_METAL_DEVICE_INFO_EXT};
    VkExportMetalObjectsInfoEXT export={.sType=VK_STRUCTURE_TYPE_EXPORT_METAL_OBJECTS_INFO_EXT,.pNext=&md};
    ctx->vkExportMetalObjectsEXT(ctx->vk,&export);
    stage="Metal.device_identity";
    if (!cwsi_validate_device(md.mtlDevice,luid)) goto fail;
#if CW_NEPTUNE_REQUIRE_MDI
    fprintf(stderr,"cwsi-mdi: required=%u multiDrawIndirect=1 maxDrawIndirectCount=%u same_device=1\n",
            (unsigned)(CW_NEPTUNE_REQUIRE_MDI),ctx->max_draw_indirect_count);
#endif
#if CW_NEPTUNE_BORROW_RT
    if (!export_owner) export_owner=ctx;
#endif
    vkd3d_instance_decref(instance);
    *out=ctx;
    stage="opened";
    return CWSI_OK;
fail:
    if (ctx->device) ID3D12Device_Release(ctx->device);
    if (instance) vkd3d_instance_decref(instance);
    free(ctx);
    return CWSI_UNSUPPORTED;
}

ID3D12Device *cwsi_device(cwsi_context *ctx) { return ctx?ctx->device:NULL; }

int cwsi_close(cwsi_context **ref) {
    if (!ref || !*ref) return CWSI_INVALID;
    cwsi_context *ctx=*ref;
    if (ctx->images) return CWSI_AGAIN;
#if CW_NEPTUNE_BORROW_RT
    if (export_owner==ctx) export_owner=NULL;
#endif
    ID3D12Device_Release(ctx->device);
    free(ctx);
    *ref=NULL;
    return CWSI_OK;
}

static void dispose(cwsi_image *im) {
    cwsi_context *ctx=im->ctx;
    for (unsigned i=0;i<CWSI_SOURCES;i++) {
        struct cwsi_source *s=&im->source[i];
        if (s->held.texture) cwsi_drop(&s->held);
        if (s->resource) ID3D12Resource_Release(s->resource);
    }
    if (im->fence) ID3D12Fence_Release(im->fence);
    if (im->image) ctx->vkDestroyImage(ctx->vk,im->image,NULL);
    if (im->memory) ctx->vkFreeMemory(ctx->vk,im->memory,NULL);
    ID3D12CommandQueue_Release(im->direct);
    free(im);
}

static bool export_view(cwsi_image *im,VkImage image,cwsi_view *held) {
    cwsi_context *ctx=im->ctx;
    VkExportMetalTextureInfoEXT tex={.sType=VK_STRUCTURE_TYPE_EXPORT_METAL_TEXTURE_INFO_EXT,
        .image=image,.plane=VK_IMAGE_ASPECT_PLANE_0_BIT};
    VkExportMetalCommandQueueInfoEXT queue={.sType=VK_STRUCTURE_TYPE_EXPORT_METAL_COMMAND_QUEUE_INFO_EXT,
        .pNext=&tex};
    VkExportMetalDeviceInfoEXT device={.sType=VK_STRUCTURE_TYPE_EXPORT_METAL_DEVICE_INFO_EXT,.pNext=&queue};
    VkExportMetalObjectsInfoEXT info={.sType=VK_STRUCTURE_TYPE_EXPORT_METAL_OBJECTS_INFO_EXT,.pNext=&device};
    queue.queue=vkd3d_acquire_vk_queue(im->direct);
    if (!queue.queue) return false;
    ctx->vkExportMetalObjectsEXT(ctx->vk,&info);
    vkd3d_release_vk_queue(im->direct);
    cwsi_view v={.owner=im,.device=device.mtlDevice,.queue=queue.mtlCommandQueue,.texture=tex.mtlTexture};
    if (!cwsi_validate_device(v.device,ctx->luid) ||
        !cwsi_hold(&v,ctx->width,ctx->height)) return false;
    *held=v;
    return true;
}

static bool own_source(cwsi_image *im) {
    cwsi_context *ctx=im->ctx;
    VkExportMetalObjectCreateInfoEXT e;
    VkImageCreateInfo ic=cwsi_image_info(&e,ctx->width,ctx->height);
    stage="vkCreateImage";
    if (ctx->vkCreateImage(ctx->vk,&ic,NULL,&im->image)!=VK_SUCCESS) return false;
    VkMemoryRequirements req;
    ctx->vkGetImageMemoryRequirements(ctx->vk,im->image,&req);
    VkMemoryAllocateInfo mem={.sType=VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,.allocationSize=req.size,
        .memoryTypeIndex=cwsi_memory(&ctx->memory,req.memoryTypeBits)};
    stage="private_memory";
    if (!req.size || mem.memoryTypeIndex==UINT32_MAX ||
        ctx->vkAllocateMemory(ctx->vk,&mem,NULL,&im->memory)!=VK_SUCCESS) return false;
    stage="vkBindImageMemory";
    if (ctx->vkBindImageMemory(ctx->vk,im->image,im->memory,0)!=VK_SUCCESS) return false;
    stage="vkd3d_create_image_resource";
    struct vkd3d_image_resource_create_info ri=cwsi_resource_info(im->image,ctx->width,ctx->height);
    if (FAILED(vkd3d_create_image_resource(ctx->device,&ri,&im->source[0].resource)) || !im->source[0].resource) return false;
    stage="Metal.export_texture_queue";
    return export_view(im,im->image,&im->source[0].held);
}

#if CW_NEPTUNE_BORROW_RT
static bool bind_pair(cwsi_image *im,ID3D12Resource *const pair[2]) {
    /* Each queried VkImage remains owned by its own committed resource.
     * Retain both or unwind the whole pair before attempting a copy target. */
    if (!pair[0] || !pair[1] || pair[0]==pair[1]) return false;
    for (unsigned i=0;i<2;i++) {
        ID3D12Resource *src=pair[i];
        VkImage image=cwsi_committed_image(im->ctx->vk,src);
        if (!image) return false;
        ID3D12Resource_AddRef(src);
        im->source[i].resource=src;
        if (!export_view(im,image,&im->source[i].held)) return false;
    }
    const cwsi_view *a=&im->source[0].held, *b=&im->source[1].held;
    return a->device==b->device && a->queue==b->queue && a->texture!=b->texture;
}
#endif

static int open_image(cwsi_context *ctx,ID3D12CommandQueue *q,
                      ID3D12Resource *const *pair,cwsi_image **out) {
    stage="direct_queue";
    if (!ctx || !q || !out || *out || ID3D12CommandQueue_GetDesc(q).Type!=D3D12_COMMAND_LIST_TYPE_DIRECT)
        return CWSI_INVALID;
    ID3D12Device *parent=NULL;
    if (FAILED(ID3D12CommandQueue_GetDevice(q,&IID_ID3D12Device,(void **)&parent)) || !parent)
        return CWSI_INVALID;
    bool match=parent==ctx->device;
    ID3D12Device_Release(parent);
    if (!match) return CWSI_INVALID;
    cwsi_image *im=calloc(1,sizeof(*im));
    if (!im) return CWSI_ERROR;
    atomic_init(&im->done,0);
    im->ctx=ctx;
    im->direct=q;
    ID3D12CommandQueue_AddRef(q);
    if (pair) {
        stage="Metal.borrow_committed";
#if CW_NEPTUNE_BORROW_RT
        if (!bind_pair(im,pair)) {
            dispose(im);
            return CWSI_UNSUPPORTED;
        }
#else
        goto fail;
#endif
    } else if (!own_source(im)) goto fail;
    stage="CreateFence";
    if (FAILED(ID3D12Device_CreateFence(ctx->device,0,D3D12_FENCE_FLAG_NONE,
            &IID_ID3D12Fence,(void **)&im->fence)) || !im->fence) goto fail;
    /* Reject a stale view even if malloc, the driver and a new producer all
     * reuse the same address, Metal objects and local serial. */
    uint_fast64_t next=atomic_load(&next_generation);
    do {
        if (next==UINT64_MAX) goto fail;
    } while (!atomic_compare_exchange_weak(&next_generation,&next,next+1));
    for (unsigned i=0;i<CWSI_SOURCES;i++)
        if (im->source[i].resource) im->source[i].held.generation=next;
    ctx->images++;
    *out=im;
    stage="image_ready";
    return CWSI_OK;
fail:
    dispose(im);
    return CWSI_ERROR;
}

int cwsi_image_create(cwsi_context *ctx,ID3D12CommandQueue *q,cwsi_image **out) {
    return open_image(ctx,q,NULL,out);
}

#if CW_NEPTUNE_BORROW_RT
int cwsi_image_pair(cwsi_context *ctx,ID3D12CommandQueue *q,
                    ID3D12Resource *const pair[2],cwsi_image **out) {
    if (!pair) return CWSI_INVALID;
    return open_image(ctx,q,pair,out);
}

int cwsi_begin_source(cwsi_image *im,uint64_t n,unsigned lane,ID3D12Resource *src) {
    if (!im || im->image || !src || lane>=2 || im->source[lane].resource!=src)
        return CWSI_INVALID;
    return cwsi_lease(&im->lease,CW_RESERVE,n,lane);
}
#endif

int cwsi_begin(cwsi_image *im,uint64_t n,ID3D12Resource **out) {
    if (!im || !out || !im->image) return CWSI_INVALID;
    *out=NULL;
    int rc=cwsi_lease(&im->lease,CW_RESERVE,n,0);
    if (!rc) *out=im->source[0].resource;
    return rc;
}

int cwsi_signal(cwsi_image *im,uint64_t n) {
    if (!im || !cw_lease_is(&im->lease,n,CW_WRITING)) return CWSI_INVALID;
    stage="ID3D12CommandQueue.Signal";
    if (FAILED(ID3D12CommandQueue_Signal(im->direct,im->fence,n)))
        return cwsi_lease(&im->lease,CW_LOST,n,0);
    return cwsi_lease(&im->lease,CW_SIGNAL,n,0);
}

int cwsi_acquire(cwsi_image *im,uint64_t n,cwsi_view *out) {
    if (!out) return CWSI_INVALID;
    *out=(cwsi_view){0};
    if (!im || !cw_lease_is(&im->lease,n,CW_FENCED)) return CWSI_INVALID;
    stage="ID3D12Fence.GetCompletedValue";
    int rc=cwsi_lease(&im->lease,CW_OBSERVE,n,ID3D12Fence_GetCompletedValue(im->fence));
    if (rc) return rc;
    if (FAILED(ID3D12Device_GetDeviceRemovedReason(im->ctx->device)))
        return cwsi_lease(&im->lease,CW_LOST,n,0);
    *out=im->source[im->lease.lane].held;
    out->serial=n;
    return CWSI_OK;
}

static bool matches(const cwsi_image *im,const cwsi_view *v) {
    if (!im || !v || v->owner!=im || !cw_lease_is(&im->lease,v->serial,CW_READABLE))
        return false;
    const cwsi_view *held=&im->source[im->lease.lane].held;
    return v->generation==held->generation && v->texture==held->texture &&
           v->queue==held->queue && v->device==held->device;
}

#if CW_NEPTUNE_BORROW_RT
int cwsi_view_valid(const cwsi_image *im,const cwsi_view *v) {
    return matches(im,v);
}
#endif

int cwsi_commit(cwsi_image *im,const cwsi_view *v,void *cb) {
    return cwsi_commit_notify(im,v,cb,NULL,NULL);
}

int cwsi_commit_notify(cwsi_image *im,const cwsi_view *v,void *cb,
                       cwsi_returned notify,void *user) {
    if (!matches(im,v) || !cwsi_buffer_matches(v->queue,cb)) return CWSI_INVALID;
    stage="metal.commit";
    if (!vkd3d_acquire_vk_queue(im->direct)) return CWSI_ERROR;
    atomic_store_explicit(&im->done,0,memory_order_relaxed);
    int rc=cwsi_lease(&im->lease,CW_SUBMIT,v->serial,0);
    if (rc==CWSI_OK) cwsi_submit(cb,&im->done,notify,user,v->serial);
    vkd3d_release_vk_queue(im->direct);
    return rc;
}

int cwsi_poll(cwsi_image *im,uint64_t n) {
    if (!im || !cw_lease_is(&im->lease,n,CW_READING)) return CWSI_INVALID;
    return cwsi_lease(&im->lease,CW_COLLECT,n,atomic_load_explicit(&im->done,memory_order_acquire));
}

int cwsi_discard_recording(cwsi_image *im,uint64_t n) {
    /* Initial layout tracking can change when recording, before execution. */
    return im ? cwsi_lease(&im->lease,CW_DISCARD,n,0) : CWSI_INVALID;
}

int cwsi_cancel_read(cwsi_image *im,const cwsi_view *v) {
    return matches(im,v) ? cwsi_lease(&im->lease,CW_CANCEL,v->serial,0) : CWSI_INVALID;
}

int cwsi_image_destroy(cwsi_image **ref) {
    if (!ref || !*ref) return CWSI_INVALID;
    cwsi_image *im=*ref;
    if (!cw_lease_idle(&im->lease)) return CWSI_AGAIN;
    im->ctx->images--;
    dispose(im);
    *ref=NULL;
    return CWSI_OK;
}

// FVPROV1 20942 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiMWE5MGZiNDVmMmU3N2ExYTE2MDE2MzliMTdlMjZiZGM5Y2YyZmJmN2EzMjhiZTI4MWM4ZmM3Y2MyOTg1NThlZiIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2UvbmF0aXZlL2dyYXBoaWNzL25lcHR1bmUxMi9zY2Fub3V0LmMifSwic2lnbmF0dXJlcyI6W3sia2V5X2lkIjoiOTllYTYzZWZjY2ZkMGZkYmQ2OGUxNmVkOGYwM2QzMzdmMTVlYzJlNGE2YTNkNjRlMTFkNzE0ZWExZTU0MjUzMyIsInB1YmxpY19rZXlfaGV4IjoiYWRiM2UxN2NkMTJmOTU2ZDAwNzBlMTY2M2Y1MzE1MzdmY2VkZjczMDhkMDE2NThmZWE0NTZmZWVhOGY3ZmJjNSIsInNpZ25hdHVyZV9oZXgiOiIzMjJiZWVhZjJhMzE4NDY2YmI0OWE1YWEwZDZlOTRlZjI4ODdjZDFiNGYxNDBkNmZlMjZiOWNmOTM0ODViYjgxMmIzMWE2NzFlMmJhYTdkZjJiOWE1NWQxZWRiNmM3MzU4ZGI1MWU4Yjg2ZTg2MmQ1ZWQ4MzFjMDkyMzc2OWEwOCJ9XX1d FVPROV1-END
