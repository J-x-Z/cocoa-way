#include "qa.h"

enum { W = 256, H = 256, ROWS = 16, WORDS = W * H, BYTES = WORDS * 4 };
static const ADeltaConfig config = {
    .session = 71, .object = 19, .generation = 3, .budget = 4 * 1024 * 1024,
    .width = W, .height = H, .tile = 16, .scene = ADELTA_EDITOR,
    .role = ADELTA_TX, .scale = 1
};

// A native raw packet for one full-width damage band. Both sides keep an
// acknowledged TX image and a separate RX image; the packet itself is borrowed.
typedef struct {
    uint64_t session, object, generation, sequence, base;
    uint32_t width, height;
    ADeltaRect band;
} Header;

typedef struct {
    uint64_t copies, bytes;
} Copies;
typedef struct {
    uint64_t packet_bytes;
    Copies tx, rx;
} Totals;
typedef struct {
    ADelta *tx, *rx;
    ADeltaView view;
    ADeltaFrame frame;
    ADeltaRect band;
    unsigned mode, ops;
    uint32_t source[WORDS], ack[WORDS], image[WORDS];
    struct {
        Header header;
        uint32_t data[WORDS];
    } packet;
    uint64_t last, length[SIDES];
    Totals totals[SIDES];
    Copies sent, received;
} Transfer;

static void copy(Copies *count, void *to, const void *from, size_t bytes) {
    if (!bytes) return;
    memcpy(to, from, bytes);
    count->bytes += bytes;
    ++count->copies;
}

static void native(Transfer *t) {
    ADeltaRect band = t->band;
    size_t bytes = (size_t)band.h * W * 4;
    t->packet.header = (Header){config.session, config.object, config.generation,
                               t->frame.sequence, band.h == H ? 0 : t->last, W, H, band};
    t->sent = t->received = (Copies){0};
    copy(&t->sent, t->packet.data, t->source + W * band.y, bytes);
    t->length[NATIVE] = sizeof(Header) + bytes;
    // Make the entire packet visible to the local consumer even under -O3.
    __asm__ volatile("" : : "r"(&t->packet) : "memory");
    Header h = t->packet.header;
    CHECK(h.session == config.session && h.object == config.object &&
          h.generation == config.generation && h.sequence == t->last + 1 &&
          h.width == W && h.height == H && !h.band.x && h.band.w == W &&
          h.band.h <= H && h.band.y <= H - h.band.h &&
          h.base == (h.band.h == H ? 0 : t->last) &&
          t->length[NATIVE] == sizeof(Header) + W * h.band.h * 4);
    copy(&t->received, t->image + W * h.band.y, t->packet.data, W * h.band.h * 4);
    copy(&t->sent, t->ack + W * band.y, t->source + W * band.y, bytes);
    t->last = h.sequence;
}

static void sdk(Transfer *t) {
    ADeltaPacket packet;
    bool patch = t->band.h == ROWS;
    OK(adelta_encode(t->tx, &t->frame, &t->view, patch ? &t->band : NULL,
                     patch ? 1 : 0, &packet, NULL));
    t->length[SDK] = packet.bytes;
    int rc = adelta_decode(t->rx, &packet, NULL, NULL);
    OK(adelta_finish(t->tx, t->frame.sequence, rc == ADELTA_OK));
    OK(rc);
}

static void prepare(void *ctx, unsigned i) {
    Transfer *t = ctx;
    unsigned rows = t->mode == ADELTA_FULL ? H : t->mode == ADELTA_PATCH ? ROWS : 0;
    unsigned y = rows == ROWS ? i * ROWS % H : 0;
    t->band = (ADeltaRect){0, y, W, rows};
    t->frame = (ADeltaFrame){1 + (i + 1) * t->ops, ADELTA_PLAIN |
                             (rows == H ? ADELTA_KEY : ADELTA_DAMAGE), 0};
    for (unsigned j = W * y; j < W * (y + rows); ++j)
        t->source[j] ^= UINT32_C(0x0042af51) + i;
}

static void account(Totals *sum, uint64_t packet, Copies tx, Copies rx) {
    sum->packet_bytes += packet;
    sum->tx.copies += tx.copies;
    sum->tx.bytes += tx.bytes;
    sum->rx.copies += rx.copies;
    sum->rx.bytes += rx.bytes;
}

static void collect(Transfer *t, unsigned side, unsigned i) {
    if (side == NATIVE) {
        if (i >= WARM) account(&t->totals[NATIVE], t->length[NATIVE], t->sent, t->received);
        return;
    }
    ADeltaStats tx, rx;
    OK(adelta_stats(t->tx, &tx)); // Includes finish/ACK, unlike encode-time stats.
    OK(adelta_stats(t->rx, &rx));
    CHECK(tx.sequence == t->frame.sequence && rx.sequence == tx.sequence &&
          tx.mode == t->mode && rx.mode == tx.mode && tx.codec == ADELTA_RAW &&
          tx.wire_bytes == t->length[SDK] && rx.wire_bytes == tx.wire_bytes);
    if (i >= WARM)
        account(&t->totals[SDK], t->length[SDK], (Copies){tx.copies, tx.copied_bytes},
                (Copies){rx.copies, rx.copied_bytes});
}

