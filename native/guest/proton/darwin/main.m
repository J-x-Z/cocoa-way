#import "files.h"
#include <sys/resource.h>
#if defined(CW_I386) && !CW_I386
#include <sys/socket.h>
#include <sys/un.h>
#endif

static void requestStop(int sig) {
    if (!interrupted) interrupted = sig;
}

static void closeInputs(Session *s) {
    if (s->payload >= 0) close(s->payload);
    s->payload = -1;
    while (s->mappedCount) close(s->mapped[--s->mappedCount]);
}

#if defined(CW_I386) && !CW_I386
// One local datagram, already queued before spawn. Never wait for a sender
// or consume a second message. Even rejected rights belong to this process.
static BOOL receiveInputs(Session *s) {
    int channel = s->payload, type = 0;
    struct sockaddr_un local = {0};
    socklen_t length = sizeof(local), n = sizeof(type);
    if (getsockname(channel, (struct sockaddr *)&local, &length) ||
        local.sun_family != AF_UNIX || local.sun_path[0] ||
        getsockopt(channel, SOL_SOCKET, SO_TYPE, &type, &n) || n != sizeof(type) ||
        type != SOCK_DGRAM) return NO;
    char body[5];
    struct iovec iov = {.iov_base=body, .iov_len=sizeof(body)};
    union { struct cmsghdr align; unsigned char bytes[CMSG_SPACE(256 * sizeof(int))]; } control = {0};
    struct msghdr msg = {.msg_iov=&iov, .msg_iovlen=1, .msg_control=control.bytes,
                         .msg_controllen=sizeof(control.bytes)};
    ssize_t got = recvmsg(channel, &msg, MSG_DONTWAIT);
    if (got < 0) return NO;
    // The Rust sender can already be closed. Count queued datagrams, not
    // readiness or bytes (an empty second datagram must also be rejected).
    int queued = -1;
    n = sizeof(queued);
    BOOL valid = got == 4 && !memcmp(body, "CWD2", 4) &&
        !(msg.msg_flags & (MSG_TRUNC | MSG_CTRUNC)) &&
        !getsockopt(channel, SOL_SOCKET, SO_NUMRCVPKT, &queued, &n) && n == sizeof(queued) && !queued;
    if (close(channel)) valid = NO;
    s->payload = -1;
    for (struct cmsghdr *c = CMSG_FIRSTHDR(&msg); c; c = CMSG_NXTHDR(&msg, c)) {
        size_t left = msg.msg_controllen - (size_t)((unsigned char *)c - control.bytes);
        if (c->cmsg_len < CMSG_LEN(0)) return NO;
        if (c->cmsg_level != SOL_SOCKET || c->cmsg_type != SCM_RIGHTS) {
            valid = NO;
            if (c->cmsg_len > left) break;
            continue;
        }
        size_t bytes = MIN((size_t)c->cmsg_len, left) - CMSG_LEN(0);
        if (c->cmsg_len > left || bytes % sizeof(int) || msg.msg_controllen != CMSG_SPACE(bytes) ||
            bytes < 2 * sizeof(int) || bytes > (CW_MAPPED_LIMIT + 1) * sizeof(int)) valid = NO;
        for (size_t i = 0; i < bytes / sizeof(int); i++) {
            int fd;
            memcpy(&fd, CMSG_DATA(c) + i * sizeof(int), sizeof(fd));
            if (!valid || fd <= STDERR_FILENO || fcntl(fd, F_SETFD, FD_CLOEXEC) < 0) {
                if (fd >= 0) close(fd);
                valid = NO;
            } else if (i == 0) s->payload = fd;
            else s->mapped[s->mappedCount++] = fd;
        }
        if (c->cmsg_len > left) break;
    }
    return valid && s->payload >= 0 && s->mappedCount > 0;
}
#endif

