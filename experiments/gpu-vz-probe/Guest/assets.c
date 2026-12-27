#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/vfio.h>
#include <stdio.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/stat.h>
#include <sys/ioctl.h>
#include <sys/utsname.h>
#include <unistd.h>

static void text(const char *path) {
    char buffer[1024]; FILE *file = fopen(path, "r");
    if (!file) { printf("G0_ASSET_ABSENT path=%s errno=%d\n", path, errno); return; }
    printf("G0_ASSET_FILE %s\n", path);
    while (fgets(buffer, sizeof(buffer), file)) fputs(buffer, stdout);
    fclose(file);
}
static void directory(const char *path) {
    DIR *dir = opendir(path);
    if (!dir) { printf("G0_ASSET_ABSENT path=%s errno=%d\n", path, errno); return; }
    printf("G0_ASSET_DIRECTORY %s\n", path);
    struct dirent *entry;
    while ((entry = readdir(dir))) {
        if (entry->d_name[0] != '.') printf("G0_ASSET_ENTRY %s/%s\n", path, entry->d_name);
    }
    closedir(dir);
}
static void vfio_attempt(void) {
    int fd = open("/dev/vfio/vfio", O_RDWR);
    if (fd >= 0) {
        printf("G0_VFIO_API version=%d type1=%d noiommu=%d\n", ioctl(fd, VFIO_GET_API_VERSION),
               ioctl(fd, VFIO_CHECK_EXTENSION, VFIO_TYPE1_IOMMU), ioctl(fd, VFIO_CHECK_EXTENSION, VFIO_NOIOMMU_IOMMU));
        close(fd);
    } else printf("G0_VFIO_OPEN errno=%d\n", errno);
    DIR *dir = opendir("/sys/bus/pci/devices");
    if (!dir) return;
    struct dirent *entry;
    while ((entry = readdir(dir))) {
        char path[1024], data[256];
        snprintf(path, sizeof(path), "/sys/bus/pci/devices/%s/device", entry->d_name);
        FILE *file = fopen(path, "r");
        if (!file) continue;
        unsigned id = 0; int parsed = fscanf(file, "%x", &id); fclose(file);
        if (parsed != 1 || id != 0x107f) continue;
        snprintf(path, sizeof(path), "/sys/bus/pci/devices/%s/iommu_group", entry->d_name);
        ssize_t size = readlink(path, data, sizeof(data) - 1);
        if (size < 0) printf("G0_VFIO_IOMMU_GROUP_ABSENT errno=%d\n", errno);
        else { data[size] = 0; printf("G0_VFIO_IOMMU_GROUP %s\n", data); }
        const char *suffixes[] = {"driver/unbind", "driver_override"};
        const char *values[] = {entry->d_name, "vfio-pci"};
        for (int i = 0; i < 2; ++i) {
            snprintf(path, sizeof(path), "/sys/bus/pci/devices/%s/%s", entry->d_name, suffixes[i]);
            fd = open(path, O_WRONLY);
            ssize_t result = fd >= 0 ? write(fd, values[i], strlen(values[i])) : -1;
            printf("G0_VFIO_PREP step=%s result=%zd errno=%d\n", suffixes[i], result, result < 0 ? errno : 0);
            if (fd >= 0) close(fd);
        }
        fd = open("/sys/bus/pci/drivers/vfio-pci/bind", O_WRONLY);
        ssize_t result = fd >= 0 ? write(fd, entry->d_name, strlen(entry->d_name)) : -1;
        printf("G0_VFIO_BIND result=%zd errno=%d\n", result, result < 0 ? errno : 0);
        if (fd >= 0) close(fd);
        break;
    }
    closedir(dir);
}
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    mkdir("/proc", 0755); mkdir("/sys", 0755); mkdir("/dev", 0755);
    mount("proc", "/proc", "proc", 0, NULL); mount("sysfs", "/sys", "sysfs", 0, NULL);
    mount("devtmpfs", "/dev", "devtmpfs", 0, NULL);
    struct utsname name; uname(&name);
    printf("G0_ASSET_KERNEL %s\n", name.release);
    const char *dirs[] = {"/sys/class/uio", "/sys/class/vfio", "/sys/bus/pci/drivers",
        "/sys/module", "/dev/vfio", "/lib/modules", "/usr/lib/modules", "/sys/kernel/kheaders.tar.xz"};
    for (unsigned i = 0; i < sizeof(dirs)/sizeof(dirs[0]); ++i) directory(dirs[i]);
    text("/proc/modules"); text("/proc/interrupts");
    text("/sys/module/vfio/parameters/enable_unsafe_noiommu_mode");
    vfio_attempt();
    FILE *symbols = fopen("/proc/kallsyms", "r");
    if (symbols) {
        char line[1024];
        while (fgets(line, sizeof(line), symbols)) {
            if (strstr(line, "uio_") || strstr(line, "vfio_") || strstr(line, "virtio_pci") || strstr(line, "ikconfig"))
                printf("G0_ASSET_SYMBOL %s", line);
        }
        fclose(symbols);
    }
    FILE *config = fopen("/proc/config.gz", "rb");
    if (config) {
        unsigned char data[128]; size_t length, total = 0;
        while ((length = fread(data, 1, sizeof(data), config))) {
            if ((total += length) > 262144) { puts("G0_ASSET_CONFIG_TOO_LARGE"); break; }
            printf("G0_CONFIG_HEX ");
            for (size_t i = 0; i < length; ++i) printf("%02x", data[i]);
            putchar('\n');
        }
        fclose(config);
    } else printf("G0_ASSET_ABSENT path=/proc/config.gz errno=%d\n", errno);
    puts("G0_ASSET_INSPECTION_DONE");
    reboot(RB_POWER_OFF); for (;;) pause();
}
