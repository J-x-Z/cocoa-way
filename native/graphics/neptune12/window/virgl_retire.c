/* Include instead of the pinned virgl render_worker.c on macOS.
 * The server owner selects a single child from the actual spawn record.
 * No child-side code or renderer thread waits here. */
#if !defined(__APPLE__) || !defined(CWN_RENDER_WORKER_SOURCE)
#error "Requires the Apple process-worker translation unit"
#endif
#define render_worker_destroy cwn_destroy_now
#include CWN_RENDER_WORKER_SOURCE
#undef render_worker_destroy
#include <time.h>

#if !defined(ENABLE_RENDER_SERVER_WORKER_PROCESS)
#error "A thread worker has no child exit notification"
#endif

/* Called on the same dispatch thread that created the record. The grant
 * must be consumed even if this child has already been reaped. */
extern bool cwn_take_display_child(pid_t pid);

void render_worker_destroy(struct render_worker_jail *jail, struct render_worker *worker)
{
    if (!worker->destroyed && cwn_take_display_child(worker->pid)) {
        /* DESTROY_CONTEXT and close(ctx_fd) travel on different sockets.
         * Give the renderer one bounded chance to join its ring and finish
         * native cleanup. Keep virgl's SIGCHLD queue and its only reaper. */
        const uint64_t start=clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        /* A native close can still be in the AppKit button animation when
         * both renderer sockets reach EOF. Wait for SIGCHLD, not a fixed
         * sleep. Keep the old bound outside the tracked window server. */
#ifdef CWN_TRACK_EXIT
        const uint64_t grace=500000000;
#else
        const uint64_t grace=125000000;
#endif
        int fd=render_worker_jail_get_sigchld_fd(jail);
        while (!worker->reaped && fd>=0) {
            if (!render_worker_jail_reap_workers(jail) || worker->reaped) break;
            uint64_t elapsed=clock_gettime_nsec_np(CLOCK_UPTIME_RAW)-start;
            if (elapsed>=grace) break;
            struct timespec remaining={.tv_nsec=(long)(grace-elapsed)};
            struct kevent event;
            int rc=kevent(fd,NULL,0,&event,1,&remaining);
            if (!rc || (rc<0 && errno!=EINTR) || (rc>0 && (event.flags & EV_ERROR))) break;
        }
        render_log("cwn-child: pid=%d reaped=%d wait_us=%llu", worker->pid, worker->reaped,
                   (unsigned long long)((clock_gettime_nsec_np(CLOCK_UPTIME_RAW)-start)/1000));
    }
    /* Unchanged forced cleanup on timeout, unsupported mode or failure. */
    cwn_destroy_now(jail,worker);
}
