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
#define CW_HOME_RESERVE (32ULL << 30)
#define CW_EXTERNAL_RESERVE (300ULL << 30)
#define CW_GROWTH (120*MIB)
#define CW_MAPPED_LIMIT 64

typedef struct {
    uint64_t available, peak, reserve;
    dev_t kitDevice;
    int lease, base, payload;
    int mapped[CW_MAPPED_LIMIT];
    size_t mappedCount;
    const char *digest;
    const char *saveNonce;
    pid_t parent;
    BOOL spawned, reaped, forced, panel;
} Session;

// Panel-only progress, never used to accept a run. 1..10 are disk deciles.
enum { CW_VALIDATE = 0, CW_DISK_FIRST = 1, CW_STAGE = 11, CW_PROVIDER = 12,
       CW_BOOT = 13, CW_ACTIVE = 14, CW_CLOSING = 15 };
void cwPanelStep(Session *s, unsigned step);

extern volatile sig_atomic_t interrupted;
int cancelled(Session *s);
uint64_t freeBytes(int fd);
BOOL budget(Session *s);
int supervise(Session *s, NSString *rt, NSString *dir, BOOL provider);
