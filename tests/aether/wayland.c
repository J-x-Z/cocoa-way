#include "../surface/sdk/qa.h"
#include <protocol.h>

// v4 predates wl_pointer.frame. Each motion is a complete 20-byte native-endian event.
enum { MOTION = AWP_wayland_wl_pointer_event_motion, EVENTS = 200, BYTES = 20,
       LIMIT = 256, POINTER = 17, VERSION = 4 };
_Static_assert(AW_MAX_WORD_MESSAGES == LIMIT, "AW batch bound");

typedef struct {
    const AWSchema *schema;
    AWConnection *server, *client;
    AWRef pointer, peer;
    AWWordSpan spans[LIMIT + 1];
    uint32_t args[LIMIT + 1][4];
    _Alignas(uint32_t) uint8_t wire[SIDES][(LIMIT + 1) * BYTES];
    AWOutput out[SIDES];
    uint64_t sent, bytes;
    unsigned rejected, batch;
} Motion;

// Direct control for this one authorized sender and event. Both paths consume
// the same spans, preflight the entire batch, then emit and account for it.
static int encode_spans(Motion *m, unsigned side, AWRef from, const AWWordSpan *spans,
                        unsigned count, AWOutput *out) {
    if (side == SDK)
        return aw_encode_words(m->server, m->schema, &from, spans, count, out);
    if (from.id != m->pointer.id || from.generation != m->pointer.generation ||
        from.iface != m->pointer.iface || from.version != VERSION ||
        !count || count > LIMIT || out->capacity < BYTES * count)
        return -1;
    for (unsigned i = 0; i < count; ++i) {
        AWWordSpan span = spans[i];
        if (span.index != MOTION || span.count != 3 || !span.values) return -1;
        uintptr_t src = (uintptr_t)span.values, dst = (uintptr_t)out->data;
        if (src < dst + count * BYTES && dst < src + 3 * sizeof(uint32_t)) return -1;
    }
    for (unsigned i = 0; i < count; ++i) {
        const uint32_t *v = spans[i].values;
        uint32_t frame[] = {from.id, (BYTES << 16) | 2, v[0], v[1], v[2]};
        memcpy(out->data + i * BYTES, frame, BYTES);
    }
    out->size = BYTES * count;
    out->fd_count = 0;
    m->sent += count;
    m->bytes += out->size;
    return 0;
}

static int encode(Motion *m, unsigned side, AWRef from, unsigned count) {
    return encode_spans(m, side, from, m->spans, count, &m->out[side]);
}

static void counters(Motion *m) {
    AWStats tx, rx;
    OK(aw_stats(m->server, &tx));
    OK(aw_stats(m->client, &rx));
    CHECK(tx.sent == m->sent && tx.bytes_out == m->bytes && !tx.fds_out &&
          rx.received == m->sent && rx.bytes_in == m->bytes && !rx.fds_in);
}

static void verify(Motion *m, unsigned count) {
    unsigned len = count * BYTES;
    for (unsigned s = 0; s < SIDES; ++s)
        CHECK(m->out[s].size == len && !m->out[s].fd_count);
    CHECK(!memcmp(m->wire[NATIVE], m->wire[SDK], len));
    for (unsigned i = 0; i < count; ++i) {
        AWEvent event;
        OK(aw_decode(m->client, m->wire[SDK] + i * BYTES, len - i * BYTES, NULL, 0, &event));
        CHECK(event.size == BYTES && !event.fd_count && event.index == MOTION &&
              event.sender.id == m->peer.id && event.sender.generation == m->peer.generation &&
              event.count == 3);
        for (unsigned j = 0; j < 3; ++j) CHECK(event.args[j].value == m->args[i][j]);
    }
    counters(m);
}

static void reject(Motion *m, AWRef from, unsigned count, unsigned capacity) {
    // Use the same storage in turn so an alias case overlaps for both encoders.
    uint8_t sentinel[sizeof(m->wire[0])];
    memset(sentinel, 0xa5, sizeof(sentinel));
    for (unsigned s = 0; s < SIDES; ++s) {
        memcpy(m->wire[0], sentinel, sizeof(sentinel));
        m->out[s] = (AWOutput){.data = m->wire[0], .capacity = capacity, .size = 7};
        CHECK(encode(m, s, from, count) < 0);
        CHECK(m->out[s].size == 7 && !m->out[s].fd_count &&
              !memcmp(m->wire[0], sentinel, sizeof(sentinel)));
    }
    counters(m);
    ++m->rejected;
}

static void prepare(void *context, unsigned trial) {
    Motion *m = context;
    unsigned count = m->batch ? LIMIT : EVENTS;
    for (unsigned i = 0; i < count; ++i) {
        unsigned n = i + 1;
        m->args[i][0] = trial * count + n;
        m->args[i][1] = 2 * n * 256; // 24.8 coordinates on a 640x360 surface
        m->args[i][2] = n * 256;
    }
    for (unsigned s = 0; s < SIDES; ++s)
        m->out[s] = (AWOutput){.data = m->wire[s], .capacity = count * BYTES};
}

