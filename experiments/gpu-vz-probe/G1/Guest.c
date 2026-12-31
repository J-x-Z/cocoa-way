#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <unistd.h>
#include <xf86drm.h>
#include <xf86drmMode.h>
#include <drm_fourcc.h>

struct buffer {
    struct drm_mode_create_dumb dumb;
    uint32_t fb;
    uint8_t *bytes;
};

static void require(int ok, const char *operation) {
    if (!ok) {
        fprintf(stderr, "G1_DRM_FAIL operation=%s errno=%d message=%s\n", operation, errno, strerror(errno));
        exit(1);
    }
}

static struct buffer make_buffer(int fd, uint32_t width, uint32_t height) {
    struct buffer buffer = {0};
    buffer.dumb.width = width; buffer.dumb.height = height; buffer.dumb.bpp = 32;
    require(drmIoctl(fd, DRM_IOCTL_MODE_CREATE_DUMB, &buffer.dumb) == 0, "create_dumb");
    require(buffer.dumb.pitch >= width * 4 && buffer.dumb.size <= 32 * 1024 * 1024, "dumb_size");
    struct drm_mode_map_dumb mapping = {.handle = buffer.dumb.handle};
    require(drmIoctl(fd, DRM_IOCTL_MODE_MAP_DUMB, &mapping) == 0, "map_dumb");
    buffer.bytes = mmap(NULL, buffer.dumb.size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, (off_t)mapping.offset);
    require(buffer.bytes != MAP_FAILED, "mmap_dumb");
    return buffer;
}

static void destroy_buffer(int fd, struct buffer *buffer) {
    if (buffer->fb) require(drmModeRmFB(fd, buffer->fb) == 0, "remove_fb");
    require(munmap(buffer->bytes, buffer->dumb.size) == 0, "unmap_dumb");
    struct drm_mode_destroy_dumb destroy = {.handle = buffer->dumb.handle};
    require(drmIoctl(fd, DRM_IOCTL_MODE_DESTROY_DUMB, &destroy) == 0, "destroy_dumb");
}

static uint32_t pixel(uint32_t x, uint32_t y, uint32_t seed) {
    return 0xff000000u | (((x * 7 + seed * 31) & 255) << 16)
        | (((y * 11 + seed * 17) & 255) << 8) | ((x ^ y ^ seed) & 255);
}

static void fill(struct buffer *buffer, uint32_t seed, uint32_t x, uint32_t y, uint32_t width, uint32_t height) {
    for (uint32_t row = y; row < y + height; ++row) {
        uint32_t *line = (uint32_t *)(buffer->bytes + row * buffer->dumb.pitch);
        for (uint32_t column = x; column < x + width; ++column) line[column] = pixel(column, row, seed);
    }
}

static void save_expected(struct buffer *buffer, uint32_t width, uint32_t height) {
    char path[128];
    require(snprintf(path, sizeof(path), "/root/g1/expected-%ux%u.raw", width, height) > 0, "expected_path");
    int output = open(path, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0600);
    require(output >= 0, "expected_open");
    for (uint32_t row = 0; row < height; ++row) {
        size_t offset = 0;
        while (offset < (size_t)width * 4) {
            ssize_t count = write(output, buffer->bytes + row * buffer->dumb.pitch + offset, width * 4 - offset);
            if (count < 0 && errno == EINTR) continue;
            require(count > 0, "expected_write"); offset += (size_t)count;
        }
    }
    require(fsync(output) == 0 && close(output) == 0, "expected_close");
}

static drmModeModeInfo select_mode(drmModeConnector *connector, uint32_t width, uint32_t height) {
    for (int index = 0; index < connector->count_modes; ++index) {
        drmModeModeInfo mode = connector->modes[index];
        if (mode.hdisplay == width && mode.vdisplay == height) return mode;
    }
    errno = ENOENT; require(0, "required_mode_missing");
    return (drmModeModeInfo){0};
}

