// The packed, in-place Abgr8888 branch of prepare_snapshot_pixels in src/render.rs.
#include "cw_abgr.h"
#include <arm_neon.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

enum { MAX_PIXELS = 250 * 250, PAD = 64, SAMPLES = 300, WARMUP = 12 };
_Alignas(64) static uint8_t original[4 * MAX_PIXELS + 3 * PAD];
_Alignas(64) static uint8_t expected[sizeof original], actual[sizeof original];

#define CHECK(expr) do { if (!(expr)) { \
    fprintf(stderr, "line %d: %s\n", __LINE__, #expr); exit(1); \
} } while (0)

// Same AC1 call shape; byte-aligned loads/stores and an independent scalar tail.
static void native(const void *x, const void *y, void *out, uint64_t n) {
    (void)y;
    const uint8_t *src = x;
    uint8_t *dst = out;
    const uint8x16_t order = {2,1,0,3, 6,5,4,7, 10,9,8,11, 14,13,12,15};
    while (n >= 4) {
        vst1q_u8(dst, vqtbl1q_u8(vld1q_u8(src), order));
        src += 16;
        dst += 16;
        n -= 4;
    }
    for (uint64_t i = 0; i < 4 * n; i += 4) {
        uint32_t v;
        memcpy(&v, src + i, 4);
        v = (v & 0xff00ff00u) | ((v & 255u) << 16) | ((v >> 16) & 255u);
        memcpy(dst + i, &v, 4);
    }
}

static void fixture(size_t n, size_t offset) {
    memset(original, 0xa5, sizeof original);
    memset(expected, 0xa5, sizeof expected);
    for (size_t i = 0; i < n; ++i) {
        uint8_t *src = original + PAD + offset + 4 * i;
        uint8_t *dst = expected + PAD + offset + 4 * i;
        // Vary alpha including zero and full, keeping each RGB value premultiplied.
        unsigned a = (i * 73 + 255) & 255;
        src[0] = (i * 31 + 19) % (a + 1);
        src[1] = (i * 37 + 93) % (a + 1);
        src[2] = (i * 89 + 211) % (a + 1);
        src[3] = a;
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = src[3];
    }
}

// A null function denotes the checked bundle entry, not a raw kernel.
static uint64_t measure(ACKernel fn, ACBSession *session, uint8_t *p, size_t n, int batch) {
    int status = 0;
    uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    if (fn) {
        for (int i = 0; i < batch; ++i) fn(p, p, p, n);
    } else {
        for (int i = 0; i < batch; ++i) status |= acb_run(session, p, p, p, n);
    }
    uint64_t end = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    CHECK(status == 0 && end >= start);
    return end - start;
}

static void compare(ACBSession *session, ACKernel kernel, size_t n, int batch) {
    ACKernel paths[] = {native, kernel, NULL};
    const char *names[] = {"c_neon", "ac1", "acb"};
    uint64_t samples[3][SAMPLES];
    // Rotate first position. Input reset and byte oracle are outside the clock.
    for (int k = 0; k < WARMUP + SAMPLES; ++k) {
        for (int i = 0; i < 3; ++i) {
            int path = (k + i) % 3;
            size_t bytes = 2 * PAD + 4 * n;
            memcpy(actual, original, bytes);
            uint64_t ns = measure(paths[path], session, actual + PAD, n, batch);
            CHECK(!memcmp(actual, batch % 2 ? expected : original, bytes));
            if (k >= WARMUP) samples[path][k - WARMUP] = ns;
        }
    }
    printf("{\"pixels\":%zu,\"batch\":%d,\"samples\":{", n, batch);
    for (int i = 0; i < 3; ++i) {
        printf("%s\"%s\":[", i ? "," : "", names[i]);
        for (int k = 0; k < SAMPLES; ++k)
            printf("%s%" PRIu64, k ? "," : "", samples[i][k]);
        printf("]");
    }
    puts("}}");
}

int main(void) {
    CHECK(acx_abi() == 1 && cw_abgr.abi == 1 && cw_abgr.kind == ACD_U32);
    ACBOptions opts = {.budget = 1 << 20, .flags = ACB_CPU_ONLY | ACB_REQUIRE_MATCH};
    for (uint32_t i = 0; i < cw_abgr.count; ++i) {
        const ACBVariant *v = &cw_abgr.variants[i];
        size_t n = v->n;
        CHECK(n && n <= MAX_PIXELS && v->count == 1 && v->steps->domain == ACP_CPU);
        int32_t error = 0;
        ACBSession *session = acb_open(&cw_abgr, n, &opts, &error);
        CHECK(session && !error && acb_selection(session, &error) == (int)i + 1 && !error);
        ACKernel kernel = v->steps->cpu;
        CHECK(kernel && acb_run(session, NULL, NULL, NULL, 0) == 0);
        for (int off = 3; off >= 0; --off) {
            fixture(n, off);
            uint8_t *p = actual + PAD + off;
            memcpy(actual, original, sizeof actual);
            CHECK(acb_run(session, p, p, p, n + 1) == ACX_INVALID);
            CHECK(acb_run(session, p, p, p + 1, n) == ACX_ALIAS);
            CHECK(!memcmp(actual, original, sizeof actual));
            ACKernel paths[] = {native, kernel, NULL};
            for (int j = 0; j < 3; ++j) {
                memcpy(actual, original, sizeof actual);
                measure(paths[j], session, p, n, 1);
                CHECK(!memcmp(actual, expected, sizeof actual));
            }
        }
        if (n == 4096 || n == MAX_PIXELS) {
            const int batches[] = {1, 8, 32, 64};
            for (int b = 0; b < 4; ++b) compare(session, kernel, n, batches[b]);
        } else if (n == 4097) {
            compare(session, kernel, n, 1);
        }
        ACXStats stats;
        CHECK(!acb_stats(session, &stats) && !stats.error && stats.runs >= 4);
        CHECK(stats.commands == 1 && stats.calls == 1 && !stats.dispatches);
        CHECK(!stats.scratch_bytes && !stats.uploaded && !stats.downloaded);
        acb_close(session);
    }
    return 0;
}
