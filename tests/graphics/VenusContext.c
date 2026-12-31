// Build with a C11 compiler. This is a per-context lifecycle, not a GPU measurement.
#include "../../native/graphics/core/venus_context.h"
#include <assert.h>
#include <string.h>

// Optional: -DCW_VENUS_AETHER and the same dispatch.o used by the launcher.
#ifdef CW_VENUS_AETHER
#include "../../native/graphics/venus/dispatch.h"
static void acquire_pages(void) {
    CWGPUPage pages[64] = {0};
    CWGPUHold holds[64] = {0};
    for (unsigned i = 0; i < 64; i++) {
        unsigned slot = 63 - i;
        uint64_t blob = (uint64_t)i << 43;
        pages[slot] = (CWGPUPage){i+1, 3, 4096, blob, i+20, 1, 0};
        holds[i] = (CWGPUHold){i+1, 3, blob, slot, i+20};
    }
    CWGPUPage clean[64];
    memcpy(clean, pages, sizeof pages);
    assert(!cw_gpu_acquire_v1(pages, 64, NULL, 0, 3));
    assert(cw_gpu_acquire_v1(pages, 64, holds, 65, 3) == 1);
    assert(cw_gpu_acquire_v1(pages, 65, holds, 1, 3) == 1);
    assert(cw_gpu_acquire_v1(pages, 16, holds, 1, 3) == 1);
    assert(cw_gpu_acquire_v1(pages, 64, holds, 64, 4) == 1);
    for (unsigned i = 0; i < 64; ++i) {
        CWGPUHold save = holds[i];
        for (unsigned fault = 0; fault < 7; ++fault) {
            uint32_t code = 1;
            switch (fault) {
            case 0: holds[i].slot = UINT32_MAX; break;
            case 1: holds[i].generation++; break;
            case 2: holds[i].blob ^= UINT64_C(1) << 36; break;
            case 3: holds[i].id++; break;
            case 4: holds[i].context++; break;
            case 5: pages[save.slot].pins = 1; code = 2; break;
            case 6: pages[save.slot].mapped = 0; code = 2; break;
            }
            CWGPUPage before[64];
            memcpy(before, pages, sizeof pages);
            assert(cw_gpu_acquire_v1(pages, 64, holds, 64, 3) == code);
            assert(!memcmp(before, pages, sizeof pages));
            holds[i] = save;
            pages[save.slot] = clean[save.slot];
        }
        if (i) {
            holds[i] = holds[0];
            assert(cw_gpu_acquire_v1(pages, 64, holds, 64, 3) == 2);
            assert(!memcmp(clean, pages, sizeof pages));
            holds[i] = save;
        }
    }
    assert(!cw_gpu_acquire_v1(pages, 64, holds, 64, 3));
    for (unsigned i = 0; i < 64; ++i) assert(pages[i].pins == 1);
}

static void submit_reply(void) {
    const uint32_t flags[] = {0, 1, 2, 3, UINT32_MAX};
    CWGPUPacket p = {.command=519, .context=0x12876543, .fence_lo=0x22334455,
                     .fence_hi=0x77665544, .ring=1};
    for (p.kind=0; p.kind<=4; ++p.kind) {
        for (p.capacity=23; p.capacity<=25; ++p.capacity) {
            for (unsigned i=0; i<sizeof flags / sizeof flags[0]; ++i) {
                p.flags=flags[i];
                const uint32_t code=p.kind==3 ? 4352 : 4608;
                const uint32_t expected[]={code, p.flags, p.flags&1 ? p.fence_lo : 0,
                    p.flags&1 ? p.fence_hi : 0, p.context, p.ring};
                CWGPUReply out;
                memset(&out,0xa5,sizeof out);
                CWGPUReply before=out;
                uint32_t n=cw_gpu_reply_v1(&p,code,&out);
                if (p.kind>=1 && p.kind<=3 && p.capacity>=24)
                    assert(n==sizeof out && memcmp(&out,expected,sizeof out)==0);
                else
                    assert(!n && memcmp(&out,&before,sizeof out)==0);
            }
        }
    }
}

