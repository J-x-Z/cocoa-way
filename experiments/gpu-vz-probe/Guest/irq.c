#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/stat.h>
#include <termios.h>
#include <unistd.h>

static void stop(void) { fflush(stdout); reboot(RB_POWER_OFF); for (;;) pause(); }
static void fail(const char *reason) { printf("G0_IRQ_FAIL %s errno=%d\n", reason, errno); stop(); }
static unsigned long long interrupts(const char *tag) {
    FILE *file = fopen("/proc/interrupts", "r");
    if (!file) fail("interrupt receipt unavailable");
    char line[1024]; unsigned long long total = 0;
    while (fgets(line, sizeof(line), file)) {
        if (!strstr(line, "virtio")) continue;
        printf("G0_IRQ_%s %s", tag, line);
        // The fresh VM has its boot console at virtio0; custom console at virtio1.
        if (!strstr(line, "virtio1")) continue;
        char *p = strchr(line, ':'); if (!p) continue;
        ++p;
        for (int cpu = 0; cpu < 2; ++cpu) {
            char *end; unsigned long long value = strtoull(p, &end, 10);
            if (end == p) fail("interrupt count parse");
            total += value; p = end;
        }
    }
    fclose(file); return total;
}
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    mkdir("/proc", 0755); mkdir("/sys", 0755); mkdir("/dev", 0755);
    mount("proc", "/proc", "proc", 0, NULL); mount("sysfs", "/sys", "sysfs", 0, NULL);
    mount("devtmpfs", "/dev", "devtmpfs", 0, NULL);
    int fd = open("/dev/hvc1", O_RDWR | O_NOCTTY);
    if (fd < 0) fail("custom console missing");
    struct termios settings;
    if (tcgetattr(fd, &settings)) fail("tcgetattr");
    cfmakeraw(&settings); settings.c_cc[VMIN] = 1; settings.c_cc[VTIME] = 0;
    if (tcsetattr(fd, TCSANOW, &settings)) fail("raw tty");
    unsigned long long before = interrupts("BEFORE");
    const char payload[] = "G0-REAL-CPU-IRQ-ECHO-20261020";
    if (write(fd, payload, sizeof(payload)) != sizeof(payload)) fail("write");
    char response[sizeof(payload)]; size_t received = 0;
    while (received < sizeof(response)) {
        struct pollfd p = {.fd = fd, .events = POLLIN};
        if (poll(&p, 1, 2000) != 1) fail("IRQ-backed tty poll timeout");
        ssize_t count = read(fd, response + received, sizeof(response) - received);
        if (count <= 0) fail("read");
        received += count;
    }
    if (memcmp(response, payload, sizeof(payload))) fail("echo mismatch");
    unsigned long long after = interrupts("AFTER");
    if (after <= before) fail("no custom-device CPU IRQ count increase");
    printf("G0_CPU_IRQ_HANDLER_ECHO_PASS before=%llu after=%llu delta=%llu bytes=%zu\n",
           before, after, after - before, sizeof(payload));
    close(fd); stop();
}
