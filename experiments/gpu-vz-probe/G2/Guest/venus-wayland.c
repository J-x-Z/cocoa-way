// One offline client, one xdg_toplevel. The optional Host mode adds a bounded
// staging copy: a standard wl_shm file descriptor is local to the Guest.
#define _POSIX_C_SOURCE 200809L
#include <fcntl.h>
#include <linux/input-event-codes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/random.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include <drm.h>
#include <virtgpu_drm.h>
#include <wayland-server.h>
#include "xdg-shell.h"
#include "venus-present.h"

#ifndef G2_SUSTAINED
#define G2_SUSTAINED 0
#endif

#define REQUIRE(x) do { if (!(x)) { fprintf(stderr, "G2_WL_FAIL line=%d %s\n", __LINE__, #x); exit(1); } } while (0)
static struct wl_display *display;
static struct wl_resource *surface, *xdg, *top, *buffer;
// Mesa FIFO plus the diagnostic client's optional wl_surface.frame.
static struct wl_resource *callbacks[2];
static unsigned callback_count;
static uint32_t serial, frames, changes, last_hash;
static uint32_t frame_limit;
static int configured;
static int width = 128, height = 128;
static int drm = -1, channel = -1, input_fd = -1;
static uint8_t *stage;
static size_t bytes, allocated;
static uint64_t marker;
static struct wl_resource *keyboard, *shell;
enum { FIRST_KEY = 9, LAST_KEY = 120, CLOCK_KEYS = G2_SUSTAINED ? 160 : 32,
       KEY_LIMIT = G2_SUSTAINED ? CLOCK_KEYS : LAST_KEY, LIMIT = G2_SUSTAINED ? 1449 : 128 };
// No frame-by-frame serial I/O in the sustained measurement window.
static struct receipt {
    uint32_t stride, format, varied, hash, center, coverage_delta;
    uint64_t commit_ns, copy_ns;
} receipts[LIMIT];
static int timed;
static uint32_t key_serials[KEY_LIMIT + 1], next_pong = FIRST_KEY, key_count;
static uint64_t key_starts[KEY_LIMIT + 1];
static struct key_receipt {
    uint64_t dispatch_ns;
    uint32_t next_frame;
    int before_ack;
} key_receipts[KEY_LIMIT + 1];
static int awaiting_ack, client_closed;
static uint32_t pending_center;
static uint64_t pending_copy_ns;

// Allocate a distinct host-visible resource, not one of the app's swapchain
// images. The guest lab config exposes exactly one virtio GPU render node.
static void start_bridge(void) {
    drm = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC);
    REQUIRE(drm >= 0);
    const struct drm_virtgpu_context_set_param params[] = {
        {.param = VIRTGPU_CONTEXT_PARAM_CAPSET_ID, .value = 4},
        {.param = VIRTGPU_CONTEXT_PARAM_NUM_RINGS, .value = 2},
    };
    struct drm_virtgpu_context_init init = {.num_params = 2, .ctx_set_params = (uintptr_t)params};
    REQUIRE(!ioctl(drm, DRM_IOCTL_VIRTGPU_CONTEXT_INIT, &init));
    bytes = (size_t)width * height * 4;
    allocated = (bytes + 16 + 16383) & ~(size_t)16383;
    struct drm_virtgpu_resource_create_blob blob = {.blob_mem = VIRTGPU_BLOB_MEM_HOST3D,
        .blob_flags = VIRTGPU_BLOB_FLAG_USE_MAPPABLE, .size = allocated};
    REQUIRE(!ioctl(drm, DRM_IOCTL_VIRTGPU_RESOURCE_CREATE_BLOB, &blob));
    struct drm_virtgpu_map map = {.handle = blob.bo_handle};
    REQUIRE(!ioctl(drm, DRM_IOCTL_VIRTGPU_MAP, &map));
    stage = mmap(NULL, allocated, PROT_READ | PROT_WRITE, MAP_SHARED, drm, (off_t)map.offset);
    REQUIRE(stage != MAP_FAILED && blob.res_handle);
    uint32_t nonce;
    REQUIRE(getrandom(&nonce, sizeof(nonce), 0) == sizeof(nonce) && nonce);
    marker = ((uint64_t)nonce << 32) | blob.res_handle;
    memcpy(stage + bytes, &marker, sizeof(marker));
    channel = presentation_socket();
    REQUIRE(channel >= 0);
}

