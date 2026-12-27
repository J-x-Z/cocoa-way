#include "qa.h"
#include <fcntl.h>
#include <stddef.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

// The native control materializes the same record, never casts unaligned input.
_Static_assert(__BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__ && sizeof(ASCCommit) == 1096 &&
               offsetof(ASCCommit, damage) == 72 && sizeof(ASCDamage) == 16, "ABI 1");
enum { WIDTH = 802, HEIGHT = 599, BYTES = WIDTH * HEIGHT * 4, OWNER = 3,
       ASC_LOOPS = 128, SURFACE_LOOPS = 16, DENIED = 100, BLOCKED = 101 };
static const uint64_t session = UINT64_C(0x51a7ba1100000012);
static const ASurfaceRef wire = {UINT64_C(0x100000007), 55};
static const ATransportDesc grant = {
    {UINT64_C(0x2000000a1), 8}, BYTES, 0, ATR_BUFFER, ATR_READ, OWNER, 0
};

static bool valid(const ASCCommit *c) {
    if (!c->session || !c->serial || !c->surface_id || !c->generation ||
        c->damage_count > 64) return false;
    if (c->flags == ASC_DETACH)
        return !c->buffer_id && !c->buffer_generation && !c->logical_width &&
               !c->logical_height && !c->pixel_width && !c->pixel_height &&
               !c->scale_120 && !c->transform && !c->damage_count;
    if (c->flags > ASC_FULL || (c->flags && c->damage_count) || !c->buffer_id ||
        !c->buffer_generation || !c->logical_width || !c->logical_height ||
        !c->pixel_width || !c->pixel_height || !c->scale_120 || c->transform > 7) return false;
    for (unsigned i = 0; i < c->damage_count; ++i) {
        ASCDamage r = c->damage[i];
        if (r.x < 0 || r.y < 0 || !r.width || !r.height ||
            (uint64_t)r.x + r.width > c->pixel_width ||
            (uint64_t)r.y + r.height > c->pixel_height) return false;
    }
    return true;
}

static int native_decode(const uint8_t *src, uint32_t bytes, ASCCommit *out) {
    if (bytes < 72 || bytes > 1096) return ASC_FORMAT;
    ASCCommit c;
    memcpy(&c, src, bytes);
    if (c.damage_count > 64 || bytes != 72 + 16 * c.damage_count || !valid(&c))
        return ASC_FORMAT;
    memcpy(out, &c, bytes);
    return 0;
}

static bool authorized(const ASCCommit *c, const ATransportDesc *local) {
    if (c->surface_id != wire.id || c->generation != wire.generation) return false;
    if (c->flags == ASC_DETACH) return true;
    return local && local->ref.id == c->buffer_id &&
           local->ref.generation == (uint64_t)c->buffer_generation &&
           local->kind == ATR_BUFFER && local->owner == OWNER && (local->rights & ATR_READ)
           && !local->ready && local->bytes == BYTES && c->pixel_width == WIDTH &&
           c->pixel_height == HEIGHT && c->logical_width == 641 &&
           c->logical_height == 479 && c->scale_120 == 150;
}

typedef struct {
    ASurfaceRuntime *rt;
    ASurfaceRef local;
    ASurfaceReceipt ticket;
    ASurfaceState state;
} Surface;

static int publish(Surface *s, const ASCCommit *c) {
    if (c->flags == ASC_DETACH) {
        OK(asurf_detach(s->rt, &s->local));
    } else {
        ASurfaceRef resource = {c->buffer_id, c->buffer_generation};
        s->state.logical_width = c->logical_width;
        s->state.logical_height = c->logical_height;
        s->state.physical_width = c->pixel_width;
        s->state.physical_height = c->pixel_height;
        s->state.fractional_scale = c->scale_120;
        s->state.transform = c->transform;
        s->state.geometry = (ASurfaceRect){0, 0, c->logical_width, c->logical_height};
        OK(asurf_state(s->rt, &s->local, &s->state));
        OK(asurf_attach(s->rt, &s->local, &resource, 0));
        if (c->flags == ASC_FULL) {
            ASurfaceRect full = {0, 0, c->pixel_width, c->pixel_height};
            OK(asurf_damage(s->rt, &s->local, &full, ASURF_PHYSICAL));
        }
        for (unsigned i = 0; i < c->damage_count; ++i) {
            ASCDamage d = c->damage[i];
            ASurfaceRect rect = {d.x, d.y, d.width, d.height};
            OK(asurf_damage(s->rt, &s->local, &rect, ASURF_PHYSICAL));
        }
    }
    ASurfaceReceipt next;
    int rc = asurf_commit(s->rt, &s->local, &next);
    if (rc == ASURF_FULL || rc == ASURF_LIMIT) {
        OK(asurf_cancel(s->rt, &s->local));
        return BLOCKED;
    }
    OK(rc);
    CHECK(next.ticket && next.phase == ASURF_COMMITTED && next.members == 1);
    s->ticket = next;
    return 0;
}

