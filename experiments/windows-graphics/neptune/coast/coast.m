#include <fcntl.h>
#include <limits.h>
#include <sys/stat.h>
#include <unistd.h>
#include <CommonCrypto/CommonDigest.h>
#include "coast.h"
#include "neptune_hw.h"

static uint32_t word(const uint8_t *p)
{
    uint32_t value;
    memcpy(&value, p, sizeof(value));
    return value;
}

/* Envelope checks only. The two trusted, owner-compiled shaders are not a command stream. */
static bool dxbc(const struct shader *s, uint32_t version)
{
    const uint8_t *p = s->data;
    uint32_t size = s->size;
    if (size < 36 || (size & 3) || memcmp(p, "DXBC", 4) ||
        word(p + 20) != 1 || word(p + 24) != size) return false;
    uint32_t count = word(p + 28);
    if (!count || count > 32 || count > (size - 32) / 4) return false;
    uint32_t starts[32], ends[32];
    bool code = false;
    for (uint32_t i = 0; i < count; ++i) {
        uint32_t off = word(p + 32 + i * 4);
        if ((off & 3) || off < 32 + 4 * count || off > size - 8) return false;
        uint32_t n = word(p + off + 4);
        if (n > size - off - 8) return false;
        starts[i] = off;
        ends[i] = off + 8 + n;
        for (uint32_t j = 0; j < i; ++j)
            if (off < ends[j] && starts[j] < ends[i]) return false;
        if (!memcmp(p + off, "DXIL", 4)) return false;
        if (memcmp(p + off, "SHDR", 4) && memcmp(p + off, "SHEX", 4)) continue;
        if (code || n < 12 || (n & 3) || word(p + off + 8) != version ||
            word(p + off + 12) != n / 4) return false;
        code = true;
    }
    return code;
}