static uint64_t now_ns(void) {
    struct timespec now;
    REQUIRE(!clock_gettime(CLOCK_MONOTONIC, &now));
    return (uint64_t)now.tv_sec * 1000000000 + now.tv_nsec;
}

static struct wl_resource *make(struct wl_client *client, const struct wl_interface *type,
                                int version, uint32_t id, const void *impl) {
    struct wl_resource *resource = wl_resource_create(client, type, version, id);
    REQUIRE(resource);
    wl_resource_set_implementation(resource, impl, NULL, NULL);
    return resource;
}

static void destroy(struct wl_client *c, struct wl_resource *r) { wl_resource_destroy(r); }
static void caption(struct wl_client *c, struct wl_resource *r, const char *text) {}
static void damage(struct wl_client *c, struct wl_resource *r, int32_t x, int32_t y, int32_t w, int32_t h) {}

// Synthetic arrows only on the private socketpair. The following xdg ping
// observes client dispatch, not an application-internal rendering timestamp.
static void new_keyboard(struct wl_client *c, struct wl_resource *r, uint32_t id) {
    REQUIRE(!keyboard);
    keyboard = make(c, &wl_keyboard_interface, 1, id, NULL);
    int fd = open("/dev/null", O_RDONLY | O_CLOEXEC);
    REQUIRE(fd >= 0);
    wl_keyboard_send_keymap(keyboard, WL_KEYBOARD_KEYMAP_FORMAT_NO_KEYMAP, fd, 0);
    close(fd);
}

static void bind_seat(struct wl_client *c, void *data, uint32_t version, uint32_t id) {
    static const struct wl_seat_interface impl = { .get_keyboard = new_keyboard };
    struct wl_resource *seat = make(c, &wl_seat_interface, version, id, &impl);
    wl_seat_send_capabilities(seat, WL_SEAT_CAPABILITY_KEYBOARD);
}

static void arrow(uint32_t key) {
    uint32_t ms = (uint32_t)(now_ns() / 1000000);
    wl_keyboard_send_key(keyboard, wl_display_next_serial(display), ms, key, WL_KEYBOARD_KEY_STATE_PRESSED);
    wl_keyboard_send_key(keyboard, wl_display_next_serial(display), ms, key, WL_KEYBOARD_KEY_STATE_RELEASED);
}

static void prepare_keys(void) {
    REQUIRE(keyboard && shell && surface);
    struct wl_array keys = {0};
    wl_keyboard_send_enter(keyboard, wl_display_next_serial(display), surface, &keys);
    wl_keyboard_send_modifiers(keyboard, wl_display_next_serial(display), 0, 0, 0, 0);
    // Stock Linux vkcube starts at 4 degrees/frame, with 0.2 degree steps.
    // Zero its spin, so movement on the output becomes a visible input probe.
    for (int i = 0; i < 20; ++i) arrow(KEY_LEFT);
}

static uint32_t following(uint32_t seq) {
    ++seq;
    return seq + (!timed && seq <= LAST_KEY && !(seq % 11));
}

static void send_key(uint32_t seq, uint32_t key) {
    // The independent stream can arrive after a release. Its own sequence,
    // not relative ordering across the two sockets, defines keyboard order.
    static uint32_t previous;
    REQUIRE(seq == (previous ? following(previous) : (timed ? 1 : FIRST_KEY)) &&
            (timed ? seq <= CLOCK_KEYS : seq <= frames && seq <= LAST_KEY) &&
            !key_starts[seq] && key == ((key_count & 1) ? KEY_LEFT : KEY_RIGHT));
    previous = seq;
    key_starts[seq] = now_ns();
    ++key_count;
    arrow(key);
    key_serials[seq] = wl_display_next_serial(display);
    xdg_wm_base_send_ping(shell, key_serials[seq]);
}

