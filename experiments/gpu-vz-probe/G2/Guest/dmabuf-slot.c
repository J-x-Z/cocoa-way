// Single-attachment guest probe. Only a complete matching echo releases the slot.
#define _GNU_SOURCE
#include <endian.h>
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <poll.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>
#include <linux/dma-buf.h>
#include <linux/vm_sockets.h>
#include <drm.h>
#include <virtgpu_drm.h>

enum { WIDTH = 640, HEIGHT = 360, STRIDE = 2560, SLOT_BYTES = 1 << 20,
       FRAMES = 200, WARMUP = 20, SAMPLES = FRAMES - WARMUP };
_Static_assert(STRIDE == WIDTH * sizeof(uint32_t) && HEIGHT * STRIDE <= SLOT_BYTES, "slot layout");

static uint64_t now_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts)) { perror("clock_gettime"); exit(1); }
    return (uint64_t)ts.tv_sec * 1000000000u + ts.tv_nsec;
}

static int wait_for(int fd, short events, uint64_t deadline) {
    struct pollfd p = { .fd = fd, .events = events };
    for (;;) {
        uint64_t now = now_ns();
        if (now >= deadline) { errno = ETIMEDOUT; return -1; }
        int rc = poll(&p, 1, (int)((deadline - now + 999999) / 1000000));
        if (rc > 0) return 0; // Let SO_ERROR, send or recv report any hangup.
        if (rc < 0 && errno != EINTR) return -1;
    }
}

static int connect_host(int fd) {
    struct sockaddr_vm host = { .svm_family = AF_VSOCK, .svm_cid = 2, .svm_port = 5072 };
    if (!connect(fd, (struct sockaddr *)&host, sizeof(host))) return 0;
    if (errno != EINPROGRESS || wait_for(fd, POLLOUT, now_ns() + 3000000000ull)) return -1;
    int error = 0;
    socklen_t len = sizeof(error);
    if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &error, &len)) return -1;
    if (error) { errno = error; return -1; }
    return 0;
}

static int transfer(int fd, void *buf, size_t len, int sending, uint64_t deadline) {
    unsigned char *p = buf;
    while (len) {
        if (now_ns() >= deadline) { errno = ETIMEDOUT; return -1; }
        ssize_t n = sending ? send(fd, p, len, MSG_NOSIGNAL) : recv(fd, p, len, 0);
        if (n > 0) { p += n; len -= (size_t)n; continue; }
        if (!n) { errno = ECONNRESET; return -1; }
        if (errno == EINTR) continue;
        if (errno != EAGAIN && errno != EWOULDBLOCK) return -1;
        if (wait_for(fd, sending ? POLLOUT : POLLIN, deadline)) return -1;
    }
    return 0;
}

static int sync_write(int fd, uint64_t phase) {
    struct dma_buf_sync sync = { .flags = DMA_BUF_SYNC_WRITE | phase };
    uint64_t deadline = now_ns() + 1000000000u;
    while (ioctl(fd, DMA_BUF_IOCTL_SYNC, &sync)) {
        if (errno != EAGAIN && errno != EINTR) return -1;
        if (now_ns() >= deadline) { errno = ETIMEDOUT; return -1; }
    }
    return 0;
}

static void *map_slot(int drm, uint32_t handle, int *prime_fd) {
    struct drm_prime_handle prime = { .handle = handle, .flags = DRM_RDWR | DRM_CLOEXEC, .fd = -1 };
    void *pixels = MAP_FAILED;
    const char *stage = "prime_handle_to_fd";
    if (ioctl(drm, DRM_IOCTL_PRIME_HANDLE_TO_FD, &prime)) goto fallback;
    stage = "prime_mmap";
    pixels = mmap(NULL, SLOT_BYTES, PROT_READ | PROT_WRITE, MAP_SHARED, prime.fd, 0);
    if (pixels == MAP_FAILED) goto fallback;

    // Preflight both halves without touching any pixel, before fixing the wire mode.
    stage = "prime_sync_start";
    if (sync_write(prime.fd, DMA_BUF_SYNC_START)) goto fallback;
    stage = "prime_sync_end";
    if (sync_write(prime.fd, DMA_BUF_SYNC_END)) goto fallback;
    *prime_fd = prime.fd;
    return pixels;

fallback:
    printf("G2_DMABUF_SLOT_FALLBACK stage=%s errno=%d mode=0 path=DRMMAP before_write=1\n", stage, errno);
    if (pixels != MAP_FAILED) munmap(pixels, SLOT_BYTES);
    if (prime.fd >= 0) close(prime.fd);
    struct drm_virtgpu_map map = { .handle = handle };
    if (ioctl(drm, DRM_IOCTL_VIRTGPU_MAP, &map)) return MAP_FAILED;
    if (!map.offset || map.offset > INT64_MAX) { errno = EINVAL; return MAP_FAILED; }
    return mmap(NULL, SLOT_BYTES, PROT_READ | PROT_WRITE, MAP_SHARED, drm, (off_t)map.offset);
}

static void fill(uint32_t *pixels, uint32_t serial) {
    atomic_thread_fence(memory_order_seq_cst);
    for (uint32_t y = 0; y < HEIGHT; y++) {
        uint32_t *row = pixels + y * (STRIDE / 4);
        uint32_t base = (serial * 0x9e3779b9u) ^ (y * 0x00010101u);
        for (uint32_t x = 0; x < WIDTH; x++)
            row[x] = htole32(base ^ (x * 0x01010101u));
    }
    atomic_thread_fence(memory_order_seq_cst);
}

