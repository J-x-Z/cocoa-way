#import "runtime.h"
#include <spawn.h>
#include <sys/wait.h>
#include <time.h>
/* One bounded byte stream for the two inherited log descriptors. Only
 * the existing supervisor owns the file. No timer or worker in the VM. */
#ifndef CW_JOURNAL_H
#define CW_JOURNAL_H
#include <errno.h>
#include <fcntl.h>
#include <stdbool.h>
#include <stdint.h>
#include <sys/event.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

enum { CW_JOURNAL_WINDOW = 256 * 1024, CW_JOURNAL_BATCH = 65536 };
typedef struct {
    int source, sink, events, phaseIn, phaseOut;
    uint8_t phase;
    uint64_t bytes, writes, large;
    bool eof, failed;
} CWJournal;

#define CW_JOURNAL_INIT { .source = -1, .sink = -1, .events = -1, .phaseIn = -1, .phaseOut = -1 }

static void cw_drop_output(CWJournal *j) {
    if (j->sink >= 0) close(j->sink);
    j->sink = -1;
    if (j->phaseOut >= 0) close(j->phaseOut);
    j->phaseOut = -1;
}
static void cw_journal_close(CWJournal *j) {
    cw_drop_output(j);
    if (j->source >= 0) close(j->source);
    if (j->events >= 0) close(j->events);
    if (j->phaseIn >= 0) close(j->phaseIn);
    j->phaseIn = j->source = j->events = -1;
}

static int cw_high(int fd) {
    if (fd < 0) return -1;
    int high = fcntl(fd, F_DUPFD_CLOEXEC, 10);
    close(fd);
    return high;
}

// Private host-only phase pipe, never guest serial or event text. The
// original watchdog handles cancellation and quotas in every phase.
static bool cw_phase_open(CWJournal *j) {
    int ends[2];
    if (pipe(ends)) return false;
    j->phaseIn = cw_high(ends[0]);
    j->phaseOut = cw_high(ends[1]);
    return j->phaseIn >= 0 && j->phaseOut >= 0 &&
           fcntl(j->phaseIn, F_SETFL, O_NONBLOCK) == 0;
}

static bool cw_phase_read(CWJournal *j, uint64_t now, uint64_t *deadline) {
    while (j->phaseIn >= 0) {
        uint8_t next = 0;
        ssize_t n = read(j->phaseIn, &next, 1);
        if (n < 0) {
            if (errno == EINTR) continue;
            return errno == EAGAIN;
        }
        if (!n) {
            close(j->phaseIn);
            j->phaseIn = -1;
            // Also bound an early close without a viewer-exit notification.
            if (j->phase != 2) *deadline = MIN(*deadline, now + 20000000000ULL);
            break;
        }
        if (next == 1 && j->phase == 0) *deadline = UINT64_MAX;
        else if (next == 2 && j->phase < 2) *deadline = now + 20000000000ULL;
        else return false;
        j->phase = next;
    }
    return true;
}

static bool cw_journal_open(CWJournal *j) {
    int ends[2];
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, ends)) return false;
    j->source = cw_high(ends[0]);
    j->sink = cw_high(ends[1]);
    j->events = cw_high(kqueue());
    int size = CW_JOURNAL_WINDOW;
    struct kevent change;
    EV_SET(&change, j->source, EVFILT_READ, EV_ADD | EV_ENABLE, NOTE_LOWAT,
           CW_JOURNAL_WINDOW / 2, NULL);
    if (j->source < 0 || j->sink < 0 || j->events < 0 ||
        fcntl(j->source, F_SETFL, O_NONBLOCK) < 0 ||
        setsockopt(j->source, SOL_SOCKET, SO_RCVBUF, &size, sizeof(size)) ||
        setsockopt(j->sink, SOL_SOCKET, SO_SNDBUF, &size, sizeof(size)) ||
        kevent(j->events, &change, 1, NULL, 0, NULL) < 0) {
        cw_journal_close(j);
        return false;
    }
    return true;
}

/* The existing cancellation / disk watchdog still gets its turn at
 * least once per batch. On a short file write retain the suffix. */
static bool cw_journal_drain(CWJournal *j, int out, int serial, uint64_t limit) {
    if (j->source < 0) return true; /* unmodified provider */
    if (j->failed || j->eof) return !j->failed;
    unsigned char data[CW_JOURNAL_BATCH];
    for (unsigned n = 0; n < 8; ++n) {
        ssize_t got = recv(j->source, data, sizeof(data), 0);
        if (got < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) return true;
        if (got < 0 && errno == EINTR) continue;
        if (got == 0) { j->eof = true; return true; }
        struct stat s;
        if (got < 0 || fstat(serial, &s) || s.st_size < 0 ||
            (uint64_t)s.st_size > limit || j->bytes > limit - (uint64_t)s.st_size ||
            (uint64_t)got > limit - (uint64_t)s.st_size - j->bytes) goto failed;
        for (size_t off = 0; off < (size_t)got;) {
            ssize_t put = write(out, data + off, (size_t)got - off);
            if (put < 0 && errno == EINTR) continue;
            if (put <= 0) goto failed;
            off += (size_t)put;
            j->bytes += (size_t)put;
            j->writes++;
        }
    }
    return true;
failed:
    j->failed = true;
    return false;
}

