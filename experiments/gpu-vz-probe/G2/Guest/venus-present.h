#pragma once
// The guest retains the surface until the Host acknowledges Metal completion.
#include <errno.h>
#include <stdint.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <linux/vm_sockets.h>
#include <unistd.h>

enum { PRESENT_PORT = 31920, PRESENT_MAGIC = 0x32505247,
       INPUT_PORT = 31921, INPUT_MAGIC = 0x314b3247 };

static int lab_socket(uint32_t port)
{
    int fd = socket(AF_VSOCK, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (fd < 0) return -1;
    const struct timeval limit = {.tv_sec = 3};
    const struct sockaddr_vm host = {
        .svm_family = AF_VSOCK, .svm_port = port, .svm_cid = VMADDR_CID_HOST,
    };
    if (setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &limit, sizeof(limit)) ||
        setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &limit, sizeof(limit)) ||
        connect(fd, (const struct sockaddr *)&host, sizeof(host))) {
        int error = errno;
        close(fd);
        errno = error;
        return -1;
    }
    return fd;
}

static int presentation_socket(void) { return lab_socket(PRESENT_PORT); }

static int publish_frame(int fd, uint32_t sequence, uint64_t marker)
{
    const uint32_t request[] = {PRESENT_MAGIC, sequence, (uint32_t)marker, (uint32_t)(marker >> 32)};
    size_t offset = 0;
    while (offset < sizeof(request)) {
        ssize_t n = send(fd, (const uint8_t *)request + offset, sizeof(request) - offset, MSG_NOSIGNAL);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return 0;
        offset += (size_t)n;
    }
    return 1;
}

static int receive_ack(int fd, uint32_t sequence, uint32_t ack[5])
{
    size_t offset = 0;
    while (offset < 5 * sizeof(*ack)) {
        ssize_t n = read(fd, (uint8_t *)ack + offset, 5 * sizeof(*ack) - offset);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return 0;
        offset += (size_t)n;
    }
    return ack[0] == PRESENT_MAGIC && ack[1] == sequence && ack[4] < 1024;
}