static void run_mode(int fd, uint32_t crtc, uint32_t connector, drmModeModeInfo mode, uint32_t seed) {
    struct buffer buffer = make_buffer(fd, mode.hdisplay, mode.vdisplay);
    fill(&buffer, seed, 0, 0, mode.hdisplay, mode.vdisplay);
    uint32_t handles[4] = {buffer.dumb.handle}, pitches[4] = {buffer.dumb.pitch}, offsets[4] = {0};
    require(drmModeAddFB2(fd, mode.hdisplay, mode.vdisplay, DRM_FORMAT_XRGB8888,
        handles, pitches, offsets, &buffer.fb, 0) == 0, "add_fb2");
    require(drmModeSetCrtc(fd, crtc, buffer.fb, 0, 0, &connector, 1, &mode) == 0, "set_crtc");
    require(drmModeDirtyFB(fd, buffer.fb, NULL, 0) == 0, "dirty_full");
    usleep(400000);
    fill(&buffer, seed + 8, 16, 24, 32, 16);
    drmModeClip clip = {.x1 = 16, .y1 = 24, .x2 = 48, .y2 = 40};
    require(drmModeDirtyFB(fd, buffer.fb, &clip, 1) == 0, "dirty_partial");
    usleep(500000);
    save_expected(&buffer, mode.hdisplay, mode.vdisplay);
    printf("G1_DRM_PATTERN_PASS width=%u height=%u seed=%u partial_seed=%u pitch=%u\n",
        mode.hdisplay, mode.vdisplay, seed, seed + 8, buffer.dumb.pitch);
    if (mode.hdisplay == 800) {
        struct buffer cursor = make_buffer(fd, 64, 64);
        fill(&cursor, 37, 0, 0, 64, 64);
        require(drmModeSetCursor(fd, crtc, cursor.dumb.handle, 64, 64) == 0, "cursor_update");
        require(drmModeMoveCursor(fd, crtc, 41, 37) == 0, "cursor_move");
        usleep(300000);
        require(drmModeSetCursor(fd, crtc, 0, 0, 0) == 0, "cursor_hide");
        destroy_buffer(fd, &cursor);
        printf("G1_DRM_CURSOR_PASS\n");
    }
    require(drmModeSetCrtc(fd, crtc, 0, 0, 0, NULL, 0, NULL) == 0, "disable_scanout");
    destroy_buffer(fd, &buffer);
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    int fd = -1;
    for (int index = 0; index < 16; ++index) {
        char path[64]; snprintf(path, sizeof(path), "/dev/dri/card%d", index);
        int candidate = open(path, O_RDWR | O_CLOEXEC);
        if (candidate < 0) continue;
        drmVersionPtr version = drmGetVersion(candidate);
        int match = version && version->name && strcmp(version->name, "virtio_gpu") == 0;
        if (version) drmFreeVersion(version);
        if (match) { fd = candidate; printf("G1_DRM_DRIVER_PASS node=%s driver=virtio_gpu\n", path); break; }
        close(candidate);
    }
    require(fd >= 0, "stock_virtio_gpu_node");
    uint64_t dumb = 0;
    require(drmGetCap(fd, DRM_CAP_DUMB_BUFFER, &dumb) == 0 && dumb == 1, "dumb_capability");
    require(drmSetMaster(fd) == 0, "drm_master");
    drmModeRes *resources = drmModeGetResources(fd);
    require(resources && resources->count_crtcs > 0, "kms_resources");
    drmModeConnector *connector = NULL;
    uint32_t crtc = 0;
    for (int index = 0; index < resources->count_connectors && !crtc; ++index) {
        drmModeConnector *current = drmModeGetConnector(fd, resources->connectors[index]);
        if (!current) continue;
        if (current->connection == DRM_MODE_CONNECTED && current->count_modes > 0) {
            for (int encoder_index = 0; encoder_index < current->count_encoders && !crtc; ++encoder_index) {
                drmModeEncoder *encoder = drmModeGetEncoder(fd, current->encoders[encoder_index]);
                if (!encoder) continue;
                for (int bit = 0; bit < resources->count_crtcs && bit < 32; ++bit) {
                    if (encoder->possible_crtcs & (1u << bit)) { crtc = resources->crtcs[bit]; break; }
                }
                drmModeFreeEncoder(encoder);
            }
        }
        if (crtc) connector = current; else drmModeFreeConnector(current);
    }
    require(connector && crtc, "connected_scanout");
    drmModeModeInfo small = select_mode(connector, 640, 480), large = select_mode(connector, 800, 600);
    run_mode(fd, crtc, connector->connector_id, small, 11);
    run_mode(fd, crtc, connector->connector_id, large, 23);
    drmModeFreeConnector(connector); drmModeFreeResources(resources);
    require(drmDropMaster(fd) == 0 && close(fd) == 0, "drm_close");
    puts("G1_DRM_ALL_PASS standard_2d_only=1 hardware_vulkan=0");
    return 0;
}
