// Synthetic fixed reports over an actual HVF guest's shared eventq.
// The C reference accepts this single-descriptor test layout only.
#include "AetherInput.h"
#include "Layout.h"
#include "Session.h"
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

enum { owner = 7, reports = 65536 + 4096, warm = 128 };
#define CHECK(x) do { if (!(x)) { fprintf(stderr, "%d: %s\n", __LINE__, #x); return 1; } } while (0)

static int resume(const CWBoard *b, uint32_t reason) {
    CHECK(!hv_vcpu_run(b->cpu));
    CHECK(b->trap->reason == HV_EXIT_REASON_EXCEPTION);
    uint64_t esr = b->trap->exception.syndrome;
    if ((esr >> 26) != 0x16 || (esr & 65535) != reason) {
        fprintf(stderr, "unexpected exit syndrome %" PRIx64 "\n", esr);
        return 1;
    }
    return 0;
}

static AQQueue *open_queue(Ring *r) {
    AQConfig c = {
        .ram = (uint8_t *)r, .bytes = sizeof(*r), .guest = CW_DATA,
        .descriptors = CW_DATA + offsetof(Ring, descriptors),
        .driver = CW_DATA + offsetof(Ring, driver), .device = CW_DATA + offsetof(Ring, device),
        .payload = CW_DATA + offsetof(Ring, data), .payload_bytes = sizeof(r->data),
        .owner = owner, .size = QUEUE_SIZE, .format = AQ_SPLIT, .features = AQ_EVENT_IDX,
    };
    AQQueue *q = NULL;
    if (aq_open(&c, &q)) return NULL;
    return q;
}

static int pressure(void) {
    Ring r = {0};
    AQQueue *q = open_queue(&r);
    CHECK(q);
    CWInput events[] = {{1, 30, 1}, {1, 30, 0}};
    CWDelivery d = cw_input_send(q, owner, events, 2);
    CHECK(!d.delivered && d.status == AQ_EMPTY);
    uint32_t ready = 1;
    CHECK(aq_arm(q, owner, 1, &ready) == 0 && !ready);
    for (int i = 0; i < 3; ++i) {
        r.driver.heads[i] = i;
        r.descriptors[i] = (Descriptor){CW_DATA + offsetof(Ring, data) + i * 8, 8, WRITABLE, 0};
    }
    r.driver.idx = 1;
    CHECK(aq_arm(q, owner, 1, &ready) == 0 && ready);
    d = cw_input_send(q, owner, events, 2);
    CHECK(d.delivered == 1 && d.status == AQ_EMPTY && d.interrupt && r.data[0].value == 1);
    r.descriptors[1].len = 4;
    r.driver.idx = 2;
    d = cw_input_send(q, owner, events + 1, 1);
    CHECK(!d.delivered && d.status == AQ_LENGTH && !r.device.used[1].size);
    r.driver.idx = 3;
    d = cw_input_send(q, owner, events + 1, 1);
    CHECK(d.delivered == 1 && d.status == AQ_OK && r.data[2].type == 1 && !r.data[2].value);
    CHECK(!aq_close(q, owner));
    return 0;
}

static int mixed(void) {
    Ring r = {0};
    AQQueue *q = open_queue(&r);
    CHECK(q);
    CWInput pair[] = {{1, 30, 1}, {1, 30, 0}};
    uint64_t payload = CW_DATA + offsetof(Ring, data);
    r.descriptors[0] = (Descriptor){payload, 8, WRITABLE, 0};
    r.descriptors[1] = (Descriptor){payload + 8, 4, WRITABLE | AQ_NEXT, 2};
    r.descriptors[2] = (Descriptor){payload + 12, 4, WRITABLE, 0};
    r.driver.heads[0] = 0;
    r.driver.heads[1] = 1;
    r.driver.idx = 2;
    CHECK(cw_input_send(q, owner, pair, 0).status == AQ_INVALID);
    CHECK(cw_input_send(q, owner, pair, MAX_BATCH + 1).status == AQ_INVALID);
    CWDelivery d = cw_input_send(q, owner, pair, 2);
    CHECK(d.status == AQ_OK && d.delivered == 2 && d.interrupt);
    CHECK(r.device.idx == 2 && !memcmp(r.data, pair, sizeof(pair)));
    CHECK(r.device.used[0].id == 0 && r.device.used[1].id == 1);
    CHECK(r.device.used[0].size == 8 && r.device.used[1].size == 8);
    // A valid prefix followed by a short buffer must never replay the press.
    r.descriptors[1].flags = WRITABLE;
    r.driver.heads[2] = 0;
    r.driver.heads[3] = 1;
    r.driver.idx = 4;
    r.driver.event = 2;
    d = cw_input_send(q, owner, pair, 2);
    CHECK(d.status == AQ_LENGTH && d.delivered == 1 && d.interrupt && r.device.idx == 4);
    CHECK(r.device.used[2].size == 8 && !r.device.used[3].size);
    r.driver.heads[4] = 0;
    r.driver.idx = 5;
    d = cw_input_send(q, owner, pair + 1, 1);
    CHECK(d.status == AQ_OK && d.delivered == 1 && !d.interrupt);
    CHECK(r.device.idx == 5 && !memcmp(r.data, pair + 1, sizeof(CWInput)));
    CHECK(!aq_close(q, owner));
    return 0;
}