static void submit_span(void) {
    CWGPUPacket p = {.kind=3, .command=519, .context=3, .size=24, .length=56};
    CWGPUSpan span = {0};
    memset(span.lanes, 0xff, sizeof span.lanes);
    for (unsigned i=0; i<1024; ++i) {
        p.ring = (i*13 % 17) & 1;
        assert(cw_gpu_span_v1(&span, &p, 0, 4352, p.ring)==1);
        assert(span.context==p.context && span.count==i+1);
        assert((span.lanes[i/8] >> (i%8)) == p.ring);
    }
    CWGPUSpan saved=span;
    assert(cw_gpu_span_v1(&span, &p, 0, 4352, p.ring)==2);
    assert(!memcmp(&span, &saved, sizeof span));
    for (unsigned i=0; i<1024; ++i)
        assert(((span.lanes[i/8] >> (i%8)) & 1) == ((i*13 % 17) & 1));
    span.count=0;
    p.ring=0;
    assert(cw_gpu_span_v1(&span, &p, 0, 4352, 0)==1 && span.lanes[0]==0);
    saved=span;
    assert(cw_gpu_span_v1(&span, &p, 1, 4352, 0)==0);
    assert(cw_gpu_span_v1(&span, &p, 0, 4352, 1)==0);
    assert(cw_gpu_span_v1(&span, &p, 0, 4608, 0)==0);
    p.context=31;
    assert(cw_gpu_span_v1(&span, &p, 0, 4352, 0)==2);
    p.length=48;
    p.size=16;
    assert(cw_gpu_span_v1(&span, &p, 0, 4352, 0)==0);
    assert(!memcmp(&span, &saved, sizeof span));
}
#endif

#ifdef CW_VENUS_WAKE
// The host always confirms the actual fence in virgl; a hint is not a fence.
#include "../../native/graphics/venus/darwin/VenusWake.inc"
static void *post(void *ignored) {
    (void)ignored;
    cw_venus_notify(91, 1);
    return NULL;
}
static void wake_hints(void) {
    cw_venus_arm_v1(90, 0);
    cw_venus_arm_v1(91, 1);
    cw_venus_notify(91, 0);
    assert(!cw_rings[0].ready && !cw_rings[1].ready);
    cw_venus_notify(90, 0);
    assert(cw_venus_wait_v1(91, 0, 1000) == EINVAL);
    assert(cw_venus_wait_v1(90, 0, 1000) == 0);
    assert(!cw_rings[0].ready);
    cw_venus_notify(90, 0);
    cw_venus_arm_v1(90, 0);
    assert(!cw_rings[0].ready);
    assert(cw_venus_wait_v1(90, 0, 100000) == ETIMEDOUT);
    assert(cw_venus_wait_v1(90, 2, 1000) == EINVAL);
    assert(cw_venus_wait_v1(90, 0, 20000001) == EINVAL);
    // Either side of the poll-to-wait race is legal. A descheduled helper
    // may run after the timeout, but its notification must not disappear.
    pthread_t thread;
    assert(pthread_create(&thread, NULL, post, NULL) == 0);
    int err = cw_venus_wait_v1(91, 1, 20000000);
    assert(pthread_join(thread, NULL) == 0);
    assert(err == 0 || err == ETIMEDOUT);
    if (cw_rings[1].ready) assert(cw_venus_wait_v1(91, 1, 1000) == 0);
    assert(!cw_rings[1].ready && !cw_rings[0].ready);
}
#endif

