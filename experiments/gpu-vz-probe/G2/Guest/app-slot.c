// Launch only the fixed, offline cube with a fresh CPU-visible staging blob.
// The bridge marks fd 3 close-on-exec before creating the Wayland client.
#define _POSIX_C_SOURCE 200809L
#include <fcntl.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>
#include <drm.h>
#include <virtgpu_drm.h>

#define CHECK(x) do { if (!(x)) { perror("app slot: " #x); return 1; } } while (0)

int main(int argc, char **argv)
{
    if (argc != 3 || (strcmp(argv[1], "640") && strcmp(argv[1], "1920"))) return 2;
    const int hd = !strcmp(argv[1], "1920");
    if (strcmp(argv[2], "96") && !(hd && !strcmp(argv[2], "640"))) return 2;
    const unsigned int size = hd ? 8u << 20 : 1u << 20;
    CHECK(getuid() == 61191 && geteuid() == getuid());
    int fd = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC);
    CHECK(fd >= 0);
    const struct drm_virtgpu_context_set_param params[] = {
        { .param = VIRTGPU_CONTEXT_PARAM_CAPSET_ID, .value = 4 },
        { .param = VIRTGPU_CONTEXT_PARAM_NUM_RINGS, .value = 2 },
    };
    struct drm_virtgpu_context_init init = { .num_params = 2, .ctx_set_params = (uintptr_t)params };
    CHECK(ioctl(fd, DRM_IOCTL_VIRTGPU_CONTEXT_INIT, &init) == 0);
    struct drm_virtgpu_resource_create_blob blob = {
        .blob_mem = VIRTGPU_BLOB_MEM_HOST3D, .blob_flags = VIRTGPU_BLOB_FLAG_USE_MAPPABLE, .size = size,
    };
    CHECK(ioctl(fd, DRM_IOCTL_VIRTGPU_RESOURCE_CREATE_BLOB, &blob) == 0);
    struct drm_virtgpu_map map = { .handle = blob.bo_handle };
    CHECK(ioctl(fd, DRM_IOCTL_VIRTGPU_MAP, &map) == 0 && blob.res_handle && map.offset);
    char resource[32], offset[32];
    snprintf(resource, sizeof(resource), "%" PRIu32, (uint32_t)blob.res_handle);
    snprintf(offset, sizeof(offset), "%" PRIu64, (uint64_t)map.offset);
    if (fd != 3) {
        CHECK(dup2(fd, 3) == 3);
        CHECK(close(fd) == 0);
    }
    CHECK(fcntl(3, F_SETFD, 0) == 0);
    fprintf(stderr, "G2_APP_SLOT resource=%s bytes=%u\n", resource, size);
    char *args[] = { "bridge", "slot-lab", resource, offset, "--hd", "app", "--paced",
                     "/usr/bin/vkcube", "--wsi", "wayland", "--suppress_popups",
                     "--width", argv[1], "--height", hd ? "1080" : "360", "--c", argv[2], NULL };
    if (!hd) memmove(args + 4, args + 5, sizeof(args) - 5 * sizeof(*args));
    execv("./bridge", args);
    perror("app slot: exec bridge");
    return 1;
}