static NSString *newID(void) {
    unsigned char b[16];
    char hex[33];
    arc4random_buf(b, sizeof b);
    for (size_t i = 0; i < sizeof b; i++) snprintf(hex + 2*i, 3, "%02x", b[i]);
    return [NSString stringWithUTF8String:hex];
}

static NSArray *guestHashes(NSDictionary *manifest) {
    NSMutableArray *names = [NSMutableArray array];
    NSString *prefix = @"runtime/guest-inputs/";
    for (NSString *name in manifest[@"entries"]) {
        if ([name hasPrefix:prefix] && ![name isEqual:CW_SUMS])
            [names addObject:[name substringFromIndex:prefix.length]];
    }
    return names;
}

static int launch(Session *s, NSString *kit, NSString *dir, NSDictionary *manifest,
                  NSDictionary *stamps, NSMutableDictionary *end) {
    NSString *rt = CW_JOIN(kit, @"runtime");
    NSString *build = CW_JOIN(dir, @".build");
    NSString *evidence = CW_JOIN(dir, @"evidence");
    NSString *images = CW_JOIN(build, CW_NS);
    NSString *trial = CW_JOIN(evidence, CW_NS);
    NSString *disk = CW_JOIN(images, @"root.ext4");
    for (NSString *path in @[CW_JOIN(dir, @"tmp"), build, evidence, images, trial])
        if (!privateDirectory(path, YES)) return 3;
    if (cancelled(s) || !unchanged(kit, stamps)) return 3;
    cwPanelStep(s, CW_PROVIDER);
    int provider = supervise(s, rt, dir, YES);
    end[@"provider_status"] = @(provider);
    BOOL passed = !provider && s->reaped && CWProvider(readLog(CW_JOIN(dir, @"provider.log")));
    end[@"provider_valid"] = CW_BOOL(passed);
    if (!passed || cancelled(s)) return 5;
    if (!unchanged(kit, stamps)) return 3;
    struct stat clone = {0};
    BOOL ready = cloneDisk(s, disk, CW_JOIN(kit, CW_DISK), dir, CW_JOIN(trial, @"clone.json"), &clone);
    int result = 3;
    if (ready && !cancelled(s) && unchanged(kit, stamps)) {
        cwPanelStep(s, CW_BOOT);
        int status = supervise(s, rt, dir, NO);
        end[@"host_status"] = @(status);
        end[@"owned_child_reaped"] = CW_BOOL(s->reaped);
        if (s->reaped) @autoreleasepool {
            NSString *serial = readLog(CW_JOIN(dir, @"serial.log"));
            NSDictionary *proof = CWEvidence(readLog(CW_JOIN(dir, @"events.log")),
                                            serial, guestHashes(manifest));
            [end addEntriesFromDictionary:proof];
            result = status ? 5 : [proof[@"evidence_valid"] boolValue] ? 0 : 6;
            if (result && s->saveNonce && [serial containsString:@"CW_APP_FAIL local save transfer"])
                end[@"local_save_failure"] = @YES;
        } else result = 5;
    }
    if (clone.st_ino) {
        BOOL reclaimed = reclaimDisk(s, disk, clone);
        end[@"clone_reclaimed"] = CW_BOOL(reclaimed);
        if (!reclaimed && !result) result = 6;
    }
    if (!result && (!unchanged(kit, stamps) || !budget(s))) result = 6;
    return result;
}

// Called before persisting end.json and again at stdout, after cancellation.
// A later I/O failure still requires the caller to reject the process exit.
static int panelFinish(NSMutableDictionary *end,int rc) {
    BOOL released=[end[@"forced_group_stop"] isEqual:@NO] &&
        [end[@"runtime_reclaimed"] isEqual:@YES];
    for (NSString *k in @[@"owned_child_reaped",@"clone_reclaimed",@"guest_off",@"renderer_drained",@"viewer_released"])
        released &= [end[k] isEqual:@YES];
    BOOL ok=released && [end[@"evidence_valid"] isEqual:@YES] && [end[@"provider_valid"] isEqual:@YES];
    for (NSString *k in @[@"provider_status",@"host_status",@"viewer_exit",@"guest_status",@"bridge_status"])
        ok &= [end[k] isEqual:@0];
    end[@"panel_schema"]=@1;
    end[@"release_valid"]=CW_BOOL(released);
    end[@"panel_valid"]=CW_BOOL(!rc && ok);
    return rc ? rc : ok ? 0 : 6;
}