static void pong(struct wl_client *c, struct wl_resource *r, uint32_t value) {
    REQUIRE(next_pong <= KEY_LIMIT && key_starts[next_pong] && value == key_serials[next_pong]);
    uint64_t delta = now_ns() - key_starts[next_pong];
    if (G2_SUSTAINED) {
        key_receipts[next_pong].dispatch_ns = delta;
        key_receipts[next_pong].next_frame = frames + 1;
    } else printf("G2_WL_PONG key=%u next_frame=%u dispatch_ns=%llu\n",
                  next_pong, frames + 1, (unsigned long long)delta);
    next_pong = following(next_pong);
}

static void frame(struct wl_client *c, struct wl_resource *r, uint32_t id) {
    REQUIRE(callback_count < 2 && !awaiting_ack);
    callbacks[callback_count++] = make(c, &wl_callback_interface, 1, id, NULL);
}

static void detach(struct wl_listener *listener, void *data) {
    wl_list_remove(&listener->link);
    buffer = NULL;
}
static struct wl_listener buffer_gone = { .notify = detach };

static void attach(struct wl_client *c, struct wl_resource *r, struct wl_resource *b, int32_t x, int32_t y) {
    REQUIRE(!buffer && !x && !y);
    if ((buffer = b)) wl_resource_add_destroy_listener(buffer, &buffer_gone);
}

static void finish_frame(void) {
    if (!callback_count) return;
    uint32_t ms = (uint32_t)(now_ns() / 1000000);
    for (unsigned i = 0; i < callback_count; ++i) {
        wl_callback_send_done(callbacks[i], ms);
        wl_resource_destroy(callbacks[i]);
    }
    callback_count = 0;
}

// Two nonblocking streams share a single Wayland event loop. Neither an
// incomplete vsock record nor a busy drawable may stall client dispatch.
struct record_reader {
    uint32_t words[5];
    size_t used;
    struct wl_event_source *source;
};
static struct record_reader keys, releases;

static int read_record(int fd, uint32_t mask, void *data) {
    struct record_reader *reader = data;
    uint32_t *msg = reader->words;
    REQUIRE(!(mask & WL_EVENT_ERROR));
    ssize_t n = recv(fd, (uint8_t *)msg + reader->used, sizeof(reader->words) - reader->used, MSG_DONTWAIT);
    if (n < 0 && (errno == EAGAIN || errno == EINTR)) return 0;
    REQUIRE(n > 0);
    reader->used += (size_t)n;
    if (reader->used != sizeof(reader->words)) return 0;
    reader->used = 0;
    if (reader == &keys) {
        REQUIRE(!client_closed && msg[0] == INPUT_MAGIC && msg[2] == (uint32_t)marker &&
                msg[3] == (uint32_t)(marker >> 32));
        send_key(msg[1], msg[4]);
        wl_display_flush_clients(display);
        // Echo only after enqueueing the complete press/release pair. This
        // bounds dispatch to the seat; a pong and new pixels are separate.
        REQUIRE(send(fd, msg, sizeof(reader->words), MSG_DONTWAIT | MSG_NOSIGNAL) ==
                (ssize_t)sizeof(reader->words));
        int before_ack = awaiting_ack && (timed || msg[1] == frames);
        if (G2_SUSTAINED) key_receipts[msg[1]].before_ack = before_ack;
        else printf("G2_WL_INPUT key=%u before_ack=%d queued_ns=%llu\n", msg[1],
                    before_ack, (unsigned long long)key_starts[msg[1]]);
    } else {
        REQUIRE(awaiting_ack && msg[0] == PRESENT_MAGIC && msg[1] == frames &&
                !msg[2] && !msg[3] && !msg[4]);
        awaiting_ack = 0;
        if (G2_SUSTAINED) {
            receipts[frames - 1].center = pending_center;
            receipts[frames - 1].copy_ns = pending_copy_ns;
        } else printf("G2_WL_ACK sequence=%u center=%u copy_ns=%llu\n",
                      frames, pending_center, (unsigned long long)pending_copy_ns);
        if (client_closed) wl_display_terminate(display);
        else finish_frame();
    }
    return 0;
}

