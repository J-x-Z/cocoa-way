#include <stdint.h>

enum { HZ = 30 };

// QPC ticks relative to frame 0. Round each absolute deadline up, not each period.
static int64_t deadline(int64_t slot, int64_t hz) {
    return (slot / HZ) * hz + ((slot % HZ) * hz + HZ - 1) / HZ;
}

static int64_t next_slot(int64_t last, int64_t elapsed, int64_t hz) {
    int64_t past = (elapsed / hz) * HZ + (elapsed % hz) * HZ / hz;
    return (past > last ? past : last) + 1;
}

#ifdef _WIN32
typedef struct {
    HANDLE timer;
    const char *mode;
    int64_t slot, skipped;
} Pacer;

static Pacer open_pacer(void) {
    DWORD access = TIMER_MODIFY_STATE | SYNCHRONIZE;
    Pacer p = {.mode = "high_res_request"};
    p.timer = CreateWaitableTimerExW(NULL, NULL, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, access);
    if (!p.timer) {
        p.timer = CreateWaitableTimerExW(NULL, NULL, 0, access);
        p.mode = p.timer ? "regular" : "sleep";
    }
    return p;
}

static void pace(Pacer *p, int64_t start, int64_t hz) {
    int64_t elapsed = now() - start;
    int64_t slot = next_slot(p->slot, elapsed, hz);
    p->skipped += slot - p->slot - 1;
    p->slot = slot;
    int64_t target = deadline(slot, hz);
    while (elapsed < target) {
        int64_t ticks = target - elapsed;
        LARGE_INTEGER due = {.QuadPart = -((ticks * 10000000 + hz - 1) / hz)};
        if (p->timer) {
            if (!SetWaitableTimer(p->timer, &due, 0, NULL, NULL, FALSE) ||
                WaitForSingleObject(p->timer, 1000) != WAIT_OBJECT_0) {
                CloseHandle(p->timer);
                p->timer = NULL;
                p->mode = "sleep_fallback";
            }
        } else {
            Sleep((DWORD)((ticks * 1000 + hz - 1) / hz));
        }
        elapsed = now() - start;
    }
}

__attribute__((format(printf, 1, 2)))
static void paced_log(const char *format, ...) {
    va_list args;
    va_start(args, format);
    __stdio_common_vfprintf(0, stderr, format, NULL, args);
    va_end(args);
    fflush(stderr);
}
#endif
