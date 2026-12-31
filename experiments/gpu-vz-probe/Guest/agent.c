#include <errno.h>
#include <stdio.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <unistd.h>
int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    // The reused static Swift runtime needs /proc before its entry point runs.
    if (mkdir("/proc", 0755) != 0 && errno != EEXIST) { perror("mkdir proc"); return 1; }
    if (mount("proc", "/proc", "proc", 0, NULL) != 0 && errno != EBUSY) {
        perror("mount proc"); return 1;
    }
    pid_t child = fork();
    if (child == 0) {
        sleep(2);
        execl("/g0-echo", "g0-echo", (char *)0);
        perror("exec g0-echo"); _exit(1);
    }
    if (child < 0) { perror("fork"); return 1; }
    puts("G0_AGENT_INIT exec_existing_vminitd");
    execl("/sbin/vminitd", "vminitd", (char *)0);
    perror("exec vminitd"); return 1;
}
