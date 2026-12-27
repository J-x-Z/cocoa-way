#include "Session.h"
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

enum { samples = 8192, warmup = 256 };
static uint64_t latency[samples];
static int order(const void *a, const void *b) {
    uint64_t x = *(const uint64_t *)a, y = *(const uint64_t *)b;
    return (x > y) - (x < y);
}

static size_t page;
static int run(const CWBoard *board) {
    page = board->bytes;
    _Atomic uint32_t *box = board->ram;
    const hv_vcpu_exit_t *trap = board->trap;
    for (uint32_t i = 0; i < warmup + samples; ++i) {
        uint64_t start = clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW);
        atomic_store_explicit(&box[0], i, memory_order_release);
        if (hv_vcpu_run(board->cpu)) return EXIT_FAILURE;
        if (trap->reason != HV_EXIT_REASON_EXCEPTION ||
            (trap->exception.syndrome >> 26) != 0x16 ||
            (trap->exception.syndrome & 0xffff) != 0x4357 ||
            atomic_load_explicit(&box[1], memory_order_acquire) != i + 1) {
            fprintf(stderr, "Unexpected guest result at %u: exit %u, syndrome 0x%llx\n",
                i, trap->reason, (unsigned long long)trap->exception.syndrome);
            return EXIT_FAILURE;
        }
        if (i >= warmup) latency[i - warmup] = clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW) - start;
    }
    return EXIT_SUCCESS;
}

int main(void) {
    int status = cw_hvf_session(run);
    if (status == EXIT_SUCCESS) {
        qsort(latency, samples, sizeof(uint64_t), order);
        printf("{\"schema\":\"cw.hvf.mailbox.v1\",\"cpu\":\"arm64\",\"gic\":3,"
               "\"mapping_bytes\":%zu,\"warmup\":%u,\"samples\":%u,"
               "\"p50_ns\":%llu,\"p95_ns\":%llu,\"p99_ns\":%llu}\n",
               page, warmup, samples, latency[(samples*50-1)/100],
               latency[(samples*95-1)/100], latency[(samples*99-1)/100]);
    }
    return status;
}
