#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include <xf86drm.h>
#include <xf86drmMode.h>
#include <virtgpu_drm.h>

static void require(int ok, const char *label) {
    if (!ok) { fprintf(stderr, "G2_GPU_CONTRACT_FAIL operation=%s errno=%d\n", label, errno); exit(1); }
}
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int fd = -1;
    for (int index = 0; index < 16; index++) {
        char name[64]; snprintf(name, sizeof(name), "/dev/dri/card%d", index);
        int candidate = open(name, O_RDWR | O_CLOEXEC);
        if (candidate < 0) continue;
        drmVersionPtr version = drmGetVersion(candidate);
        int match = version && version->name && strcmp(version->name, "virtio_gpu") == 0;
        if (version) drmFreeVersion(version);
        if (match) { fd = candidate; break; }
        close(candidate);
    }
    require(fd >= 0, "stock_driver");
    const uint64_t parameters[] = { VIRTGPU_PARAM_3D_FEATURES, VIRTGPU_PARAM_RESOURCE_BLOB,
        VIRTGPU_PARAM_HOST_VISIBLE, VIRTGPU_PARAM_CONTEXT_INIT };
    for (unsigned int index = 0; index < sizeof(parameters) / sizeof(parameters[0]); index++) {
        uint64_t value = 0;
        struct drm_virtgpu_getparam get = { .param = parameters[index], .value = (uintptr_t)&value };
        require(drmIoctl(fd, DRM_IOCTL_VIRTGPU_GETPARAM, &get) == 0 && value == 0, "unadvertised_parameter");
        printf("G2_GPU_GETPARAM param=%llu value=%llu\n", (unsigned long long)parameters[index], (unsigned long long)value);
    }
    struct drm_virtgpu_context_init context = {0};
    errno = 0;
    require(drmIoctl(fd, DRM_IOCTL_VIRTGPU_CONTEXT_INIT, &context) == -1 && errno == EINVAL, "context_init_must_reject");
    for (uint32_t memory = 1; memory <= 3; memory++) {
        struct drm_virtgpu_resource_create_blob blob = { .blob_mem = memory, .blob_flags = VIRTGPU_BLOB_FLAG_USE_MAPPABLE, .size = 4096 };
        errno = 0;
        require(drmIoctl(fd, DRM_IOCTL_VIRTGPU_RESOURCE_CREATE_BLOB, &blob) == -1 && errno == EINVAL, "blob_create_must_reject");
        printf("G2_GPU_BLOB_REJECT_PASS memory=%u errno=%d\n", memory, errno);
    }
    // A positive guest-RAM mmap is explicitly NOT host-visible blob memory.
    struct drm_mode_create_dumb dumb = { .width = 16, .height = 16, .bpp = 32 };
    require(drmIoctl(fd, DRM_IOCTL_MODE_CREATE_DUMB, &dumb) == 0, "dumb_create");
    struct drm_virtgpu_map map = { .handle = dumb.handle };
    require(drmIoctl(fd, DRM_IOCTL_VIRTGPU_MAP, &map) == 0, "stock_map_ioctl");
    void *pointer = mmap(NULL, dumb.size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, (off_t)map.offset);
    require(pointer != MAP_FAILED, "guest_ram_mmap");
    uint32_t *words = pointer;
    for (size_t index = 0; index < dumb.size / 4; index++) words[index] = (uint32_t)index * 1664525u + 1013904223u;
    for (size_t index = 0; index < dumb.size / 4; index++) require(words[index] == (uint32_t)index * 1664525u + 1013904223u, "guest_ram_readback");
    require(munmap(pointer, dumb.size) == 0, "munmap");
    struct drm_mode_destroy_dumb destroy = { .handle = dumb.handle };
    require(drmIoctl(fd, DRM_IOCTL_MODE_DESTROY_DUMB, &destroy) == 0, "dumb_destroy");
    close(fd);
    puts("G2_GPU_CONTRACT_PASS host_visible_blob=false guest_ram_mmap=true gate2_go=false");
    return 0;
}
