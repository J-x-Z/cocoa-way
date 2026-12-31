/* Single-window, virtual-clock observer. stdin is validated by aether-d9.py. */
#include "gfx_pool.h"
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "D9: %s\n", #x); exit(1); } } while (0)

static void *pace;
static uint64_t pending, ready, flight, ticket, wake = UINT64_MAX;
static uint64_t unmatched, cancelled;
static int already_done, waiting;

static void poll_at(uint64_t now) {
    for (;;) {
        uint64_t out[6];
        int action = ag_pace_poll(pace, now, out);
        switch (action) {
        case AG_PACE_INPUT:
            continue;
        case AG_PACE_DROP:
            CHECK(pending && pending == out[1]);
            pending = 0;
            continue;
        case AG_PACE_SUBMIT:
            CHECK(!ticket && out[4] && pending && pending == out[1] && now >= ready);
            /* A recorded completion before this decision cannot be backdated.
             * Retire this hypothetical ticket as an error, never as a sample. */
            if (already_done) {
                CHECK(!ag_pace_finish(pace, out[4], now, -1));
                cancelled++;
            } else {
                flight = pending;
                ticket = out[4];
                printf("%" PRIu64 "\n", now - ready);
            }
            pending = 0;
            continue;
        case AG_PACE_IDLE:
        case AG_PACE_WAIT:
        case AG_PACE_BLOCKED:
            waiting = action == AG_PACE_WAIT;
            wake = out[3];
            CHECK(wake > now);
            return;
        default:
            CHECK(0);
        }
    }
}

int main(int argc, char **argv) {
    int strict = argc == 3 && !strcmp(argv[2], "--strict");
    CHECK(argc == 2 || strict);
    uint64_t period = strtoull(argv[1], NULL, 10);
    pace = ag_pace_new(1, 1);
    CHECK(pace && !ag_pace_window(pace, 0, AG_PACE_LOW_LATENCY, period, period, AG_PACE_GAME));
    CHECK(ag_pace_depth(pace, 0) == 1);

    char kind[8];
    uint64_t serial, now, last = 0, processed = 0;
    int n;
    while ((n = scanf(" %7[a-z],%" SCNu64 ",%" SCNu64, kind, &serial, &now)) == 3) {
        CHECK(last <= now && now < UINT64_MAX);
        /* Finite timers win ties. Each poll_at drains this instant before advancing. */
        while (wake != UINT64_MAX && wake <= now) poll_at(wake);
        last = now;
        if (!strcmp(kind, "offer")) {
            CHECK(!ag_pace_offer(pace, 0, serial, now, 0, 1));
            pending = serial;
            ready = now;
            already_done = 0;
        } else if (!strcmp(kind, "input")) {
            CHECK(!ag_pace_input(pace, 0, now));
        } else {
            CHECK(!strcmp(kind, "finish") && serial);
            if (serial == flight) {
                CHECK(ticket && !ag_pace_finish(pace, ticket, now, 0));
                ticket = flight = 0;
            } else {
                unmatched++;
                if (strict) break;
                if (serial == pending) already_done = 1;
            }
        }
        poll_at(now);
        processed++;
    }
    CHECK((n == EOF || (strict && unmatched)) && !ferror(stdin));
    /* Snapshot before cleanup: never advance past EOF or an incompatible finish. */
    CHECK(ag_pace_stat(pace, AG_PACE_INFLIGHT) == !!ticket);
    CHECK(ag_pace_stat(pace, AG_PACE_ERRORS) == cancelled);
    printf("{");
    if (strict) {
        CHECK(!cancelled);
        printf("\"processed_events\":%" PRIu64 ",\"first_incompatible\":", processed);
        if (unmatched) {
            printf("{\"serial\":%" PRIu64 ",\"finish_ns\":%" PRIu64
                   ",\"earliest_submit_ns\":", serial, now);
            if (serial == pending && !ticket && waiting && wake != UINT64_MAX)
                printf("%" PRIu64, wake);
            else
                printf("null");
            printf("},");
        } else {
            printf("null,");
        }
    }
    printf("\"submit\":%" PRIu64 ",\"matched_finish\":%" PRIu64
           ",\"finish_without_ticket\":%" PRIu64 ",\"cancelled_past_finish\":%" PRIu64
           ",\"replaced\":%" PRIu64 ",\"drop\":%" PRIu64 ",\"blocked_polls\":%" PRIu64
           ",\"input\":%" PRIu64 ",\"peak\":%" PRIu64
           ",\"pending_serial_at_eof\":%" PRIu64 ",\"inflight_serial_at_eof\":%" PRIu64 "}\n",
           ag_pace_stat(pace, AG_PACE_SUBMISSIONS), ag_pace_stat(pace, AG_PACE_COMPLETIONS) - cancelled,
           unmatched, cancelled, ag_pace_stat(pace, AG_PACE_REPLACED), ag_pace_stat(pace, AG_PACE_EXPIRED),
           ag_pace_stat(pace, AG_PACE_BACKPRESSURE), ag_pace_stat(pace, AG_PACE_INPUTS),
           ag_pace_stat(pace, AG_PACE_PEAK), pending, flight);
    if (ticket) CHECK(!ag_pace_finish(pace, ticket, last, -1));
    CHECK(!ag_pace_destroy(pace));
    return 0;
}