static void trial(void *context, unsigned side, unsigned index) {
    (void)index;
    Motion *m = context;
    OK(encode(m, side, m->pointer, EVENTS));
}

static void check_trial(void *context, unsigned index) {
    (void)index;
    verify(context, EVENTS);
}

// Fill disjoint spans of the same 5 KiB destination. Never time individual
// single-event calls at the resolution limit of the monotonic clock.
static void step_batches(void *context, unsigned side, unsigned index) {
    (void)index;
    Motion *m = context;
    unsigned n = m->batch;
    for (unsigned i = 0; i < LIMIT; i += n) {
        AWOutput part = {.data = m->wire[side] + i * BYTES, .capacity = n * BYTES};
        OK(encode_spans(m, side, m->pointer, m->spans + i, n, &part));
        CHECK(part.size == n * BYTES && !part.fd_count);
        m->out[side].size += part.size;
    }
}

static void check_batches(void *context, unsigned index) {
    (void)index;
    verify(context, LIMIT);
}

int surface_main(int argc, char **argv);

int main(int argc, char **argv) {
    int result = surface_main(argc, argv);
    if (result || argc != CASES + 2) return result;
    CHECK(aw_abi() == 1);
    Motion m = {.schema = awp_wayland_schema()};
    CHECK(m.schema && m.schema->abi == 1);
    m.server = aw_open(m.schema, AW_SERVER, 32);
    m.client = aw_open(m.schema, AW_CLIENT, 32);
    CHECK(m.server && m.client);
    OK(aw_import(m.server, POINTER, "wl_pointer", VERSION, &m.pointer));
    OK(aw_import(m.client, POINTER, "wl_pointer", VERSION, &m.peer));
    for (unsigned i = 0; i <= LIMIT; ++i)
        m.spans[i] = (AWWordSpan){MOTION, 3, m.args[i]};

    m.args[0][0] = UINT32_MAX;
    m.args[0][1] = (uint32_t)-128;
    m.args[0][2] = 255;
    const unsigned bounds[] = {1, LIMIT};
    for (unsigned i = 0; i < 2; ++i) {
        unsigned count = bounds[i];
        for (unsigned s = 0; s < SIDES; ++s) {
            m.out[s] = (AWOutput){.data = m.wire[s], .capacity = count * BYTES};
            OK(encode(&m, s, m.pointer, count));
        }
        verify(&m, count);
    }
    AWRef stale = m.pointer;
    ++stale.generation;
    reject(&m, stale, EVENTS, EVENTS * BYTES);
    reject(&m, m.pointer, 0, LIMIT * BYTES);
    reject(&m, m.pointer, LIMIT + 1, sizeof(m.wire[0]));
    reject(&m, m.pointer, EVENTS, EVENTS * BYTES - 1);
    AWWordSpan *last = &m.spans[EVENTS - 1], valid = *last;
    last->count = 2;
    reject(&m, m.pointer, EVENTS, LIMIT * BYTES);
    *last = (AWWordSpan){AWP_wayland_wl_pointer_event_enter, 4, valid.values};
    reject(&m, m.pointer, EVENTS, LIMIT * BYTES);
    *last = (AWWordSpan){AWP_wayland_wl_pointer_event_frame, 0, NULL};
    reject(&m, m.pointer, EVENTS, LIMIT * BYTES);
    *last = (AWWordSpan){MOTION, 3, (const uint32_t *)m.wire[0]};
    reject(&m, m.pointer, EVENTS, LIMIT * BYTES);
    *last = valid;

    compare("wayland", "wl_pointer v4 motion, one prebuilt span batch vs direct C; "
            "ns/event, wire comparison and client decode outside timer",
            EVENTS, &m, prepare, trial, check_trial);
    printf(",\"bytes_per_batch\":%u,\"verified_events_including_warmup_and_edges\":%" PRIu64
           ",\"atomic_rejections\":%u,\"abi\":1}\n", EVENTS * BYTES, m.sent, m.rejected);
    const unsigned batches[] = {1, 8, 32, 64};
    for (unsigned i = 0; i < sizeof(batches) / sizeof(*batches); ++i) {
        m.batch = batches[i];
        char name[24];
        snprintf(name, sizeof(name), "wayland_%u", m.batch);
        uint64_t before = m.sent;
        compare(name, "wl_pointer v4 motion, 256 events per sample in fixed-sized batches; "
                "ns/event, prebuilt spans to contiguous host memory, no IPC",
                LIMIT, &m, prepare, step_batches, check_batches);
        CHECK(m.sent - before == LIMIT * (WARM + TRIALS));
        printf(",\"events_per_call\":%u,\"calls_per_sample\":%u,\"bytes_per_batch\":%u,"
               "\"verified_including_warmup\":%" PRIu64 ",\"abi\":1}\n",
               m.batch, LIMIT / m.batch, BYTES * m.batch, m.sent - before);
    }
    aw_close(m.client);
    aw_close(m.server);
    return 0;
}