static int reference(Ring *r, uint16_t cursor, const CWInput *data, unsigned count) {
    CHECK((uint16_t)(__atomic_load_n(&r->driver.idx, __ATOMIC_ACQUIRE) - cursor) == count);
    for (unsigned i = 0; i < count; ++i) {
        unsigned slot = (cursor + i) % QUEUE_SIZE;
        unsigned id = r->driver.heads[slot];
        CHECK(id < QUEUE_SIZE);
        Descriptor d = r->descriptors[id];
        CHECK(d.len == 8 && d.flags == WRITABLE);
        CHECK(d.address == CW_DATA + offsetof(Ring, data) + id * 8);
        memcpy(r->data + id, data + i, sizeof(*data));
        r->device.used[slot] = (Completion){id, 8};
    }
    __atomic_store_n(&r->device.idx, (uint16_t)(cursor + count), __ATOMIC_RELEASE);
    __atomic_thread_fence(__ATOMIC_SEQ_CST);
    CHECK((uint16_t)(cursor + count - r->driver.event - 1) < count);
    return 0;
}

static int order(const void *a, const void *b) {
    uint64_t x = *(const uint64_t *)a, y = *(const uint64_t *)b;
    return (x > y) - (x < y);
}

static void percentiles(uint64_t *data, size_t n) {
    qsort(data, n, sizeof(*data), order);
    printf("[%" PRIu64 ",%" PRIu64 ",%" PRIu64 "]", data[(50*n-1)/100],
           data[(95*n-1)/100], data[(99*n-1)/100]);
}

static uint64_t host_ns[reports], cycle_ns[reports];
#if CW_AQ_WRITE_U64
extern CWDelivery cw_input_send_generic(AQQueue *, uint64_t, const CWInput *, uint32_t);
#endif
static const char *const engines[] = {"c-fixed", "aether", "aether-u64"};
static int trial(const CWBoard *b, unsigned batch, int aether, unsigned block) {
    Ring *r = b->ram;
    memset(r, 0, sizeof(*r));
    r->test.iterations = reports / batch;
    r->test.batch = batch;
    AQQueue *q = aether ? open_queue(r) : NULL;
    CHECK(!aether || q);
    CHECK(!resume(b, 0x100));
    unsigned n = 0;
    for (unsigned start = 0; start < reports; start += batch) {
        CWInput input[MAX_BATCH];
        for (unsigned j = 0; j < batch; ++j) {
            unsigned i = start + j;
            if (i & 1) input[j] = (CWInput){0};
            else if ((i & 3) == 0) input[j] = (CWInput){1, 30, !(i & 4)};
            else input[j] = (CWInput){2, !!(i & 4), (i & 4) ? 0u - i : i};
        }
        uint64_t t0 = clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW);
        if (aether) {
            CWDelivery d;
#if CW_AQ_WRITE_U64
            if (aether == 1) d = cw_input_send_generic(q, owner, input, batch);
            else
#endif
                d = cw_input_send(q, owner, input, batch);
            CHECK(d.status == AQ_OK && d.delivered == batch && d.interrupt);
        } else CHECK(!reference(r, (uint16_t)start, input, batch));
        uint64_t t1 = clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW);
        CHECK(!resume(b, start + batch == reports ? 0x101 : 0x100));
        uint64_t t2 = clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW);
        if (start >= warm * batch) {
            host_ns[n] = t1 - t0;
            cycle_ns[n++] = t2 - t0;
        }
    }
    CHECK(r->test.verified == reports && r->device.idx == (uint16_t)reports);
    if (q) {
        AQStats stats;
        CHECK(!aq_stats(q, owner, &stats));
        CHECK(stats.completed == reports && stats.interrupts == reports / batch);
        CHECK(!stats.active && !stats.slots && !aq_close(q, owner));
    }
    printf("{\"engine\":\"%s\",\"block\":%u,\"batch\":%u,\"reports\":%u,\"samples\":%u,"
           "\"device_ns\":", engines[aether], block, batch, reports, n);
    percentiles(host_ns, n);
    printf(",\"cycle_ns\":");
    percentiles(cycle_ns, n);
    puts("}");
    return 0;
}

static int run(const CWBoard *b) {
    unsigned batches[] = {1, 8, 32};
#if CW_AQ_WRITE_U64
    unsigned sequence[] = {0, 1, 2, 2, 1, 0};
    for (unsigned i = 0; i < 3; ++i)
        for (unsigned j = 0; j < 6; ++j)
            CHECK(!trial(b, batches[i], (sequence[j] + i) % 3, j));
#else
    for (unsigned i = 0; i < 3; ++i)
        for (unsigned j = 0; j < 4; ++j)
            CHECK(!trial(b, batches[i], (j == 1 || j == 2) ^ (i & 1), j));
#endif
    return 0;
}

int main(void) {
    CHECK(aq_abi() == 1 && (aq_capabilities() & (AQ_CAP_SPLIT | AQ_CAP_EVENT_IDX)) ==
                            (AQ_CAP_SPLIT | AQ_CAP_EVENT_IDX));
    CHECK(!pressure());
    CHECK(!mixed());
#if CW_AQ_WRITE_U64
    CHECK(aq_capabilities() & AQ_CAP_WRITE_U64);
#endif
    return cw_hvf_session(run);
}