static void ring_commands(void) {
    // Little-endian Venus transport payloads, not native Vulkan structs.
    uint32_t create[39] = {188,0,7,9,1,0,1000384000,1,0,1000384006,1,0,1000384007,
                           [16]=1, [18]=21};
    uint32_t primary[35] = {188,0,7,8,1,0,1000384000,1,0,1000384006,[12]=1,[14]=17};
    uint32_t destroy[4] = {189,0,7,9};
    cw_venus_ring_book book = {0};
    cw_venus_ring_command a = cw_venus_ring_read(primary, sizeof primary);
    cw_venus_ring_command b = cw_venus_ring_read(create, sizeof create);
    cw_venus_ring_command d = cw_venus_ring_read(destroy, sizeof destroy);
    assert(a.op == CW_VN_CREATE && a.resource == 17 && b.resource == 21);
    assert(d.op == CW_VN_DESTROY && d.handle == b.handle && d.handle != a.handle);
    for (unsigned n = 0; n < sizeof create; ++n) assert(!cw_venus_ring_read(create, n).op);
    create[12] = create[9];
    assert(!cw_venus_ring_read(create, sizeof create).op);
    create[12] = 1000384007;
    create[13] = 1;
    assert(!cw_venus_ring_read(create, sizeof create).op);
    destroy[1] = 1;
    assert(!cw_venus_ring_read(destroy, sizeof destroy).op);
    destroy[1] = 0;
    destroy[0] = 190;
    assert(!cw_venus_ring_read(destroy, sizeof destroy).op);
    assert(cw_venus_ring_confirm(&book, 4, a) == 1);
    assert(cw_venus_ring_confirm(&book, 4, b) == 2);
    assert(cw_venus_ring_resource(&book, 4, 2) == 21);
    assert(!cw_venus_ring_confirm(&book, 4, b));
    assert(!cw_venus_ring_confirm(&book, 5, d));
    assert(cw_venus_ring_confirm(&book, 5, b) == 1);
    assert(cw_venus_ring_confirm(&book, 4, d) == 2);
    assert(!cw_venus_ring_resource(&book, 4, 2));
    assert(!cw_venus_ring_confirm(&book, 4, d));
    cw_venus_ring_forget(&book, 5, b.resource);
    assert(!cw_venus_ring_confirm(&book, 5, d));
    cw_venus_ring_forget(&book, 4, 0);
    assert(cw_venus_ring_confirm(&book, 4, b) == 1);
}

static void interleaved_blobs(void) {
    cw_venus_blob_book book = {0};
    cw_venus_context a = {.active=true, .id=4, .lifetime=1};
    cw_venus_context b = {.active=true, .id=5, .lifetime=2};
    cw_venus_context reused = {.active=true, .id=4, .lifetime=3};
    assert(!cw_venus_blob_create(&book, &a, 0, 32768, false));
    assert(!cw_venus_blob_create(&book, &a, UINT64_MAX, 32768, false));
    assert(cw_venus_blob_create(&book, &a, 31, 32768, false));
    assert(cw_venus_blob_create(&book, &a, 32, 32768, true));
    assert(!cw_venus_blob_create(&book, &b, 31, 32768, true));
    assert(cw_venus_blob_create(&book, &b, 33, 32768, false));
    cw_venus_blob *x = cw_venus_blob_find(&book, 31);
    cw_venus_blob *y = cw_venus_blob_find(&book, 32);
    assert(!cw_venus_blob_attach(x, &a));
    assert(!cw_venus_blob_map(x, 24, 16384));
    assert(cw_venus_blob_map(y, 24, 32768));
    assert(cw_venus_blob_map(x, 25, 32768));
    assert(!cw_venus_blob_map(y, 26, 32768));
    assert(!cw_venus_blob_attach(x, &b));
    assert(cw_venus_blob_attach(x, &a) && !a.deviceBlobs);
    assert(cw_venus_blob_attach(y, &a) && a.deviceBlobs == 1);
    assert(!cw_venus_blob_attach(y, &a));
    assert(cw_venus_device_mapped(&book, &a) && !cw_venus_device_mapped(&book, &b));
    assert(!cw_venus_device_mapped(&book, &reused));
    assert(!cw_venus_blob_detach(y, &reused));
    assert(!cw_venus_blob_unmap(y, 25, 32768));
    assert(cw_venus_blob_unmap(y, 24, 32768));
    assert(!cw_venus_blob_unref(y) && !cw_venus_device_mapped(&book, &a));
    assert(cw_venus_blob_detach(y, &a) && cw_venus_blob_unref(y));
    assert(cw_venus_blob_detach(x, &a) && !cw_venus_blob_unref(x));
    assert(!cw_venus_blob_create(&book, &reused, 31, 32768, false));
    assert(cw_venus_blob_unmap(x, 25, 32768) && cw_venus_blob_unref(x));
    assert(cw_venus_blob_create(&book, &reused, 31, 32768, true));
    x = cw_venus_blob_find(&book, 31);
    assert(cw_venus_blob_map(x, 26, 32768) && !cw_venus_device_mapped(&book, &reused));
    assert(cw_venus_blob_attach(x, &reused) && cw_venus_blob_detach(x, &reused));
    assert(cw_venus_device_mapped(&book, &reused));
    assert(cw_venus_blob_unmap(x, 26, 32768) && !cw_venus_device_mapped(&book, &reused));
    for (unsigned i=2; i<CW_VENUS_GAME_RESOURCES; ++i)
        assert(cw_venus_blob_create(&book, &b, 100+i, 16384, false));
    assert(!cw_venus_blob_create(&book, &b, 999, 16384, false));
}

