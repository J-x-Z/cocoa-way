// Native offline check only. No D3D runtime, device, display or simulated timings.
#include "pace.h"
typedef unsigned uint;
#include "marker.hlsl"

// Viewer reference: row-major 4x8 luma values, each sampled inside its cell.
static int decode(const unsigned char cells[32]) {
    unsigned word = 0;
    for (unsigned i = 0; i < 16; ++i) {
        int delta = (int)cells[i] - cells[i + 16];
        if (delta > -128 && delta < 128) return -1;
        if (delta > 0) word |= 1u << i;
    }
    unsigned n = word & 511u;
    if ((word & 0xfc00u) != 0xb400u || n > 300) return -1;
    unsigned parity = 0;
    for (unsigned bits = word & 1023u; bits; bits &= bits - 1) parity ^= 1;
    return parity ? -1 : (int)n;
}

#define CHECK(test) do { if (!(test)) return __LINE__; } while (0)

int main(void) {
    for (int frame = 0; frame <= 300; ++frame) {
        float phase = (float)frame / 960;
        unsigned char cells[32];
        for (int i = 0; i < 32; ++i) {
            int x = 8 + (i % 8) * 6, y = 8 + (i / 8) * 6;
            float value = coast_marker(x + 3.5f, y + 3.5f, phase);
            CHECK(value == 0 || value == 1);
            for (int dy = 0; dy < 6; ++dy)
                for (int dx = 0; dx < 6; ++dx)
                    CHECK(coast_marker(x + dx + 0.5f, y + dy + 0.5f, phase) == value);
            cells[i] = value ? 235 : 16;
        }
        CHECK(coast_marker(7.5f, 8.5f, phase) < 0 && coast_marker(56.5f, 8.5f, phase) < 0);
        CHECK(coast_marker(8.5f, 7.5f, phase) < 0 && coast_marker(8.5f, 32.5f, phase) < 0);
        CHECK(decode(cells) == frame);
        for (int i = 0; i < 32; ++i) {
            cells[i] ^= 255;
            CHECK(decode(cells) == -1);
            cells[i ^ 16] ^= 255;
            CHECK(decode(cells) == -1);
            cells[i ^ 16] ^= 255;
            cells[i] ^= 255;
        }
    }

    const int64_t frequencies[] = {10000000, 24000000, 1000000007};
    for (unsigned i = 0; i < sizeof(frequencies) / sizeof(frequencies[0]); ++i) {
        int64_t hz = frequencies[i];
        CHECK(deadline(0, hz) == 0 && deadline(300, hz) == 10 * hz);
        for (int64_t k = 1; k <= 300; ++k) {
            int64_t t = deadline(k, hz);
            CHECK((t - 1) * 30 < k * hz && k * hz <= t * 30);
            CHECK(next_slot(k - 1, t - 1, hz) == k);
            CHECK(next_slot(k - 1, t, hz) == k + 1);
            CHECK(next_slot(k - 1, t + hz, hz) == k + 31);
        }
    }
    return 0;
}
