/* One sealed boot per invocation. Only host endpoints and observed depths cross stdin. */
#include <asys_profile.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(test) do { if (!(test)) { \
    fprintf(stderr, "AVP line %d: %s\n", __LINE__, #test); exit(1); \
} } while (0)

enum { BATCH = 64, EVENTS = 6 * KEYS, HEADER = 8 + sizeof(AVPStats) };
enum { AT_READY = 1, AT_CALLBACK, DISPATCH, RESPONSE, METAL, DRAWABLE };
_Static_assert(AVP_ABI == 1 && sizeof(AVPEvent) == 48 && HEADER == 200, "AVP1 layout");
_Static_assert(EVENTS >= 2 && EVENTS <= AVP_MAX_EVENTS, "bounded replay");

static AVPEvent events[EVENTS];
static uint8_t stream[sizeof events + ((EVENTS + BATCH - 1) / BATCH) * HEADER];

static void read_keys(void) {
    uint64_t last = 0;
    for (unsigned i = 0; i < KEYS; i++) {
        /* ready, sent, receipt, callback, present, pending at ready, older at callback */
        uint64_t t[7], key = i + 1;
        CHECK(fread(t, sizeof t, 1, stdin) == 1);
        CHECK(last < t[0] && t[0] <= t[1] && t[1] < t[2] && t[2] < t[3] && t[3] < t[4]);
        CHECK(t[5] <= FRAMES && t[6] <= FRAMES);
        last = t[4];
        AVPEvent *e = events + i * 6;
        e[0] = (AVPEvent){t[0], key, t[5], 0, AVP_QUEUE_DEPTH, AT_READY, 0, 0};
        e[1] = (AVPEvent){t[1], key, 0, t[1]-t[0], AVP_DEVICE_LATENCY, DISPATCH, 0, 0};
        e[2] = (AVPEvent){t[2], key, 0, t[2]-t[1], AVP_DEVICE_LATENCY, RESPONSE, 0, 0};
        e[3] = (AVPEvent){t[3], key, 0, t[3]-t[2], AVP_DEVICE_LATENCY, METAL, 0, 0};
        e[4] = (AVPEvent){t[3], key, t[6], 0, AVP_QUEUE_DEPTH, AT_CALLBACK, 0, 0};
        e[5] = (AVPEvent){t[4], key, 0, t[4]-t[3], AVP_DEVICE_LATENCY, DRAWABLE, 0, 0};
    }
    CHECK(getchar() == EOF && !ferror(stdin));
}

static AVPReport analyze(uint64_t workload, int pressure) {
    /* The pressure control replays only the first two actual records without draining. */
    unsigned capacity = pressure ? 1 : BATCH, count = pressure ? 2 : EVENTS;
    AVPCollector *c = avp_new(workload, AVP_EXTERNAL, 1, capacity);
    CHECK(c);
    size_t used = 0;
    unsigned queued = 0, drained = 0, drops = 0;
    for (unsigned i = 0; i < count; i++) {
        int status = avp_record(c, &events[i]);
        if (status == AVP_DROPPED) {
            CHECK(pressure && i == 1);
            drops++;
        } else {
            CHECK(status == AVP_OK);
            queued++;
        }
        if (i + 1 < count && (pressure || queued < capacity)) continue;
        uint64_t size = avp_export(c, capacity, NULL, 0);
        CHECK(size == HEADER + queued * sizeof(AVPEvent) && size <= sizeof stream - used);
        CHECK(avp_export(c, capacity, stream + used, size) == size);
        CHECK(!memcmp(stream + used + HEADER, events + drained, size - HEADER));
        drained += queued;
        queued = 0;
        used += size;
    }
    AVPStats stats;
    CHECK(avp_stats(c, &stats) == AVP_OK);
    avp_drop(c);
    CHECK(stats.events == count && stats.exported == drained && drained + drops == count);
    CHECK(stats.dropped == drops && drops == (unsigned)pressure && !stats.filtered && !stats.queued);
    AVPReport r = {0};
    CHECK(avp_analyze(stream, used, 250000, &r) == AVP_OK);
    CHECK(!memcmp(&r.stats, &stats, sizeof stats));
    CHECK(stats.workload == workload && stats.origin == AVP_EXTERNAL && stats.period == 1);
    CHECK(r.first_ns == events[0].time_ns && r.last_ns == events[drained-1].time_ns);
    CHECK(r.hints == (pressure ? AVP_PARTIAL : 0) && !r.untracked);
    CHECK(stats.counts[AVP_QUEUE_DEPTH] == (pressure ? 1 : 2*KEYS));
    CHECK(stats.counts[AVP_DEVICE_LATENCY] == (pressure ? 1 : 4*KEYS));
    CHECK(r.sampled[AVP_QUEUE_DEPTH] == stats.counts[AVP_QUEUE_DEPTH]);
    CHECK(r.sampled[AVP_DEVICE_LATENCY] + drops == stats.counts[AVP_DEVICE_LATENCY]);
    return r;
}

int main(void) {
    uint64_t workload;
    CHECK(avp_abi() == AVP_ABI && fread(&workload, sizeof workload, 1, stdin) == 1 && workload);
    read_keys();
    AVPReport r = analyze(workload, 0), proof = analyze(workload, 1);
    AVPStats s = r.stats;
    printf("{\"abi\":%u,\"workload\":\"%016" PRIx64 "\",\"origin\":%u,\"period\":%u,"
           "\"capacity\":%u,\"events\":%" PRIu64 ",\"batches\":%" PRIu64 ",\"exported\":%" PRIu64 ","
           "\"queued\":%u,\"filtered\":%" PRIu64 ",\"dropped\":%" PRIu64 ",\"hints\":%u,"
           "\"first_ns\":%" PRIu64 ",\"last_ns\":%" PRIu64 ",\"max_depth\":%" PRIu64 ","
           "\"device_ns\":%" PRIu64 ",\"queue_samples\":%" PRIu64 ",\"latency_samples\":%" PRIu64 ","
           "\"pressure_control\":{\"capacity\":%u,\"events\":%" PRIu64 ",\"exported\":%" PRIu64 ","
           "\"dropped\":%" PRIu64 ",\"hints\":%u}}\n",
           avp_abi(), s.workload, s.origin, s.period, s.capacity, s.events, s.batches, s.exported,
           s.queued, s.filtered, s.dropped, r.hints, r.first_ns, r.last_ns, r.max_depth,
           r.device_ns, r.sampled[AVP_QUEUE_DEPTH], r.sampled[AVP_DEVICE_LATENCY],
           proof.stats.capacity, proof.stats.events, proof.stats.exported, proof.stats.dropped, proof.hints);
    return 0;
}