// These fixtures require either exact rectangles or a conservative superset
// when 64 stripes exceed ASurf's eight-rectangle inline representation.
static bool covered(const ASurfaceRegion *region, ASCDamage d) {
    for (unsigned i = 0; i < region->count; ++i) {
        ASurfaceRect r = region->rects[i];
        if (r.x <= d.x && r.y <= d.y &&
            (int64_t)r.x + r.width >= (int64_t)d.x + d.width &&
            (int64_t)r.y + r.height >= (int64_t)d.y + d.height) return true;
    }
    return false;
}

static void check_frame(const Surface *s, ASurfaceFrame frame, const ASCCommit *c) {
    __asm__ volatile("" : : "r"(&frame) : "memory");
    CHECK(frame.ready && frame.phase == ASURF_COMMITTED &&
          frame.surface.id == s->local.id && frame.surface.generation == s->local.generation);
    bool attached = c->flags != ASC_DETACH;
    CHECK(frame.flags & (attached ? ASURF_ATTACHED : ASURF_DETACHED));
    if (attached) {
        CHECK(frame.buffer.id == c->buffer_id && frame.buffer.generation == c->buffer_generation &&
              frame.state.physical_width == WIDTH && frame.state.physical_height == HEIGHT &&
              frame.state.transform == c->transform && frame.state.fractional_scale == 150);
        CHECK(frame.damage.count <= ASURF_RECTS);
        if (!frame.damage.full) {
            if (c->flags == ASC_FULL)
                CHECK(covered(&frame.damage, (ASCDamage){0, 0, WIDTH, HEIGHT}));
            for (unsigned i = 0; i < c->damage_count; ++i)
                CHECK(covered(&frame.damage, c->damage[i]));
        }
    }
}

static void retire(Surface *s, const ASCCommit *c) {
    bool attached = c->flags != ASC_DETACH;
    ASurfaceFrame frame;
    OK(asurf_frame(s->rt, s->ticket.ticket, &frame));
    check_frame(s, frame, c);
    // No display backend: drain as an intentional discard, not a presentation.
    OK(asurf_discard(s->rt, s->ticket.transaction));
    OK(asurf_complete(s->rt, s->ticket.ticket));
    ASurfaceRelease release;
    OK(asurf_release(s->rt, s->ticket.ticket, &release));
    CHECK(release.emit == attached);
    if (attached) CHECK(release.buffer.id == c->buffer_id &&
                        release.buffer.generation == c->buffer_generation);
    OK(asurf_retire(s->rt, s->ticket.ticket));
}

typedef struct {
    const Sample *samples;
    ASCCommit decoded[CASES], slot;
    bool prepared;
    ATransportDesc local;
    Surface surface;
} Receiver;

// A successful enqueue is the sole point at which the channel may advance.
static int admit(Receiver *r, unsigned side, ASCChannel *channel, const Sample *p,
                 const ATransportDesc *local, Surface *surface) {
#if CW_SDK_EXTENSIONS
    if (side == SDK && r->prepared) {
        // Only the synchronous consumer sees a successful slot. Failure drops
        // the local receipt and the scratch slot is overwritten on retry.
        ASCReceipt receipt;
        int rc = asc_prepare(channel, p->data, p->size, &r->slot, &receipt);
        if (rc) return rc;
        if (!authorized(&r->slot, local)) return DENIED;
        if (surface) {
            rc = publish(surface, &r->slot);
            if (rc) return rc;
        } else {
            __asm__ volatile("" : : "r"(&r->slot) : "memory");
        }
        return asc_finish(channel, &receipt);
    }
#endif
    ASCCommit c;
    int rc = side == SDK ? asc_decode(p->data, p->size, &c) :
                           native_decode(p->data, p->size, &c);
    if (rc) return rc;
    if (side == SDK) {
        rc = asc_check(channel, &c);
        if (rc) return rc;
    } else if (c.session != channel->session || c.serial <= channel->last) {
        return ASC_STALE;
    }
    if (!authorized(&c, local)) return DENIED;
    if (surface) {
        rc = publish(surface, &c);
        if (rc) return rc;
    } else {
        memcpy(&r->slot, &c, p->size);
        __asm__ volatile("" : : "r"(&r->slot) : "memory");
    }
    if (side == SDK) return asc_accept(channel, &c);
    channel->last = c.serial;
    return 0;
}