static void trial(void *ctx, unsigned side, unsigned i) {
    Transfer *t = ctx;
    const uint64_t end = t->frame.sequence;
    for (unsigned j = 1; j <= t->ops; ++j) {
        t->frame.sequence = end - t->ops + j;
        if (side == SDK) sdk(t);
        else native(t);
        // Repeats are shorter than a timer tick. Still read every frame's
        // counters, never extrapolate the final frame across a whole batch.
        if (t->ops > 1) collect(t, side, i);
    }
}

static void verify(void *ctx, unsigned i) {
    Transfer *t = ctx;
    if (t->ops == 1) {
        collect(t, NATIVE, i);
        collect(t, SDK, i);
    }
    ADeltaView actual;
    OK(adelta_view(t->rx, &actual));
    CHECK(actual.pixels && actual.pitch == W && actual.words >= (uint64_t)actual.offset + WORDS);
    CHECK(!memcmp(actual.pixels + actual.offset, t->source, BYTES));
    CHECK(!memcmp(t->image, t->source, BYTES) && !memcmp(t->ack, t->source, BYTES));
}

static void scenario(unsigned mode, const char *name, uint32_t negotiated) {
    Transfer *t = calloc(1, sizeof(*t));
    CHECK(t);
    ADeltaConfig cfg = config;
    cfg.caps |= negotiated; // Both local endpoints use exactly the agreed bits.
    uint64_t required = adelta_required(&cfg);
    CHECK(required && required <= cfg.budget);
    OK(adelta_new(&cfg, &t->tx));
    cfg.role = ADELTA_RX;
    required = adelta_required(&cfg);
    CHECK(required && required <= cfg.budget);
    OK(adelta_new(&cfg, &t->rx));
    t->view = (ADeltaView){.pixels = t->source, .words = WORDS, .pitch = W};
    for (unsigned j = 0; j < WORDS; ++j)
        t->source[j] = UINT32_C(0xff000000) | ((j * 2654435761u) & 0xffffffu);
    t->mode = ADELTA_FULL;
    t->ops = 1;
    t->band = (ADeltaRect){0, 0, W, H};
    t->frame = (ADeltaFrame){1, ADELTA_KEY | ADELTA_PLAIN, 0};
    native(t);
    sdk(t);
    verify(t, 0);
    t->mode = mode;
    t->ops = mode == ADELTA_REPEAT ? 128 : 1;
    compare(name, mode == ADELTA_REPEAT ?
            "raw unchanged frame, encode/decode/ack including counters; byte check per batch" :
            "raw 256x256x4 encode/decode/ack; known damage, native one-band protocol",
            t->ops, t, prepare, trial, verify);
    printf(",\"changed_bytes_per_frame\":%u,\"measured_totals\":{", W * t->band.h * 4);
    for (unsigned s = 0; s < SIDES; ++s) {
        Totals a = t->totals[s];
        printf("%s\"%s\":{\"packet_bytes\":%" PRIu64 ",\"tx_copies\":%" PRIu64
               ",\"tx_copy_bytes\":%" PRIu64 ",\"rx_copies\":%" PRIu64
               ",\"rx_copy_bytes\":%" PRIu64 "}", s ? "," : "", s ? "sdk" : "native",
               a.packet_bytes, a.tx.copies, a.tx.bytes, a.rx.copies, a.rx.bytes);
    }
    puts("}}");
    adelta_drop(t->rx);
    adelta_drop(t->tx);
    free(t);
}

static uint32_t negotiate(bool opt_in, uint32_t tx, uint32_t rx) {
#if CW_SDK_EXTENSIONS
    _Static_assert(ADELTA_BATCH == 16, "ADL1 batch capability");
    return opt_in ? tx & rx & ADELTA_BATCH : 0;
#else
    (void)opt_in;
    (void)tx;
    (void)rx;
    return 0;
#endif
}

void delta(bool opt_in) {
    uint32_t tx = adelta_capabilities();
    uint32_t rx = adelta_capabilities();
    uint32_t caps = negotiate(opt_in, tx, rx);
    CHECK(!negotiate(true, tx, 0) && !negotiate(true, 0, rx) && !negotiate(false, tx, rx));
    printf("{\"case\":\"negotiation\",\"tx_caps\":%u,\"rx_caps\":%u,"
           "\"negotiated_caps\":%u,\"unilateral_disabled\":true}\n", tx, rx, caps);
    scenario(ADELTA_FULL, "full", caps);
    scenario(ADELTA_PATCH, "dirty", caps);
    scenario(ADELTA_REPEAT, "repeat", caps);
}