static bool cw_journal_wait(CWJournal *j) {
    if (j->events < 0 || j->eof || j->failed) {
        usleep(100000);
        return !j->failed;
    }
    /* Original 100 ms watchdog, or >=128 KiB queued (post-stop burst).
     * Waking on an individual reply would move the scheduling penalty. */
    struct kevent e;
    const struct timespec timeout = { 0, 100000000 };
    int n = kevent(j->events, NULL, 0, &e, 1, &timeout);
    if (n == 0 || (n < 0 && errno == EINTR)) return true;
    if (n != 1 || (e.flags & EV_ERROR) || e.filter != EVFILT_READ ||
        e.ident != (uintptr_t)j->source) {
        j->failed = true;
        return false;
    }
    if (e.data >= CW_JOURNAL_WINDOW / 2) j->large++;
    return true;
}

static bool cw_journal_finish(CWJournal *j, int out, int serial, uint64_t limit) {
    if (j->source < 0) return true;
    /* Waitpid and group shutdown have run. A forgotten writer, unread
     * bytes, bad file size or missed EOF invalidates the entire capture. */
    struct stat s;
    return cw_journal_drain(j, out, serial, limit) && j->eof && !j->failed &&
           !fstat(out, &s) && s.st_size > 0 && (uint64_t)s.st_size == j->bytes;
}
#endif


volatile sig_atomic_t interrupted;

int cancelled(Session *s) {
    if (interrupted) return 128 + interrupted;
    if (getppid() != s->parent) return 129;
    return 0;
}

uint64_t freeBytes(int fd) {
    struct statfs fs;
    return fstatfs(fd, &fs) ? 0 : fs.f_bavail * (uint64_t)fs.f_bsize;
}

BOOL budget(Session *s) {
    uint64_t now = freeBytes(s->lease);
    if (s->available > now && s->available - now > s->peak) s->peak = s->available - now;
    // Other builds on this volume are not writes by the guest. Keep their
    // effect observable, but gate admission on real free space.
    return s->reserve && now > s->reserve;
}

static int abovePorts(int fd) {
    if (fd < 0 || fd > 4) return fd;
    int result = fcntl(fd, F_DUPFD_CLOEXEC, 10);
    close(fd);
    return result;
}

static int logfile(NSString *dir, NSString *name) {
    NSString *path = CW_JOIN(dir, name);
    return abovePorts(open(CW_PATH(path), O_RDWR | O_APPEND | O_EXCL | O_CREAT | O_NOFOLLOW | O_CLOEXEC, 0600));
}

static BOOL limits(Session *s, int out, int serial, BOOL provider) {
    struct stat h, g;
    return !fstat(out, &h) && !fstat(serial, &g) && h.st_nlink == 1 && g.st_nlink == 1 &&
        (uint64_t)h.st_size + (uint64_t)g.st_size <= (provider ? MIB : CW_LOG_LIMIT) &&
        budget(s);
}

static uint64_t ticks(void) { return clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW); }

static int monitor(Session *s, pid_t child, int out, int serial, BOOL provider, CWJournal *j) {
    uint64_t deadline = ticks() + (provider ? 15ULL : 165ULL)*1000000000ULL, grace = 0;
    int reason = 0;
    // Keep the leader unreaped until the last group signal. No PID reuse window.
    for (;;) {
        siginfo_t info = {0};
        int result = waitid(P_PID, (id_t)child, &info, WEXITED | WNOHANG | WNOWAIT);
        if (result < 0 && errno == EINTR) continue;
        if (result < 0) {
            if (errno == ECHILD) return 125;
            reason = 125;
            break;
        }
        uint64_t now = ticks();
        if (!reason) {
            reason = cancelled(s);
            uint8_t previous = j->phase;
            if (!reason && !cw_phase_read(j, now, &deadline)) reason = 125;
            if (!reason && j->phase != previous)
                cwPanelStep(s, j->phase == 1 ? CW_ACTIVE : CW_CLOSING);
            if (!reason && now >= deadline) reason = 124;
            if (!reason && !limits(s, out, serial, provider)) reason = 125;
        }
        // Continue draining during graceful cancellation: the viewer may
        // still owe acknowledgements and the renderer must finish its fences.
        if (!cw_journal_drain(j, out, serial, CW_LOG_LIMIT) && !reason) reason = 125;
        if (info.si_pid == child) break;
        if (reason && !grace) {
            (void)kill(child, SIGTERM);
            grace = now + ((provider || reason == 125) ? 1ULL : 13ULL)*1000000000ULL;
        }
        if (grace && (now >= grace || !limits(s, out, serial, provider))) {
            s->forced = YES;
            break;
        }
        if (!cw_journal_wait(j) && !reason) reason=125;
    }
    (void)kill(-child, SIGKILL);
    int status = 0;
    pid_t got;
    do got = waitpid(child, &status, 0); while (got < 0 && errno == EINTR);
    s->reaped = got == child;
    if (!s->reaped || !cw_journal_finish(j,out,serial,CW_LOG_LIMIT) ||
        !limits(s, out, serial, provider)) return 125;
    if (cancelled(s)) return cancelled(s);
    if (reason) return reason;
    return WIFEXITED(status) ? WEXITSTATUS(status) : (WIFSIGNALED(status) ? 128 + WTERMSIG(status) : 125);
}