#if CW_SDK_EXTENSIONS
static void fresh_packet(Receiver *r, ASCChannel ch) {
    // New, locally generated one-pixel update after the pinned serial 11.
    Sample packet = r->samples[1];
    packet.data[8] = 12;
    packet.data[72] -= 1;
    ASCCommit expected, scratch;
    OK(native_decode(packet.data, packet.size, &expected));
    ASCReceipt receipt;
    OK(asc_prepare(&ch, packet.data, packet.size, &scratch, &receipt));
    CHECK(ch.session == session && ch.last == 11 && receipt.session == session &&
          receipt.previous == ch.last && receipt.serial == 12);
    CHECK(!memcmp(&scratch, &expected, packet.size));
    // Discard the first private preparation, then retry through the real queue.
    OK(admit(r, SDK, &ch, &packet, &r->local, &r->surface));
    CHECK(ch.last == 12 && !memcmp(&r->slot, &expected, packet.size));
    retire(&r->surface, &expected);
    CHECK(admit(r, SDK, &ch, &packet, &r->local, &r->surface) == ASC_ORDER && ch.last == 12);
}
#endif

static void conformance(Receiver *r) {
    const Sample *p = r->samples;
    const uint64_t serials[] = {1, 9, 10, 11};
    ASCChannel ch = {session, 0};
    Surface *s = &r->surface;
    unsigned truncated = 0;
    for (unsigned i = 0; i < CASES; ++i) {
        ASCCommit c;
        OK(native_decode(p[i].data, p[i].size, &r->decoded[i]));
        OK(asc_decode(p[i].data, p[i].size, &c));
        CHECK(!memcmp(&c, &r->decoded[i], p[i].size) && c.serial == serials[i]);
        uint8_t encoded[ASC_MAX_BYTES];
        uint32_t n;
        OK(asc_encode(&c, encoded, sizeof(encoded), &n));
        CHECK(n == p[i].size && !memcmp(encoded, p[i].data, n));
        for (unsigned size = 0; size < n; ++size) {
            CHECK(asc_decode(encoded, size, &c) != ASC_OK);
            CHECK(!memcmp(&c, &r->decoded[i], n));
#if CW_SDK_EXTENSIONS
            if (r->prepared) {
                ASCReceipt receipt = {7, 8, 9};
                CHECK(asc_prepare(&ch, encoded, size, &r->slot, &receipt) != ASC_OK);
                CHECK(ch.session == session && !ch.last && receipt.session == 7 &&
                      receipt.previous == 8 && receipt.serial == 9);
            }
#endif
            ++truncated;
        }
    }
    Sample bad = p[1];
    bad.data[68] = 4;
    CHECK(admit(r, SDK, &ch, &bad, &grant, s) < 0);
    bad = p[1];
    ++bad.data[72]; // out of bounds on the last pixel
    CHECK(admit(r, SDK, &ch, &bad, &grant, s) < 0);
    bad = p[0];
    bad.data[0] ^= 1;
    CHECK(admit(r, SDK, &ch, &bad, &grant, s) == ASC_STALE);
    bad = p[0];
    ++bad.data[32];
    CHECK(admit(r, SDK, &ch, &bad, &grant, s) == DENIED);
    CHECK(admit(r, SDK, &ch, p, NULL, s) == DENIED);
    ATransportDesc wrong = r->local;
    wrong.ref.generation += UINT64_C(1) << 32;
    CHECK(admit(r, SDK, &ch, p, &wrong, s) == DENIED);
    wrong = r->local;
    wrong.rights = ATR_WRITE;
    CHECK(admit(r, SDK, &ch, p, &wrong, s) == DENIED);
    wrong = r->local;
    --wrong.bytes;
    CHECK(admit(r, SDK, &ch, p, &wrong, s) == DENIED);
    CHECK(ch.last == 0 && ch.session == session);
    OK(admit(r, SDK, &ch, p, &r->local, s));
    CHECK(ch.last == 1);
    CHECK(admit(r, SDK, &ch, p + 1, &r->local, s) == BLOCKED && ch.last == 1);
    retire(s, r->decoded);
    for (unsigned i = 1; i < CASES; ++i) {
        OK(admit(r, SDK, &ch, p + i, i == 3 ? NULL : &r->local, s));
        CHECK(ch.last == serials[i]);
        retire(s, r->decoded + i);
        CHECK(admit(r, SDK, &ch, p + i, &r->local, s) == ASC_ORDER && ch.last == serials[i]);
    }
    ASurfaceStats st;
    OK(asurf_stats(s->rt, &st));
    CHECK(st.commits == 4 && st.discarded == 4 && st.buffer_releases == 3 &&
          !st.presented && !st.frames && !st.buffers);
#if CW_SDK_EXTENSIONS
    if (r->prepared) fresh_packet(r, ch);
#endif
    printf("{\"case\":\"receiver\",\"abi\":1,\"accepted\":%" PRIu64
           ",\"discarded_by_test\":%" PRIu64 ",\"released_buffers\":%" PRIu64
           ",\"last\":%" PRIu64 ",\"truncated_rejected\":%u,\"retry_after_full\":true,"
           "\"prepared\":%s,\"extra_serial_test\":%s}\n",
           st.commits, st.discarded, st.buffer_releases, ch.last, truncated,
           r->prepared ? "true" : "false", r->prepared ? "12" : "null");
}

