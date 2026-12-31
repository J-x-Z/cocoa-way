#include <libproc.h>
#include <sys/stat.h>
#include <fcntl.h>
#include <unistd.h>
#include <stdio.h>
#include <string.h>

// The runner holds this lease across both phases. Its duplicate keeps a
// second start out while a cancelling parent is being reaped.
int cw_supervised(const char *kit)
{
    char expected[PROC_PIDPATHINFO_MAXSIZE], actual[sizeof expected];
    int n = snprintf(expected, sizeof expected, "%s/cw-fte", kit);
    pid_t parent = getppid();
    if (parent <= 1 || n <= 0 || n >= (int)sizeof expected ||
        proc_pidpath(parent, actual, sizeof actual) <= 0 || strcmp(expected, actual))
        return 0;
    struct stat lease, root, dir, serial;
    n = snprintf(expected, sizeof expected, "%s/../state", kit);
    if (n <= 0 || n >= (int)sizeof expected || lstat(expected, &root) ||
        fstat(4, &lease) || !S_ISDIR(root.st_mode) || root.st_uid != getuid() ||
        (root.st_mode & 0777) != 0700 || lease.st_ino != root.st_ino || lease.st_dev != root.st_dev ||
        fstat(3, &serial) || !S_ISREG(serial.st_mode) || serial.st_uid != getuid() ||
        serial.st_nlink != 1 || (serial.st_mode & 0777) != 0600 ||
        lstat(".", &dir) || dir.st_uid != getuid() || (dir.st_mode & 0777) != 0700 ||
        fcntl(3, F_SETFD, FD_CLOEXEC) || fcntl(4, F_SETFD, FD_CLOEXEC)) return 0;
    return getppid() == parent;
}