static cw_venus_blob *setup_ring(cw_venus_blob_book *book, cw_venus_context *c) {
    assert(cw_venus_blob_create(book, c, 1, 147456, false));
    cw_venus_blob *b = cw_venus_blob_find(book, 1);
    assert(cw_venus_blob_map(b, 1, 147456) && cw_venus_blob_attach(b, c));
    return b;
}

static void multiple_rings(void) {
    cw_venus_blob_book book = {0};
    cw_venus_context c = {.active=true, .id=4, .lifetime=1};
    cw_venus_blob *primary = setup_ring(&book, &c);
    assert(!cw_venus_submit(&c, 0, 172, 140, false));
    assert(cw_venus_submit_record(&c, 0, 172, 140, false, CW_VN_CREATE, 1, primary));
    assert(cw_venus_submit(&c, 0, 56, 24, false));
    c.deviceBlobs = 1;
    c.created = c.attached = 3;
    assert(cw_venus_submit(&c, 1, 56, 24, true));
    for (unsigned i = 2; i <= 5; ++i)
        assert(cw_venus_blob_create(&book, &c, i, 32768, false));
    for (unsigned i = 2; i <= 5; ++i) {
        cw_venus_blob *b = cw_venus_blob_find(&book, i);
        assert(cw_venus_blob_map(b, i, 32768));
        assert(!cw_venus_submit_record(&c, 0, 188, 156, true, CW_VN_CREATE, i, b));
        assert(cw_venus_blob_attach(b, &c));
        assert(!cw_venus_submit_record(&c, 0, 188, 156, true, CW_VN_CREATE, i + 1, b));
        assert(cw_venus_submit_record(&c, 0, 188, 156, true, CW_VN_CREATE, i, b));
        assert(!cw_venus_submit_record(&c, 0, 188, 156, true, CW_VN_CREATE, i + 1, b));
        assert(!cw_venus_blob_detach(b, &c));
    }
    const unsigned order[] = {3,5,4,2};
    for (unsigned i = 0; i < 4; ++i) {
        cw_venus_context before = c;
        assert(!cw_venus_submit(&c, 0, 48, 16, false));
        assert(!cw_venus_submit_record(&c, 0, 48, 16, false, CW_VN_DESTROY, 6, NULL));
        assert(!cw_venus_submit_record(&c, 1, 48, 16, false, CW_VN_DESTROY, order[i], NULL));
        assert(!cw_venus_submit_record(&c, 0, 56, 24, false, CW_VN_DESTROY, order[i], NULL));
        assert(!memcmp(&before, &c, sizeof c));
        assert(cw_venus_submit_record(&c, 0, 48, 16, false, CW_VN_DESTROY, order[i], NULL));
        assert(!cw_venus_submit_record(&c, 0, 48, 16, false, CW_VN_DESTROY, order[i], NULL));
        assert(!cw_venus_submit(&c, 0, 56, 24, true));
        assert(!cw_venus_submit_record(&c, 0, 188, 156, false, CW_VN_CREATE, 6, NULL));
        assert(cw_venus_blob_detach(cw_venus_blob_find(&book, order[i]), &c));
        cw_venus_context closed = c;
        closed.detached = closed.attached;
        assert(cw_venus_closed_role(&closed) == (i == 3 ? CW_VENUS_RENDER : CW_VENUS_INVALID));
    }
    assert(c.liveRings == 1 && c.submits == 11 && c.fences == 1 && c.terminal);
}