static void sample(void) {
    uint64_t commit_ns = now_ns();
    struct wl_shm_buffer *shm = wl_shm_buffer_get(buffer);
    REQUIRE(shm && configured && !awaiting_ack && frames < frame_limit);
    int w = wl_shm_buffer_get_width(shm), h = wl_shm_buffer_get_height(shm);
    int stride = wl_shm_buffer_get_stride(shm);
    uint32_t format = wl_shm_buffer_get_format(shm);
    REQUIRE(w == width && h == height && stride >= w * 4 && stride <= 8192 && !(stride % 4));
    REQUIRE(format == WL_SHM_FORMAT_XRGB8888 || format == WL_SHM_FORMAT_ARGB8888);
    wl_shm_buffer_begin_access(shm);
    const uint8_t *pixels = wl_shm_buffer_get_data(shm);
    uint64_t copy_ns = 0;
    uint32_t center = 2166136261u;
    if (stage) {
        uint64_t start = now_ns();
        for (int y = 0; y < h; ++y)
            memcpy(stage + y * w * 4, pixels + y * stride, (size_t)w * 4);
        copy_ns = now_ns() - start;
        // Release the Host to render before the full diagnostic pixel walk.
        // The wl_shm source remains owned until the walk is complete; the
        // staging slot is read-only until Metal acknowledges this sequence.
        // A stationary silhouette at one scanline can hide visible rotation.
        // Match the nine spaced drawable rows sampled by the Metal Host.
        for (int line = 4; line <= 12; ++line) {
            const uint8_t *row = pixels + (line * h / 16) * stride;
            for (int x = 0; x < w; ++x) {
                uint32_t rgb;
                memcpy(&rgb, row + x * 4, sizeof(rgb));
                center = (center ^ (rgb & 0xffffff)) * 16777619u;
            }
        }
        const uint32_t meta[] = {frames + 1, center};
        memcpy(stage + bytes + 8, meta, sizeof(meta));
        REQUIRE(publish_frame(channel, frames + 1, marker));
    }
    static uint8_t coverage[G2_SUSTAINED ? 1920 * 1080 : 1];
    uint32_t hash = 2166136261u, first = 0, varied = 0, coverage_delta = 0;
    if (G2_SUSTAINED) REQUIRE(w == 1920 && h == 1080);
    for (int y = 0; y < h; ++y) {
        const uint8_t *row = pixels + stride * y;
        for (int x = 0; x < w; ++x) {
            uint32_t rgb;
            memcpy(&rgb, row + x * 4, sizeof(rgb));
            rgb &= 0x00ffffff;
            if (x == 0 && y == 0) first = rgb;
            varied += rgb != first;
            if (G2_SUSTAINED) {
                size_t offset = (size_t)y * w + x;
                uint8_t occupied = rgb != first;
                coverage_delta += occupied != coverage[offset];
                coverage[offset] = occupied;
            }
            hash = (hash ^ rgb) * 16777619u;
        }
    }
    wl_shm_buffer_end_access(shm);
    if (G2_SUSTAINED) {
        receipts[frames] = (struct receipt){ .stride = stride, .format = format, .varied = varied,
                                           .hash = hash, .commit_ns = commit_ns, .coverage_delta = coverage_delta };
    } else printf("G2_WL_FRAME index=%u width=%d height=%d stride=%d format=%u non_background=%u rgb=%08x commit_ns=%llu\n",
                  frames, w, h, stride, format, varied, hash, (unsigned long long)commit_ns);
    REQUIRE(varied > 64);
    if (frames && hash != last_hash) ++changes;
    last_hash = hash;
    ++frames;
    wl_buffer_send_release(buffer);
    detach(&buffer_gone, NULL);
    if (input_fd >= 0) {
        pending_center = center;
        pending_copy_ns = copy_ns;
        awaiting_ack = 1;
        if (frames == 1) prepare_keys();
    } else if (stage) {
        uint32_t response[5];
        REQUIRE(receive_ack(channel, frames, response));
        if (frames == 1) prepare_keys();
        if (timed ? response[4] != 0 : frames >= FIRST_KEY && frames <= LAST_KEY && frames % 11)
            send_key(response[4], (key_count & 1) ? KEY_LEFT : KEY_RIGHT);
        else REQUIRE(!response[4]);
        printf("G2_WL_ACK sequence=%u center=%u copy_ns=%llu\n",
               frames, center, (unsigned long long)copy_ns);
    }
}

