#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/stat.h>
#include <sys/utsname.h>
#include <unistd.h>

static void dump(const char *path) {
    char data[8192];
    FILE *file = fopen(path, "r");
    if (!file) { printf("G0_INSPECT missing %s: %s\n", path, strerror(errno)); return; }
    printf("G0_INSPECT file %s\n", path);
    size_t size;
    while ((size = fread(data, 1, sizeof(data), file))) fwrite(data, 1, size, stdout);
    fclose(file);
}

static void list(const char *path) {
    DIR *dir = opendir(path);
    if (!dir) { printf("G0_INSPECT missing directory %s\n", path); return; }
    struct dirent *entry;
    while ((entry = readdir(dir))) {
        if (entry->d_name[0] == '.') continue;
        char file[1024];
        printf("G0_INSPECT device %s/%s\n", path, entry->d_name);
        snprintf(file, sizeof(file), "%s/%s/uevent", path, entry->d_name);
        dump(file);
        snprintf(file, sizeof(file), "%s/%s/resource", path, entry->d_name);
        dump(file);
    }
    closedir(dir);
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    mkdir("/proc", 0755); mkdir("/sys", 0755); mkdir("/dev", 0755);
    mount("proc", "/proc", "proc", 0, NULL);
    mount("sysfs", "/sys", "sysfs", 0, NULL);
    mount("devtmpfs", "/dev", "devtmpfs", 0, NULL);
    struct utsname name;
    uname(&name);
    printf("G0_INSPECT kernel=%s machine=%s page=%ld\n", name.release, name.machine, sysconf(_SC_PAGESIZE));
    list("/sys/bus/pci/devices"); list("/sys/bus/virtio/devices");
    list("/sys/bus/platform/devices"); dump("/proc/iomem");
    puts("G0_INSPECT_DONE");
#ifdef G0_HOLD
    puts("G0_HOLD waiting_for_host_deadline");
    for (;;) pause();
#endif
    reboot(RB_POWER_OFF);
    for (;;) pause();
}