static bool load_shader(struct shader *s, const char *path, const char *profile, uint32_t version)
{
    int fd = open(path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK);
    struct stat st;
    bool ok = fd >= 0 && !fstat(fd, &st) && S_ISREG(st.st_mode) &&
              st.st_size >= 36 && st.st_size <= MAX_CSO;
    if (ok) {
        s->size = (uint32_t)st.st_size;
        size_t pos = 0;
        while (pos < s->size) {
            ssize_t n = read(fd, s->data + pos, s->size - pos);
            if (n <= 0) break;
            pos += (size_t)n;
        }
        uint8_t extra;
        ok = pos == s->size && read(fd, &extra, 1) == 0 && dxbc(s, version);
    }
    if (fd >= 0) close(fd);
    if (!ok) {
        fprintf(stderr, "invalid or unreadable %s DXBC: %s\n", profile, path);
        return false;
    }
    unsigned char digest[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256(s->data, s->size, digest);
    printf("input=%s bytecode=%u sha256=", profile, s->size);
    for (size_t i = 0; i < sizeof(digest); ++i) printf("%02x", digest[i]);
    putchar('\n');
    return true;
}

bool pack_rows(uint8_t *rgba, const void *src, uint32_t pitch, size_t size)
{
    if (!src || pitch < ROW_BYTES || pitch > MAX_PITCH || size < (size_t)pitch * HEIGHT) {
        fprintf(stderr, "invalid staging pitch=%u bytes=%zu\n", pitch, size);
        return false;
    }
    for (unsigned y = 0; y < HEIGHT; ++y)
        memcpy(rgba + y * ROW_BYTES, (const uint8_t *)src + y * pitch, ROW_BYTES);
    return true;
}

static bool save_sample(const char *dir, unsigned frame, const uint8_t *rgba,
                        uint64_t *hash, unsigned *nonuniform)
{
    unsigned different = 0;
    uint64_t h = UINT64_C(14695981039346656037);
    for (unsigned i = 0; i < RGBA_BYTES; i += 4) {
        different += memcmp(rgba + i, rgba, 4) != 0;
        for (unsigned k = 0; k < 4; ++k)
            h = (h ^ rgba[i + k]) * UINT64_C(1099511628211);
    }
    char path[PATH_MAX];
    int len = snprintf(path, sizeof(path), "%s/%u.rgba", dir, frame);
    if (len < 0 || (size_t)len >= sizeof(path)) return false;
    FILE *f = fopen(path, "wbx");
    if (!f) return false;
    bool ok = fwrite(rgba, 1, RGBA_BYTES, f) == RGBA_BYTES;
    if (fclose(f) || !ok) return false;
    printf("pixel=%u hash=%016llx nonuniform=%u\n", frame, (unsigned long long)h, different);
    *hash = h;
    *nonuniform = different;
    return true;
}

static bool validate(const struct backend *api, const struct inputs *in, const char *mode)
{
    struct npt_d3d_library *lib = npt_renderer_get_library();
    struct virgl_renderer_capset_neptune caps = {0};
    if (!lib || lib->backend != NPT_BACKEND_DXMT || !lib->d3d11_module ||
        lib->d3d11_module != lib->dxgi_module || !lib->pfn_D3D11CreateDevice ||
        !lib->pfn_CreateDXGIFactory1 || !lib->pfn_event_create || !lib->pfn_event_close ||
        !lib->pfn_event_dup_fd || npt_get_capset(&caps, 0) != sizeof(caps) ||
        caps.wire_format_version != NPT_PROTOCOL_WIRE_VERSION) {
        fprintf(stderr, "DXMT native backend or Neptune ABI unavailable\n");
        return false;
    }
    char dir[PATH_MAX];
    int len = snprintf(dir, sizeof(dir), COAST_BUILD "/%s-XXXXXX", mode);
    if (len < 0 || (size_t)len >= sizeof(dir) || !mkdtemp(dir)) return false;
    printf("target=offscreen backend=dxmt mode=%s abi=%u output=%s\n", mode, DXN_ABI_VERSION, dir);
    if (fflush(stdout)) return false;

    static uint8_t rgba[RGBA_BYTES];
    uint64_t hashes[SAMPLES];
    unsigned draws = 0, samples = 0;
    const char *reason = "setup_failed";
    if (api->start(in)) {
        reason = "complete";
        for (unsigned i = 0; i < FRAMES; ++i) {
            const FLOAT cb[4] = {1.0f / WIDTH, 1.0f / HEIGHT, (float)(i % PERIOD) / PERIOD,
                                 (float)WIDTH / HEIGHT};
            if (!api->draw(cb)) { reason = "draw_failed"; break; }
            ++draws;
            if (i % EVERY) continue;
            if (samples >= SAMPLES || !api->read(rgba)) { reason = "readback_failed"; break; }
            unsigned different;
            bool saved = save_sample(dir, i, rgba, &hashes[samples], &different);
            ++samples;
            if (!saved || !different) {
                reason = saved ? "uniform_pixels" : "output_failed";
                break;
            }
        }
    }
    if (!api->stop() && !strcmp(reason, "complete")) reason = "teardown_failed";
    if (!strcmp(reason, "complete") && samples == SAMPLES &&
        (hashes[0] == hashes[1] || hashes[0] == hashes[2] || hashes[1] == hashes[2]))
        reason = "repeated_pixels";
    printf("reason=%s draws=%u samples=%u readback_bytes=%u present_calls=0\n",
           reason, draws, samples, RGBA_BYTES * samples);
    return draws == FRAMES && samples == SAMPLES && !strcmp(reason, "complete");
}

int main(int argc, char **argv)
{
    if (argc != 4 || (strcmp(argv[1], "--control") && strcmp(argv[1], "--npt2"))) {
        fprintf(stderr, "usage: coast (--control | --npt2) vs.cso ps.cso\n");
        return 2;
    }
    static struct inputs in;
    printf("scene=coast-v1 arch=arm64 size=%dx%d period=%d frames=%d sync=0 sample_every=%d request=hardware\n",
           WIDTH, HEIGHT, PERIOD, FRAMES, EVERY);
    if (!load_shader(&in.vs, argv[2], "vs_4_0", 0x10040) ||
        !load_shader(&in.ps, argv[3], "ps_4_0", 0x00040)) return 2;
    const char *path = LAB_PATH "/dxmt-build/src/dxmt-native/libdxmt-native.dylib";
    if (setenv("NPT_BACKEND", "dxmt", 1) || setenv("NPT_D3D11_LIBRARY_PATH", path, 1) ||
        setenv("NPT_DXGI_LIBRARY_PATH", path, 1) || setenv("NPT_D3D12_LIBRARY_PATH", path, 1) ||
        setenv("DXMT_LOG_PATH", "none", 1) || setenv("DXMT_SHADER_CACHE", "0", 1)) return 1;
    bool ok = false;
    @autoreleasepool {
        if (npt_renderer_init(0, NULL)) {
            ok = validate(!strcmp(argv[1], "--control") ? &control : &npt2, &in, argv[1] + 2);
            npt_renderer_fini();
        }
    }
    if (ferror(stdout) || fflush(stdout)) ok = false;
    printf("exit=%d\n", !ok);
    return fflush(stdout) || ferror(stdout) || !ok;
}
