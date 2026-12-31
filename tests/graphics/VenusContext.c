// Build with a C11 compiler. This is a per-context lifecycle, not a GPU measurement.
#include "../../native/graphics/core/venus_context.h"
#include <assert.h>
#include <string.h>

// Optional: -DCW_VENUS_AETHER and the same dispatch.o used by the launcher.
#ifdef CW_VENUS_AETHER
#include "../../native/graphics/venus/dispatch.h"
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
    assert(!cw_venus_ring_confirm(&book, 4, b));
    assert(!cw_venus_ring_confirm(&book, 5, d));
    assert(cw_venus_ring_confirm(&book, 5, b) == 1);
    assert(cw_venus_ring_confirm(&book, 4, d) == 2);
    assert(!cw_venus_ring_confirm(&book, 4, d));
    cw_venus_ring_forget(&book, 5, b.resource);
    assert(!cw_venus_ring_confirm(&book, 5, d));
    cw_venus_ring_forget(&book, 4, 0);
    assert(cw_venus_ring_confirm(&book, 4, b) == 1);
}

static void multiple_rings(void) {
    cw_venus_context c = {.active=true, .created=2, .attached=2};
    assert(!cw_venus_submit(&c, 0, 172, 140, false));
    assert(cw_venus_submit_record(&c, 0, 172, 140, false, CW_VN_CREATE, 1));
    assert(cw_venus_submit(&c, 0, 56, 24, false));
    c.deviceBlobs = 1;
    c.created = c.attached = 7;
    assert(cw_venus_submit(&c, 1, 56, 24, true));
    for (unsigned i = 2; i <= 5; ++i) {
        assert(!cw_venus_submit_record(&c, 0, 188, 156, true, CW_VN_CREATE, i + 1));
        assert(cw_venus_submit_record(&c, 0, 188, 156, true, CW_VN_CREATE, i));
        assert(!cw_venus_submit_record(&c, 0, 188, 156, true, CW_VN_CREATE, i));
    }
    const unsigned order[] = {3,5,4,2};
    for (unsigned i = 0; i < 4; ++i) {
        cw_venus_context before = c;
        assert(!cw_venus_submit(&c, 0, 48, 16, false));
        assert(!cw_venus_submit_record(&c, 0, 48, 16, false, CW_VN_DESTROY, 6));
        assert(!cw_venus_submit_record(&c, 1, 48, 16, false, CW_VN_DESTROY, order[i]));
        assert(!cw_venus_submit_record(&c, 0, 56, 24, false, CW_VN_DESTROY, order[i]));
        assert(!memcmp(&before, &c, sizeof c));
        assert(cw_venus_submit_record(&c, 0, 48, 16, false, CW_VN_DESTROY, order[i]));
        assert(!cw_venus_submit_record(&c, 0, 48, 16, false, CW_VN_DESTROY, order[i]));
        assert(!cw_venus_submit(&c, 0, 56, 24, true));
        assert(!cw_venus_submit_record(&c, 0, 188, 156, false, CW_VN_CREATE, 6));
        ++c.detached;
        cw_venus_context closed = c;
        closed.detached = closed.attached;
        assert(cw_venus_closed_role(&closed) == (i == 3 ? CW_VENUS_RENDER : CW_VENUS_INVALID));
    }
    assert(c.liveRings == 1 && c.submits == 11 && c.fences == 1 && c.terminal);
}

int main(void) {
    ring_commands();
    multiple_rings();
#ifdef CW_VENUS_WAKE
    wake_hints();
#endif
#ifdef CW_VENUS_AETHER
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

    cw_venus_context setup = {.active = true, .created = 2, .attached = 2};
    assert(!cw_venus_submit(&setup, 1, 32, 0, false));
    assert(cw_venus_submit_record(&setup, 0, 172, 140, false, CW_VN_CREATE, 1));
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
    assert(cw_venus_submit_record(&setup, 0, 48, 16, false, CW_VN_DESTROY, 1));
    assert(!cw_venus_submit_record(&setup, 0, 48, 16, false, CW_VN_DESTROY, 1));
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
    assert(cw_venus_submit_record(&draw, 0, 48, 16, false, CW_VN_DESTROY, 1));
    assert(!cw_venus_submit_order(&draw, 258, 16384, 2, 16384, 24));
    draw.detached = 5;
    assert(cw_venus_closed_role(&draw) == CW_VENUS_RENDER);
    assert(draw.fences == 3 && draw.setupFences == 1 && draw.finalSync);
    return 0;
}