static int session(Session *s, NSString *kit, NSDictionary *begin, NSMutableDictionary *end) {
    NSMutableDictionary *stamps = [NSMutableDictionary dictionary];
    cwPanelStep(s, CW_VALIDATE);
    NSDictionary *manifest = preflight(kit, s, NO, stamps);
    if (!manifest || cancelled(s)) return 3;
    NSString *state = CW_JOIN(kit.stringByDeletingLastPathComponent, @"state");
    NSString *runs = CW_JOIN(state, @"runs");
    NSString *dir = CW_JOIN(runs, begin[@"run"]);
    if (!privateDirectory(state, NO)) return 3;
    s->lease = open(CW_PATH(state), O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
    if (s->lease < 0) return 3;
    if (flock(s->lease, LOCK_EX | LOCK_NB)) return errno == EWOULDBLOCK ? 4 : 3;
    struct stat lock, src;
    if (fstat(s->lease, &lock) || fstat(s->base, &src) || lock.st_dev != src.st_dev ||
        lock.st_dev != s->kitDevice || !s->reserve) return 3;
    s->available = freeBytes(s->lease);
    if (s->available <= s->reserve + CW_GROWTH) return 7;
    if (!privateDirectory(runs, NO) ||
        !privateDirectory(dir, YES) || !recordJSON(CW_JOIN(dir, @"begin.json"), begin)) return 3;
    cwPanelStep(s, CW_STAGE);
    BOOL staged=borrow(kit,s,manifest,stamps);
    if (s->mappedCount) closeInputs(s);
    int result=staged ? launch(s,kit,dir,manifest,stamps,end) : 3;
    BOOL returned=staged && giveBack(kit,s,stamps);
    end[@"runtime_reclaimed"]=CW_BOOL(returned);
    if (!returned && !result) result=6;
    if (cancelled(s)) result = cancelled(s);
    end[@"volume_free_start_bytes"] = @(s->available);
    end[@"volume_free_min_bytes"] = @(s->available - s->peak);
    end[@"whole_volume_growth_peak"] = @(s->peak);
    end[@"forced_group_stop"] = CW_BOOL(s->forced);
    result=panelFinish(end,result);
    end[@"status"] = @(result);
    end[@"clean_session"] = CW_BOOL(result == 0);
    if (!recordJSON(CW_JOIN(dir, @"end.json"), end)) return 6;
    return result;
}

int main(int argc, char **argv) {
    @autoreleasepool {
        umask(0077);
        BOOL saves = NO;
#if !CW_I386 || CW_I386_GENERAL
        saves = argc == 6 && !strcmp(argv[4], "--local-saves-v1") &&
            strlen(argv[5]) == 32 && strspn(argv[5], "0123456789abcdef") == 32;
#endif
        BOOL run = (argc == 4 || saves) && !strcmp(argv[1], "run") && !strcmp(argv[2], "--" READY_PROFILE);
        BOOL check = (argc == 2 || (argc == 3 && !strcmp(argv[2], "--full"))) && !strcmp(argv[1], "--check");
        BOOL status = argc==2 && !strcmp(argv[1], "status");
        if (!run && !check && !status) return 2;
        struct sigaction action = {.sa_handler=requestStop};
        sigemptyset(&action.sa_mask);
        if (sigaction(SIGTERM, &action, NULL) || sigaction(SIGINT, &action, NULL) ||
            sigaction(SIGHUP, &action, NULL) || signal(SIGPIPE, SIG_IGN) == SIG_ERR) return 5;
        struct stat input = {0};
        if (run && fstat(STDIN_FILENO, &input)) return 3;
        int payload = run ? fcntl(STDIN_FILENO, F_DUPFD_CLOEXEC, 3) : -1;
        if (run && payload < 0) return 3;
        int nullfd = open("/dev/null", O_RDONLY);
        if (nullfd < 0 || dup2(nullfd, STDIN_FILENO) < 0) {
            if (nullfd >= 0) close(nullfd);
            if (payload >= 0) close(payload);
            return 5;
        }
        if (nullfd != STDIN_FILENO) close(nullfd);
        Session s = {.payload=payload, .digest=run ? argv[3] : NULL, .lease=-1, .base=-1, .parent=getppid()};
        if (saves) s.saveNonce = argv[5];
        NSString *kit = kitDirectory(&s);
        const char *panel = run ? getenv("CW_PANEL_STAGES") : NULL;
        s.panel = panel && !strcmp(panel, "1");
        NSMutableDictionary *info = [@{@"id":@"local-app", @"schema":@1, @"profile":@READY_PROFILE, @"route":@READY_ROUTE, @"engine":CW_DX12 ? @"dx12" : @"dx11",
            @"diagnostic":@YES, @"kit_sha256":@CW_SEAL} mutableCopy];
        int result;
        if (status) {
            NSDictionary *m = statusManifest(kit,&s);
            info[@"event"] = @"status";
            info[@"ok"] = CW_BOOL(m != nil);
            info[@"guest_started"] = @NO;
            info[@"provider_started"] = @NO;
            info[@"payload_checked"] = @NO;
            if (m) [info addEntriesFromDictionary:m];
            result = writeJSON(STDOUT_FILENO, info) && m ? 0 : 3;
        } else if (check) {
            NSMutableDictionary *stamps = [NSMutableDictionary dictionary];
            NSDictionary *manifest = preflight(kit, &s, argc == 3, stamps);
            info[@"event"] = @"check";
            info[@"ok"] = CW_BOOL(manifest != nil);
            info[@"entries"] = @([manifest[@"entries"] count]);
            info[@"guest_started"] = @NO;
            info[@"provider_started"] = @NO;
            info[@"base_verification"] = manifest ?
                (argc == 2 && [stamps[CW_DISK] isEqual:manifest[@"base_snapshot"]] ?
                     @"sealed-identity" : @"sha256") : @"unverified";
            result = writeJSON(STDOUT_FILENO, info) && manifest ? 0 : 3;
        } else {
            info[@"event"] = @"begin";
            NSString *digest=[NSString stringWithUTF8String:s.digest];
            if (digest.length!=64) { closeInputs(&s); return 3; }
            info[@"payload_sha256"]=digest;
            info[@"run"] = newID();
            if (!writeJSON(STDOUT_FILENO, info)) { closeInputs(&s); return 5; }
            NSMutableDictionary *end = [info mutableCopy];
            [end addEntriesFromDictionary:@{@"event":@"end", @"strict_accepted":@NO,
                @"manual_acceptance":@"not_assessed", @"hardware_m4":@NO, @"guest_off":@NO,
                @"renderer_drained":@NO, @"provider_valid":@NO, @"evidence_valid":@NO,
                @"input_transport_complete":@NO, @"presentation_valid":@NO}];
            BOOL accepted = S_ISREG(input.st_mode);
#if defined(CW_I386) && !CW_I386
            if (S_ISSOCK(input.st_mode)) accepted = receiveInputs(&s);
#endif
            result = accepted ? session(&s, kit, info, end) : 3;
            closeInputs(&s);
            result = panelFinish(end,cancelled(&s) ?: result);
            end[@"clean_session"] = CW_BOOL(result == 0);
            end[@"status"] = @(result);
            if (!writeJSON(STDOUT_FILENO, end)) result = 5;
        }
        if (s.base >= 0) close(s.base);
        if (s.lease >= 0) close(s.lease);
        return cancelled(&s) ?: result;
    }
}
