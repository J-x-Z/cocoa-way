/* Darwin only. No bind/connect, pathname, descriptor scan or fallback. */
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>

#include <stdatomic.h>

enum { RENDER = 188, SLOT = 189 };
static _Atomic int renderer = -1;

static int separate(const char *key, int from) {
    const char *s = getenv(key);
    if (!s) return 1;
    char *end;
    long fd = strtol(s, &end, 10);
    struct stat own, other;
    return *s && !*end && fd > 2 && fd <= 0x7fffffff && fd != from &&
        !fstat(from, &own) && !fstat((int)fd, &other) &&
        (own.st_dev != other.st_dev || own.st_ino != other.st_ino);
}

static int channel(int fd, int nonblocking) {
    int flags = fcntl(fd, F_GETFL), type = 0, one = 1;
    struct stat st;
    struct sockaddr_un a = {0}, b = {0};
    socklen_t an = sizeof a, bn = sizeof b, n = sizeof type;
    unsigned char byte;
    if (flags < 0 || fcntl(fd, F_GETFD) != 0 || fstat(fd, &st) ||
        !S_ISSOCK(st.st_mode) || st.st_uid != geteuid() ||
        getsockopt(fd, SOL_SOCKET, SO_TYPE, &type, &n) || type != SOCK_STREAM ||
        getsockname(fd, (void *)&a, &an) || getpeername(fd, (void *)&b, &bn) ||
        a.sun_family != AF_UNIX || b.sun_family != AF_UNIX ||
        an != sizeof(struct sockaddr) || bn != an ||
        memcmp(a.sun_path, (char[sizeof a.sun_path]){0}, sizeof a.sun_path) ||
        memcmp(b.sun_path, (char[sizeof b.sun_path]){0}, sizeof b.sun_path) ||
        recv(fd, &byte, 1, MSG_PEEK | MSG_DONTWAIT) != -1 || errno != EAGAIN ||
        !separate("CW_INPUT_FD", fd) || !separate("CW_FRAME_NOTIFY_FD", fd) ||
        fcntl(fd, F_SETFD, FD_CLOEXEC) ||
        fcntl(fd, F_SETFL, nonblocking ? flags | O_NONBLOCK : flags & ~O_NONBLOCK) ||
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof one)) return -1;
    return fd;
}

static int match(const char *key, const char *expected) {
    const char *s = getenv(key);
    return s && strcmp(s, expected) == 0;
}

/* Called once, before any threads, children, VM or renderer. */
int cwnc_adopt(void) {
    if (!match("CW_CWN_CLOSE_FD", "189") || !match("CW_NPT_RENDER_FD", "188") ||
        !match("BRIDGEVM_VIRTIO_GPU", "1") || !match("BRIDGEVM_VIRTIO_GPU_3D", "1") ||
        getenv("CW_R9_INPUT_FD") || getenv("CW_GUEST_DIAG_FD") || getenv("CW_V6_FD") ||
        getenv("CW_GPU_LAB_V4") || getenv("CW_GPU_LAB_V7") || getenv("CW_V5_FD") ||
        getenv("CW_V7_INPUT_FD") || getenv("CW_V7_MODE") || getenv("RENDER_SERVER_EXEC_PATH") ||
        !separate("CW_CWN_CLOSE_FD", RENDER) || channel(RENDER, 0) < 0 || channel(SLOT, 1) < 0 ||
        unsetenv("CW_CWN_CLOSE_FD") || unsetenv("CW_NPT_RENDER_FD")) return -1;
    /* A negative get_server_fd would otherwise spawn the compiled-in server.
     * Only this helper gets an empty executable path, never the real server. */
    if (setenv("RENDER_SERVER_EXEC_PATH", "", 1)) return -1;
    atomic_store(&renderer, RENDER);
    return SLOT;
}

/* Transfer the connected stream to the pinned virgl ABI exactly once. */
int cwnc_take_renderer(unsigned version) {
    int fd = atomic_exchange(&renderer, -1);
    if (version != 0 && fd >= 0) {
        close(fd);
        return -1;
    }
    return fd;
}

/* Only the readiness thread blocks. shutdown(SHUT_RDWR) also wakes it. */
int cwnc_wait(int fd) {
    struct pollfd p = { .fd = fd, .events = POLLIN };
    int n;
    do { n = poll(&p, 1, -1); } while (n == -1 && errno == EINTR);
    return n == 1 && (p.revents & POLLIN) && !(p.revents & (POLLHUP | POLLERR | POLLNVAL));
}
