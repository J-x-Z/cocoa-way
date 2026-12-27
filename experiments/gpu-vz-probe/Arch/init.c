#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

static void directory(const char *path) {
    if (mkdir(path, 0755) && errno != EEXIST) { perror(path); exit(1); }
}
static void checked_mount(const char *source, const char *target, const char *type, unsigned long flags) {
    if (mount(source, target, type, flags, NULL)) { perror(target); exit(1); }
}
static void copy(const char *source, const char *target) {
    int in = open(source, O_RDONLY), out = open(target, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (in < 0 || out < 0) { perror(target); exit(1); }
    char buffer[8192]; ssize_t count;
    while ((count = read(in, buffer, sizeof(buffer))) > 0) {
        ssize_t offset = 0;
        while (offset < count) {
            ssize_t wrote = write(out, buffer + offset, (size_t)(count - offset));
            if (wrote <= 0) { perror("copy"); exit(1); }
            offset += wrote;
        }
    }
    if (count < 0) { perror("read"); exit(1); }
    close(in); close(out);
}
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    directory("/proc"); directory("/sys"); directory("/dev"); directory("/newroot");
    checked_mount("proc", "/proc", "proc", 0);
    checked_mount("sysfs", "/sys", "sysfs", 0);
    checked_mount("devtmpfs", "/dev", "devtmpfs", 0);
    for (int attempt = 0; access("/dev/vda", F_OK) && attempt < 100; ++attempt) usleep(100000);
    checked_mount("/dev/vda", "/newroot", "ext4", 0);
    directory("/newroot/host"); directory("/newroot/proc"); directory("/newroot/sys"); directory("/newroot/dev");
    checked_mount("g0host", "/newroot/host", "virtiofs", MS_RDONLY);
    if (access("/newroot/.g0-rootfs-ready", F_OK)) {
        puts("ARCH_GUEST_ROOTFS_EXTRACT_BEGIN");
        pid_t child = fork();
        if (!child) {
            execl("/newroot/host/.build/arch/bootstrap/usr/lib/ld-linux-aarch64.so.1", "ld-linux-aarch64.so.1",
                  "--library-path", "/newroot/host/.build/arch/bootstrap/usr/lib",
                  "/newroot/host/.build/arch/bootstrap/usr/bin/bsdtar", "-xpf",
                  "/newroot/host/.build/arch/rootfs.tar.gz", "-C", "/newroot", (char *)NULL);
            perror("guest bsdtar"); _exit(1);
        }
        int status;
        if (child < 0 || waitpid(child, &status, 0) != child || !WIFEXITED(status) || WEXITSTATUS(status)) {
            puts("ARCH_GUEST_ROOTFS_EXTRACT_FAIL"); return 1;
        }
        int ready = open("/newroot/.g0-rootfs-ready", O_WRONLY | O_CREAT | O_EXCL, 0644);
        if (ready < 0 || write(ready, "complete\n", 9) != 9 || fsync(ready)) {
            perror("rootfs ready marker"); return 1;
        }
        close(ready);
        puts("ARCH_GUEST_ROOTFS_EXTRACT_PASS");
    }
    copy("/newroot/host/Arch/g0-run.service", "/newroot/etc/systemd/system/g0-run.service");
    directory("/newroot/etc/systemd/system/multi-user.target.wants");
    const char *link = "/newroot/etc/systemd/system/multi-user.target.wants/g0-run.service";
    if (symlink("../g0-run.service", link) && errno != EEXIST) { perror("service link"); return 1; }
    // No default-password SSH service on the isolated research guest.
    const char *mask = "/newroot/etc/systemd/system/sshd.service";
    unlink(mask);
    if (symlink("/dev/null", mask)) { perror("ssh mask"); return 1; }
    checked_mount("/proc", "/newroot/proc", NULL, MS_MOVE);
    checked_mount("/sys", "/newroot/sys", NULL, MS_MOVE);
    checked_mount("/dev", "/newroot/dev", NULL, MS_MOVE);
    if (chdir("/newroot")) { perror("chdir"); return 1; }
    checked_mount("/newroot", "/", NULL, MS_MOVE);
    if (chroot(".") || chdir("/")) { perror("chroot"); return 1; }
    puts("ARCH_REAL_ROOT_SYSTEMD_EXEC");
    execl("/usr/lib/systemd/systemd", "systemd", (char *)NULL);
    perror("systemd"); return 1;
}