static void commit(struct wl_client *c, struct wl_resource *r) {
    if (!serial) {
        REQUIRE(top && !buffer);
        struct wl_array states = {0};
        serial = wl_display_next_serial(display);
        xdg_toplevel_send_configure(top, width, height, &states);
        xdg_surface_send_configure(xdg, serial);
    }
    if (buffer) sample();
    if (!awaiting_ack) finish_frame();
}

static void new_surface(struct wl_client *c, struct wl_resource *r, uint32_t id) {
    static const struct wl_surface_interface impl = {
        .destroy = destroy, .frame = frame, .commit = commit, .attach = attach,
        .damage = damage, .damage_buffer = damage,
    };
    REQUIRE(!surface);
    surface = make(c, &wl_surface_interface, wl_resource_get_version(r), id, &impl);
}

static void new_top(struct wl_client *c, struct wl_resource *r, uint32_t id) {
    static const struct xdg_toplevel_interface impl = {
        .destroy = destroy, .set_title = caption, .set_app_id = caption,
    };
    REQUIRE(!top);
    top = make(c, &xdg_toplevel_interface, 1, id, &impl);
}

static void ack(struct wl_client *c, struct wl_resource *r, uint32_t value) {
    REQUIRE(serial && value == serial && !configured);
    configured = 1;
    puts("G2_WL_CONFIGURE ack=1");
}

static void role(struct wl_client *c, struct wl_resource *r, uint32_t id, struct wl_resource *s) {
    static const struct xdg_surface_interface impl = {
        .destroy = destroy, .get_toplevel = new_top, .ack_configure = ack,
    };
    REQUIRE(!xdg && s == surface);
    xdg = make(c, &xdg_surface_interface, 1, id, &impl);
}

static void bind_shell(struct wl_client *c, void *data, uint32_t version, uint32_t id) {
    static const struct xdg_wm_base_interface impl = { .destroy = destroy, .get_xdg_surface = role, .pong = pong };
    REQUIRE(!shell);
    shell = make(c, &xdg_wm_base_interface, version, id, &impl);
}

static void bind_compositor(struct wl_client *c, void *data, uint32_t version, uint32_t id) {
    static const struct wl_compositor_interface impl = { .create_surface = new_surface };
    make(c, &wl_compositor_interface, version, id, &impl);
}

static void done(struct wl_listener *listener, void *data) {
    client_closed = 1;
    callback_count = 0;
    if (!awaiting_ack) wl_display_terminate(display);
}