static void codec_trial(void *ctx, unsigned side, unsigned index) {
    (void)index;
    Receiver *r = ctx;
    for (unsigned loop = 0; loop < ASC_LOOPS; ++loop) {
        ASCChannel ch = {session, 0};
        for (unsigned i = 0; i < CASES; ++i) {
            OK(admit(r, side, &ch, r->samples + i, &r->local, NULL));
            CHECK(ch.last == r->decoded[i].serial && r->slot.serial == ch.last);
        }
    }
}

// Native control for this single offscreen surface, not a general compositor.
typedef struct {
    ASurfaceFrame frame;
    uint64_t released;
} Slot;

static void native_surface(Slot *slot, const Surface *s, const ASCCommit *c) {
    ASurfaceFrame *f = &slot->frame;
    CHECK(!f->ready);
    f->surface = s->local;
    f->phase = ASURF_COMMITTED;
    f->ready = 1;
    ++f->ticket;
    f->transaction = f->ticket;
    f->damage.count = f->damage.full = 0;
    if (c->flags == ASC_DETACH) {
        f->buffer = (ASurfaceRef){0};
        f->flags = ASURF_DETACHED;
    } else {
        f->buffer = (ASurfaceRef){c->buffer_id, c->buffer_generation};
        f->flags = ASURF_ATTACHED;
        f->state.logical_width = c->logical_width;
        f->state.logical_height = c->logical_height;
        f->state.physical_width = c->pixel_width;
        f->state.physical_height = c->pixel_height;
        f->state.fractional_scale = c->scale_120;
        f->state.transform = c->transform;
        f->state.geometry = (ASurfaceRect){0, 0, c->logical_width, c->logical_height};
        if (c->flags == ASC_FULL || c->damage_count > ASURF_RECTS) {
            f->damage.full = 1;
        } else {
            f->damage.count = c->damage_count;
            memcpy(f->damage.rects, c->damage, sizeof(ASurfaceRect) * c->damage_count);
        }
    }
    check_frame(s, *f, c);
    slot->released += (f->flags & ASURF_ATTACHED) != 0;
    f->ready = 0;
    f->phase = ASURF_RELEASED;
}

static void surface_trial(void *ctx, unsigned side, unsigned index) {
    (void)index;
    Receiver *r = ctx;
    Slot native = {0};
    for (unsigned loop = 0; loop < SURFACE_LOOPS; ++loop) {
        for (unsigned i = 0; i < CASES; ++i) {
            const ASCCommit *c = &r->decoded[i];
            if (side == SDK) {
                OK(publish(&r->surface, c));
                retire(&r->surface, c);
            } else {
                native_surface(&native, &r->surface, c);
            }
        }
    }
    if (side == NATIVE) CHECK(native.released == 3 * SURFACE_LOOPS);
}

typedef struct {
    int fd;
    ATransport *transport;
} Mapping;

static void probe(const uint8_t *p) {
    CHECK(p[0] == 0x19 && p[BYTES - 1] == 0x73);
}