int supervise(Session *s, NSString *rt, NSString *dir, BOOL provider) {
    if (cancelled(s)) return cancelled(s);
    NSString *exe = CW_JOIN(rt, @"g2-host");
    NSString *dyld = [@"DYLD_LIBRARY_PATH=" stringByAppendingString:CW_JOIN(rt, @"provider")];
    NSString *home = [@"HOME=" stringByAppendingString:dir];
    NSString *fixed = [@"CFFIXED_USER_HOME=" stringByAppendingString:dir];
    NSString *temp = [NSString stringWithFormat:@"TMPDIR=%@/tmp/", dir];
    char *env[] = {"LC_ALL=C", "PATH=/usr/bin:/bin", (char *)CW_PATH(home), (char *)CW_PATH(fixed),
                   (char *)CW_PATH(temp), (char *)CW_PATH(dyld), NULL};
    BOOL saves = !provider && s->saveNonce;
    char *args[] = {(char *)CW_PATH(exe), provider ? "provider" : "interactive",
                    saves ? "--local-saves-v1" : NULL, saves ? (char *)s->saveNonce : NULL, NULL};
    int out = logfile(dir, provider ? @"provider.log" : @"events.log");
    int serial = logfile(dir, provider ? @"provider.serial" : @"serial.log");
    int lease = fcntl(s->lease, F_DUPFD_CLOEXEC, 10);
    posix_spawn_file_actions_t actions;
    posix_spawnattr_t attrs;
    int status = 125;
    CWJournal journal = CW_JOURNAL_INIT;
    if (!provider && (!cw_journal_open(&journal) || !cw_phase_open(&journal))) goto done;
    int stream = provider ? out : journal.sink;
    if (out < 0 || serial < 0 || lease < 0 || !limits(s, out, serial, provider) ||
        posix_spawn_file_actions_init(&actions)) goto done;
    if (posix_spawnattr_init(&attrs)) goto drop;
    sigset_t empty, def;
    sigemptyset(&empty);
    sigemptyset(&def);
    sigaddset(&def, SIGTERM); sigaddset(&def, SIGINT); sigaddset(&def, SIGHUP); sigaddset(&def, SIGPIPE);
    pid_t child;
    if (!posix_spawnattr_setflags(&attrs, POSIX_SPAWN_CLOEXEC_DEFAULT | POSIX_SPAWN_SETPGROUP |
                                     POSIX_SPAWN_SETSIGMASK | POSIX_SPAWN_SETSIGDEF) &&
        !posix_spawnattr_setsigmask(&attrs, &empty) && !posix_spawnattr_setsigdefault(&attrs, &def) &&
        !posix_spawnattr_setpgroup(&attrs, 0) &&
        !posix_spawn_file_actions_addchdir_np(&actions, CW_PATH(dir)) &&
        !posix_spawn_file_actions_addopen(&actions, 0, "/dev/null", O_RDONLY, 0) &&
        !posix_spawn_file_actions_adddup2(&actions, stream, 1) &&
        !posix_spawn_file_actions_adddup2(&actions, stream, 2) &&
        !posix_spawn_file_actions_adddup2(&actions, serial, 3) &&
        !posix_spawn_file_actions_adddup2(&actions, lease, 4) &&
        (provider || !posix_spawn_file_actions_adddup2(&actions, journal.phaseOut, 5)) && !cancelled(s) &&
        !posix_spawn(&child, args[0], &actions, &attrs, args, env)) {
        s->spawned = YES;
        s->reaped = NO;
        cw_drop_output(&journal);
        status = monitor(s, child, out, serial, provider, &journal);
    }
    posix_spawnattr_destroy(&attrs);
drop:
    posix_spawn_file_actions_destroy(&actions);
done:
    cw_journal_close(&journal);
    if (out >= 0) close(out);
    if (serial >= 0) close(serial);
    if (lease >= 0) close(lease);
    return cancelled(s) ?: status;
}