int main(int argc, char **argv) {
    REQUIRE(argc == 3);
    int layer = !strcmp(argv[2], "trace") || !strcmp(argv[2], "pace");
    timed = layer || !strcmp(argv[2], "clock") || !strcmp(argv[2], "split-clock");
    REQUIRE(timed || !strcmp(argv[2], "guest") || !strcmp(argv[2], "bridge") || !strcmp(argv[2], "input"));
    if (timed) next_pong = 1;
    REQUIRE(!G2_SUSTAINED || (layer && !strcmp(argv[1], "1080")));
    frame_limit = !strcmp(argv[2], "guest") ? 8 : LIMIT;
    if (!strcmp(argv[1], "720")) { width = 1280; height = 720; }
    else if (!strcmp(argv[1], "1080")) { width = 1920; height = 1080; }
    else REQUIRE(!strcmp(argv[1], "small"));
    int fd[2], status;
    REQUIRE(socketpair(AF_UNIX, SOCK_STREAM, 0, fd) == 0);
    pid_t child = fork();
    REQUIRE(child >= 0);
    if (!child) {
        close(fd[0]);
        char socket[32], w[16], h[16], count[16];
        snprintf(socket, sizeof(socket), "%d", fd[1]);
        snprintf(w, sizeof(w), "%d", width);
        snprintf(h, sizeof(h), "%d", height);
        snprintf(count, sizeof(count), "%u", frame_limit);
        REQUIRE(!setenv("WAYLAND_SOCKET", socket, 1));
        if (layer) {
            REQUIRE(!setenv("VK_LAYER_PATH", "/run/g2-icd", 1));
            REQUIRE(!setenv("VK_INSTANCE_LAYERS", "VK_LAYER_G2_pacing", 1));
            REQUIRE(!setenv("G2_PACING", argv[2], 1));
        }
        execl("/usr/bin/vkcube", "vkcube", "--wsi", "wayland", "--suppress_popups",
              "--width", w, "--height", h, "--c", count, (char *)NULL);
        _exit(127);
    }
    close(fd[1]);
    if (frame_limit == LIMIT) start_bridge();
    display = wl_display_create();
    REQUIRE(display && !wl_display_init_shm(display));
    if (layer || !strcmp(argv[2], "input") || !strcmp(argv[2], "split-clock")) {
        input_fd = lab_socket(INPUT_PORT);
        REQUIRE(input_fd >= 0);
        struct wl_event_loop *loop = wl_display_get_event_loop(display);
        keys.source = wl_event_loop_add_fd(loop, input_fd, WL_EVENT_READABLE, read_record, &keys);
        releases.source = wl_event_loop_add_fd(loop, channel, WL_EVENT_READABLE, read_record, &releases);
        REQUIRE(keys.source && releases.source);
    }
    REQUIRE(wl_global_create(display, &wl_compositor_interface, 4, NULL, bind_compositor));
    REQUIRE(wl_global_create(display, &xdg_wm_base_interface, 1, NULL, bind_shell));
    if (stage) REQUIRE(wl_global_create(display, &wl_seat_interface, 1, NULL, bind_seat));
    struct wl_client *client = wl_client_create(display, fd[0]);
    REQUIRE(client);
    struct wl_listener disconnected = { .notify = done };
    wl_client_add_destroy_listener(client, &disconnected);
    wl_display_run(display);
    if (input_fd >= 0) {
        REQUIRE(!awaiting_ack && !keys.used && !releases.used);
        wl_event_source_remove(keys.source);
        wl_event_source_remove(releases.source);
        REQUIRE(!close(input_fd));
    }
    wl_display_destroy(display);
    if (stage) {
        REQUIRE(!close(channel));
        REQUIRE(!munmap(stage, allocated));
        REQUIRE(!close(drm));
    }
    REQUIRE(waitpid(child, &status, 0) == child);
    if (G2_SUSTAINED) {
        // Never let a serial console write block the measured input path.
        REQUIRE(timed && key_count == CLOCK_KEYS && next_pong == CLOCK_KEYS + 1);
        for (unsigned i = 1; i <= key_count; ++i) {
            struct key_receipt k = key_receipts[i];
            printf("G2_WL_INPUT key=%u before_ack=%d queued_ns=%llu\n", i, k.before_ack,
                   (unsigned long long)key_starts[i]);
            printf("G2_WL_PONG key=%u next_frame=%u dispatch_ns=%llu\n", i, k.next_frame,
                   (unsigned long long)k.dispatch_ns);
        }
        printf("G2_WLS_SIZE %d %d\n", width, height);
        for (unsigned i = 0; i < frames; ++i) {
            struct receipt s = receipts[i];
            printf("%s%u:%u:%u:%u:%08x:%llu:%u:%llu:%u%s", i % 6 ? " " : "G2_WLS ", i,
                   s.stride, s.format, s.varied, s.hash, (unsigned long long)s.commit_ns,
                   s.center, (unsigned long long)s.copy_ns, s.coverage_delta,
                   i % 6 == 5 || i + 1 == frames ? "\n" : "");
        }
    }
    printf("G2_WL_RESULT status=%d frames=%u changes=%u\n", status, frames, changes);
    REQUIRE(WIFEXITED(status) && !WEXITSTATUS(status) && frames == frame_limit);
    if (channel >= 0) REQUIRE(next_pong == (timed ? CLOCK_KEYS : LAST_KEY) + 1 &&
                              key_count == (timed ? CLOCK_KEYS : 102) && changes >= key_count / 2);
    else REQUIRE(changes == frames - 1);
    return 0;
}