static void map_trial(void *ctx, unsigned side, unsigned index) {
    Mapping *m = ctx;
    ATransportDesc d = grant;
    d.ref.generation += index + 1;
    if (side == SDK) {
        ATransportView view;
        OK(atr_import_fd(m->transport, &d, m->fd));
        OK(atr_acquire(m->transport, d.ref, OWNER, ATR_READ, &view));
        CHECK(view.bytes == BYTES && view.rights == ATR_READ);
        probe(view.data);
        OK(atr_release(m->transport, &view, OWNER, 0));
        OK(atr_revoke(m->transport, d.ref));
    } else {
        struct stat st;
        OK(fstat(m->fd, &st));
        CHECK(st.st_size == BYTES && S_ISREG(st.st_mode));
        void *p = mmap(NULL, BYTES, PROT_READ, MAP_SHARED, m->fd, 0);
        CHECK(p != MAP_FAILED);
        probe(p);
        OK(munmap(p, BYTES));
    }
}

void receiver(const Sample samples[CASES], bool opt_in) {
    char path[] = "private-XXXXXX";
    Mapping m = {.fd = mkstemp(path)};
    CHECK(m.fd >= 0);
    OK(unlink(path));
    OK(ftruncate(m.fd, BYTES));
    uint8_t *writer = mmap(NULL, BYTES, PROT_READ | PROT_WRITE, MAP_SHARED, m.fd, 0);
    CHECK(writer != MAP_FAILED);
    OK(atr_open(1, &m.transport));
    OK(atr_import_fd(m.transport, &grant, m.fd));
    Receiver r = {.samples = samples};
#if CW_SDK_EXTENSIONS
    r.prepared = opt_in;
#else
    (void)opt_in;
#endif
    OK(atr_lookup(m.transport, grant.ref, &r.local));
    ATransportView view;
    CHECK(atr_acquire(m.transport, grant.ref, OWNER, ATR_WRITE, &view) == ATR_DENIED);
    OK(atr_acquire(m.transport, grant.ref, OWNER, ATR_READ, &view));
    CHECK(view.data != writer && view.bytes == BYTES && view.rights == ATR_READ);
    writer[0] = 0x19;
    writer[BYTES - 1] = 0x73;
    probe(view.data);
    Surface *s = &r.surface;
    s->rt = asurf_new(1, 1, 1);
    CHECK(s->rt);
    OK(asurf_create(s->rt, wire.id, ASURF_TOPLEVEL, NULL, 0, &s->local));
    OK(asurf_get_state(s->rt, &s->local, ASURF_PENDING, &s->state));
    conformance(&r);
    compare("asc", r.prepared ?
            "SDK prepare into private slot + local grant + finish; native unchanged; four sample mix" :
            "decode/check + local grant + slot copy + accept; four sample mix",
            CASES * ASC_LOOPS, &r, NULL, codec_trial, NULL);
    puts("}");
    compare("asurf", "predecoded attach/damage or detach, snapshot/discard/release; native single slot",
            CASES * SURFACE_LOOPS, &r, NULL, surface_trial, NULL);
    puts("}");
    OK(asurf_destroy(s->rt, &s->local));
    OK(asurf_drop(s->rt));

    CHECK(atr_revoke(m.transport, grant.ref) == ATR_DEFERRED);
    CHECK(atr_close(m.transport) == ATR_BUSY);
    CHECK(atr_lookup(m.transport, grant.ref, &r.local) == ATR_STALE);
    probe(view.data);
    OK(atr_release(m.transport, &view, OWNER, 0));
    CHECK(atr_release(m.transport, &view, OWNER, 0) == ATR_STALE);
    CHECK(atr_import_fd(m.transport, &grant, m.fd) == ATR_STALE);
    compare("atr", "borrowed local fd, read-only shared map/touch endpoints/unmap; native fstat+mmap",
            1, &m, NULL, map_trial, NULL);
    ATransportStats st;
    OK(atr_stats(m.transport, &st));
    CHECK(st.imported == 1 + WARM + TRIALS && st.maps == st.imported &&
          st.reclaimed == st.imported && !st.live && !st.pinned && !st.mapped_bytes &&
          !st.copies && !st.copied_bytes);
    OK(atr_close(m.transport));
    OK(munmap(writer, BYTES));
    OK(close(m.fd));
    printf(",\"mapping_bytes\":%u,\"sdk_maps_including_setup_warmup\":%" PRIu64
           ",\"sdk_reclaimed\":%" PRIu64 ",\"sdk_live_bytes\":%" PRIu64
           ",\"sdk_copies\":%" PRIu64 ",\"sdk_copied_bytes\":%" PRIu64 "}\n",
           BYTES, st.maps, st.reclaimed, st.mapped_bytes, st.copies, st.copied_bytes);
}
