/* Offline ABI 1 test: private host storage, no maps, devices or guest pointers. */
#include "gfx_image.h"
#include "gfx_pool.h"
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "pool:%d: %s\n", __LINE__, #x); exit(1); } } while (0)
enum { MIB = 1 << 20, PAGE = 16384, PREFIX = 11, BLOB = 8 * MIB };
_Alignas(PAGE) static uint8_t arena[64 * MIB];

static uint64_t replay(unsigned cap, unsigned prior, unsigned callback,
                       const unsigned *sizes, uint64_t previous_epoch) {
    void *p = ag_pool_new(arena, sizeof arena, cap * MIB, PREFIX + 1, cap);
    CHECK(p);
    uint64_t h[PREFIX], live = 0, offset = UINT64_MAX, next = 0;
    for (unsigned i = 0; i < PREFIX; i++) {
        CHECK(sizes[i] && sizes[i] <= BLOB && sizes[i] % PAGE == 0);
        CHECK(ag_pool_alloc(p, sizes[i], PAGE, 0, &h[i]) == AG_POOL_OK);
        live += sizes[i];
    }
    CHECK(ag_pool_stat(p, AG_POOL_USED) == live);
    if (previous_epoch) CHECK(ag_pool_retire(p, previous_epoch) == AG_POOL_STALE);
    uint64_t old = h[prior], start = ag_pool_offset(p, old);
    CHECK(ag_pool_size(p, old) == BLOB);

    /* A smaller, ineligible CW request still fits the raw 58 MiB arena. */
    uint64_t unused;
    int control = ag_pool_plan(p, BLOB - PAGE, PAGE, &unused);
    CHECK(control == (cap == 50 ? AG_POOL_AGAIN : AG_POOL_OK));

    /* Probe the request with all acknowledged leases still live. */
    int status = ag_pool_plan(p, BLOB, PAGE, &offset);
    CHECK(ag_pool_alloc(p, BLOB, PAGE, callback, &next) == status);
    CHECK(status == (cap == 50 ? AG_POOL_AGAIN : AG_POOL_OK));
    uint64_t peak = live + (status == AG_POOL_OK ? BLOB : 0);
    uint64_t accepted = ag_pool_stat(p, AG_POOL_ALLOCATIONS);
    CHECK(accepted == PREFIX + (status == AG_POOL_OK));
    CHECK(ag_pool_stat(p, AG_POOL_USED) == peak);
    if (status == AG_POOL_OK) CHECK(offset != start);
    else CHECK(!next && offset == UINT64_MAX);

    /* Bounded synthetic drain: independent queues and one external pin.
     * Reverse the last two events to exercise both reclamation gates. */
    CHECK(!ag_pool_retain(p, old));
    CHECK(!ag_pool_submit(p, old, 0, 1));
    CHECK(!ag_pool_submit(p, old, 1, 1));
    CHECK(!ag_pool_retire(p, old));
    CHECK(ag_pool_destroy(p) == AG_POOL_BUSY);
    uint64_t deferred = ag_pool_stat(p, AG_POOL_DEFERRED_BYTES);
    CHECK(deferred == BLOB);
    CHECK(!ag_pool_complete(p, 0, 1));
    CHECK(ag_pool_waiting(p, 1) == 1);
    if (cap == 50) CHECK(!ag_pool_release(p, old));
    else CHECK(!ag_pool_complete(p, 1, 1));
    CHECK(ag_pool_offset(p, old) == start && ag_pool_stat(p, AG_POOL_USED) == peak);
    if (cap == 50) {
        CHECK(ag_pool_plan(p, BLOB, PAGE, &offset) == AG_POOL_AGAIN);
        CHECK(!ag_pool_complete(p, 1, 1));
    } else CHECK(!ag_pool_release(p, old));
    CHECK(ag_pool_stat(p, AG_POOL_USED) == peak - BLOB);
    if (status == AG_POOL_AGAIN) {
        CHECK(!ag_pool_plan(p, BLOB, PAGE, &offset) && offset == start);
        CHECK(!ag_pool_alloc(p, BLOB, PAGE, callback, &next));
    }
    CHECK(ag_pool_offset(p, old) == UINT64_MAX && next != old);
    CHECK(ag_pool_retire(p, old) == AG_POOL_STALE);
    CHECK(ag_pool_offset(p, next) == offset && ag_pool_frame(p, next) == callback);
    h[prior] = next;
    for (unsigned i = 0; i < PREFIX; i++) CHECK(!ag_pool_retire(p, h[i]));
    CHECK(!ag_pool_stat(p, AG_POOL_USED) && !ag_pool_stat(p, AG_POOL_LIVE));
    CHECK(!ag_pool_stat(p, AG_POOL_REFS) && !ag_pool_stat(p, AG_POOL_DEFERRED));
    CHECK(ag_pool_stat(p, AG_POOL_PEAK) == peak);
    CHECK(ag_pool_stat(p, AG_POOL_STALLS) == (cap == 50));
    CHECK(ag_pool_stat(p, AG_POOL_ALLOCATIONS) == PREFIX + 1);
    CHECK(ag_pool_stat(p, AG_POOL_RECLAIMED) == PREFIX + 1);
    printf("{\"budget_mib\":%u,\"initial_status\":\"%s\",\"initial_allocations\":%" PRIu64
           ",\"control_plan\":\"%s\",\"deferred_bytes\":%" PRIu64
           ",\"peak_bytes\":%" PRIu64 ",\"stalls\":%" PRIu64 ",\"retries\":%d,"
           "\"allocations\":%" PRIu64 ",\"reclaimed\":%" PRIu64 ",\"final_bytes\":%" PRIu64 "}\n",
           cap, status == AG_POOL_OK ? "OK" : "AGAIN", accepted,
           control == AG_POOL_OK ? "OK" : "AGAIN", deferred, ag_pool_stat(p, AG_POOL_PEAK),
           ag_pool_stat(p, AG_POOL_STALLS), status == AG_POOL_AGAIN, ag_pool_stat(p, AG_POOL_ALLOCATIONS),
           ag_pool_stat(p, AG_POOL_RECLAIMED), ag_pool_stat(p, AG_POOL_USED));
    CHECK(!ag_pool_destroy(p));
    return h[0];
}

int main(void) {
    unsigned prior, callback, sizes[PREFIX];
    CHECK(AG_GRAPHICS_ABI == 1 && ag_graphics_abi() == AG_GRAPHICS_ABI);
    CHECK(scanf("%u%u", &prior, &callback) == 2 && prior < PREFIX);
    for (unsigned i = 0; i < PREFIX; i++) CHECK(scanf("%u", &sizes[i]) == 1);
    uint64_t first = replay(50, prior, callback, sizes, 0);
    replay(58, prior, callback, sizes, first);
    return 0;
}
