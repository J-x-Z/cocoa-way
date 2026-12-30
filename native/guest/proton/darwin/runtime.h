#import "receipt.h"
#include <fcntl.h>
#include <signal.h>
#include <sys/file.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <unistd.h>

#define CW_PATH(s) ((s).fileSystemRepresentation)
#define CW_JOIN(a,b) [(a) stringByAppendingPathComponent:(b)]
#define CW_DISK @"runtime/base.ext4"
#define CW_SUMS @"runtime/guest-inputs/.build/" CW_NS @"/icd-inputs.sha256"
#define CW_LOG_LIMIT (24*MIB)
#define CW_RESERVE 322122547200ULL
#define CW_GROWTH (120*MIB)

typedef struct {
    uint64_t available, peak;
    int lease, base, payload;
    const char *digest;
    pid_t parent;
    BOOL spawned, reaped, forced;
} Session;

extern volatile sig_atomic_t interrupted;
int cancelled(Session *s);
uint64_t freeBytes(int fd);
BOOL budget(Session *s);
int supervise(Session *s, NSString *rt, NSString *dir, BOOL provider);
