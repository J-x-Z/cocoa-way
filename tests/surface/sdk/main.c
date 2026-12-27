#include "qa.h"
#include <time.h>

static int order(const void *a, const void *b) {
    uint64_t x = *(const uint64_t *)a, y = *(const uint64_t *)b;
    return (x > y) - (x < y);
}

void compare(const char *name, const char *scope, unsigned ops, void *ctx,
             Step prepare, Trial trial, Step verify) {
    uint64_t times[SIDES][TRIALS];
    for (unsigned i = 0; i < WARM + TRIALS; ++i) {
        if (prepare) prepare(ctx, i);
        for (unsigned j = 0; j < SIDES; ++j) {
            unsigned side = j ^ (i & 1);
            uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
            trial(ctx, side, i);
            uint64_t elapsed = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start;
            if (i >= WARM) times[side][i - WARM] = elapsed;
        }
        if (verify) verify(ctx, i);
    }
    printf("{\"case\":\"%s\",\"scope\":\"%s\",\"warmup\":%u,\"trials\":%u,"
           "\"ops_per_trial\":%u", name, scope, WARM, TRIALS, ops);
    for (unsigned s = 0; s < SIDES; ++s) {
        uint64_t *t = times[s];
        qsort(t, TRIALS, sizeof(*t), order);
        printf(",\"%s_ns\":[%.2f,%.2f,%.2f]", s == SDK ? "sdk" : "native",
               (double)t[(TRIALS * 50 - 1) / 100] / ops,
               (double)t[(TRIALS * 95 - 1) / 100] / ops,
               (double)t[(TRIALS * 99 - 1) / 100] / ops);
    }
}

int main(int argc, char **argv) {
    bool opt_in = argc == CASES + 2 && !strcmp(argv[CASES + 1], "--opt-in");
    CHECK(argc == CASES + 1 || opt_in);
    CHECK(asc_abi() == 1 && atr_abi() == 1 && asurf_abi() == 1 && adelta_abi() == 1);
    Sample samples[CASES] = {0};
    for (unsigned i = 0; i < CASES; ++i) {
        FILE *f = fopen(argv[i + 1], "rb");
        CHECK(f);
        samples[i].size = (uint32_t)fread(samples[i].data, 1, ASC_MAX_BYTES, f);
        CHECK(samples[i].size >= ASC_HEADER && fgetc(f) == EOF && !ferror(f));
        OK(fclose(f));
    }
    receiver(samples, opt_in);
    delta(opt_in);
    return 0;
}