int main(void) {
    const uint64_t heap = UINT64_C(128) << 20;
    assert(heap <= CW_VENUS_DEVICE_BYTES);
    assert(cw_venus_room(197001216, heap, CW_VENUS_GAME_BYTES));
    assert(cw_venus_room(CW_VENUS_GAME_BYTES - heap, heap, CW_VENUS_GAME_BYTES));
    assert(!cw_venus_room(CW_VENUS_GAME_BYTES - heap + 1, heap, CW_VENUS_GAME_BYTES));
    assert(!cw_venus_room(0, UINT64_MAX, CW_VENUS_GAME_BYTES));
    assert(!cw_venus_room(UINT64_MAX, 1, CW_VENUS_GAME_BYTES));
    assert(!cw_venus_room(0, 0, CW_VENUS_GAME_BYTES));
    assert(CW_VENUS_APERTURE_BYTES >= CW_VENUS_GAME_BYTES);
    assert((CW_VENUS_APERTURE_BYTES & (CW_VENUS_APERTURE_BYTES - 1)) == 0);
    ring_commands();
    interleaved_blobs();
    multiple_rings();
#ifdef CW_VENUS_WAKE
    wake_hints();
#endif
#ifdef CW_VENUS_AETHER
    acquire_pages();
    submit_reply();
    submit_span();
#endif
    assert(cw_venus_reply_order(258, 515, 16384, 2));
    assert(cw_venus_reply_order(258, 258, 16384, 1));
    assert(!cw_venus_reply_order(258, 515, 16384, 1));
    assert(!cw_venus_reply_order(258, 515, 0, 2));
    assert(!cw_venus_reply_order(258, 519, 16384, 2));
    assert(!cw_venus_reply_order(521, 515, 16384, 2));
    assert(cw_venus_context_room(3, false));
    assert(!cw_venus_context_room(4, false));
    assert(cw_venus_context_room(4, true));
    assert(!cw_venus_context_room(5, true));
    cw_venus_context shared = {.active = true};
    assert(!cw_venus_frame_create(&shared, CW_VENUS_FRAME_BYTES, true, true));
    assert(!cw_venus_frame_create(&shared, CW_VENUS_FRAME_BYTES, false, false));
    assert(!cw_venus_frame_create(&shared, CW_VENUS_FRAME_BYTES - 16384, false, true));
    assert(cw_venus_frame_create(&shared, CW_VENUS_FRAME_BYTES, false, true));
    shared.frameSlot = true;
    shared.created = shared.attached = 1;
    assert(!cw_venus_frame_create(&shared, CW_VENUS_FRAME_BYTES, false, true));
    assert(!cw_venus_submit(&shared, 0, 172, 140, false));
    assert(cw_venus_closed_role(&shared) == CW_VENUS_INVALID);
    shared.detached = 1;
    assert(cw_venus_closed_role(&shared) == CW_VENUS_FRAME);
    shared.submits = 1;
    assert(cw_venus_closed_role(&shared) == CW_VENUS_INVALID);

    cw_venus_blob_book book = {0};
    cw_venus_context setup = {.active=true, .id=3, .lifetime=1};
    cw_venus_blob *primary = setup_ring(&book, &setup);
    assert(!cw_venus_submit(&setup, 1, 32, 0, false));
    assert(cw_venus_submit_record(&setup, 0, 172, 140, false, CW_VN_CREATE, 1, primary));
    assert(cw_venus_submit(&setup, 0, 56, 24, false));

    // An adapter inquiry can synchronize its control queues before there
    // is any device storage. Other contexts may already be rendering.
    setup.created = setup.attached = 4;
    assert(!cw_venus_submit(&setup, 1, 56, 24, true));
    assert(!cw_venus_submit(&setup, 1, 32, 1, false));
    assert(!cw_venus_submit(&setup, 0, 32, 0, false));
    assert(cw_venus_submit(&setup, 1, 32, 0, false));
    assert(setup.setupFences == 1 && setup.fences == 1 && setup.submits == 3);
    cw_venus_context draw = setup;
    assert(cw_venus_submit(&setup, 0, 56, 24, false));
    assert(cw_venus_submit_record(&setup, 0, 48, 16, false, CW_VN_DESTROY, 1, NULL));
    assert(!cw_venus_submit_record(&setup, 0, 48, 16, false, CW_VN_DESTROY, 1, NULL));
    assert(!cw_venus_submit(&setup, 1, 32, 0, true));
    assert(cw_venus_closed_role(&setup) == CW_VENUS_INVALID);
    setup.detached = 4;
    assert(cw_venus_closed_role(&setup) == CW_VENUS_PROBE);

    // A setup fence must not qualify as prior device work for final sync.
    draw.created = draw.attached = 5;
    draw.deviceBlobs = 1;
    draw.detached = 1;
    assert(!cw_venus_submit(&draw, 1, 56, 24, false));
    draw.detached = 5;
    assert(cw_venus_closed_role(&draw) == CW_VENUS_INVALID);
    draw.detached = 0;
    // A real readback produces UNMAP -> fenced SUBMIT -> UNREF. A normal
    // reply-order check alone cannot certify that the context is still live.
    assert(!cw_venus_submit_order(&draw, 258, 16384, 2, 16384, 24));
    assert(cw_venus_submit(&draw, 1, 56, 24, true));
    draw.detached = 1;
    assert(cw_venus_submit_order(&draw, 258, 16384, 2, 16384, 24));
    assert(!cw_venus_submit_order(&draw, 258, 16384, 1, 16384, 24));
    assert(!cw_venus_submit_order(&draw, 258, 0, 2, 16384, 24));
    assert(!cw_venus_submit_order(&draw, 258, 16384, 2, 0, 24));
    assert(!cw_venus_submit_order(&draw, 521, 16384, 2, 16384, 24));
    assert(!cw_venus_submit_order(&draw, 258, 16384, 2, 16384, 16));
    assert(cw_venus_submit(&draw, 1, 56, 24, false));
    assert(!cw_venus_submit_order(&draw, 258, 16384, 2, 16384, 24));
    assert(!cw_venus_submit(&draw, 1, 56, 24, false));
    assert(cw_venus_submit_record(&draw, 0, 48, 16, false, CW_VN_DESTROY, 1, NULL));
    assert(!cw_venus_submit_order(&draw, 258, 16384, 2, 16384, 24));
    draw.detached = 5;
    assert(cw_venus_closed_role(&draw) == CW_VENUS_RENDER);
    assert(draw.fences == 3 && draw.setupFences == 1 && draw.finalSync);
    return 0;
}