static int exchange(int fd, uint32_t resource, uint32_t serial, uint32_t mode, uint64_t deadline) {
    uint32_t packet[4] = { htole32(0x31425743u), htole32(resource), htole32(serial), htole32(mode) };
    uint32_t echo[4];
    if (transfer(fd, packet, sizeof(packet), 1, deadline) ||
        transfer(fd, echo, sizeof(echo), 0, deadline)) return -1;
    if (memcmp(packet, echo, sizeof(packet))) { errno = EPROTO; return -1; }
    return 0;
}

static int compare_ns(const void *a, const void *b) {
    uint64_t x = *(const uint64_t *)a, y = *(const uint64_t *)b;
    return (x > y) - (x < y);
}

static void print_ns(const char *name, uint64_t *ns, unsigned count) {
    qsort(ns, count, sizeof(*ns), compare_ns);
    uint64_t median = (ns[(count - 1) / 2] + ns[count / 2]) / 2;
    printf(" %s_p50_ns=%" PRIu64 " %s_p95_ns=%" PRIu64 " %s_p99_ns=%" PRIu64,
           name, median, name, ns[(count * 95 + 99) / 100 - 1], name, ns[(count * 99 + 99) / 100 - 1]);
}

static int run_frames(int sock, uint32_t resource, int prime_fd, uint32_t *pixels) {
    const uint32_t mode = prime_fd >= 0;
    uint64_t cpu[SAMPLES], rtt[SAMPLES];
    unsigned completed = 0, count = 0;
    const char *stage = "connect";
    if (connect_host(sock)) goto done;
    for (uint32_t serial = 1; serial <= FRAMES; serial++) {
        stage = "sync_start";
        if (mode && sync_write(prime_fd, DMA_BUF_SYNC_START)) break;
        uint64_t begin = now_ns();
        fill(pixels, serial);
        uint64_t filled = now_ns();
        stage = "sync_end";
        if (mode && sync_write(prime_fd, DMA_BUF_SYNC_END)) break;
        stage = "echo";
        uint64_t sent = now_ns();
        if (exchange(sock, resource, serial, mode, sent + 2000000000u)) break;
        uint64_t ack = now_ns();
        completed = serial;
        if (serial > WARMUP) {
            cpu[count] = filled - begin;
            rtt[count++] = ack - sent;
        }
    }
done:
    if (completed != FRAMES)
        printf("G2_DMABUF_SLOT_ERROR stage=%s serial=%u errno=%d\n", stage, completed + 1, errno);
    printf("G2_DMABUF_SLOT_SUMMARY completed=%u mode=%u path=%s resource=%u warmup=%u samples=%u",
           completed, mode, mode ? "PRIME_SYNC" : "DRMMAP", resource, WARMUP, count);
    if (count) {
        print_ns("fill", cpu, count);
        print_ns("rtt", rtt, count);
    }
    putchar('\n');
    return completed != FRAMES;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (getuid() != 61191 || geteuid() != 61191) {
        puts("G2_DMABUF_SLOT_ERROR stage=uid");
        return 2;
    }
    int rc = 1, prime_fd = -1, sock = -1;
    void *pixels = MAP_FAILED;
    const struct drm_virtgpu_context_set_param params[] = {
        { .param = VIRTGPU_CONTEXT_PARAM_CAPSET_ID, .value = 4 },
        { .param = VIRTGPU_CONTEXT_PARAM_NUM_RINGS, .value = 2 },
    };
    struct drm_virtgpu_context_init init = { .num_params = 2, .ctx_set_params = (uintptr_t)params };
    struct drm_virtgpu_resource_create_blob blob = {
        .blob_mem = VIRTGPU_BLOB_MEM_HOST3D, .blob_flags = VIRTGPU_BLOB_FLAG_USE_MAPPABLE,
        .blob_id = 0, .size = SLOT_BYTES,
    };
    const char *stage = "renderD128";
    int drm = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC);
    if (drm < 0) goto done;
    stage = "context_init";
    if (ioctl(drm, DRM_IOCTL_VIRTGPU_CONTEXT_INIT, &init)) goto done;
    stage = "create_blob";
    if (ioctl(drm, DRM_IOCTL_VIRTGPU_RESOURCE_CREATE_BLOB, &blob)) goto done;
    if (!blob.bo_handle || !blob.res_handle) { errno = EPROTO; goto done; }
    stage = "drm_map";
    pixels = map_slot(drm, blob.bo_handle, &prime_fd);
    if (pixels == MAP_FAILED) goto done;
    stage = "vsock";
    sock = socket(AF_VSOCK, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
    if (sock < 0) goto done;
    stage = NULL;
    rc = run_frames(sock, blob.res_handle, prime_fd, pixels);
done:
    if (stage) printf("G2_DMABUF_SLOT_ERROR stage=%s errno=%d completed=0\n", stage, errno);
    if (sock >= 0) close(sock);
    if (pixels != MAP_FAILED) munmap(pixels, SLOT_BYTES);
    if (prime_fd >= 0) close(prime_fd);
    if (drm >= 0) close(drm); // Last DRM file reference releases the GEM handle and context.
    return rc;
}
