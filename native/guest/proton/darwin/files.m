#import "files.h"
#include <CommonCrypto/CommonDigest.h>
#include <mach-o/dyld.h>
#include <sys/clonefile.h>
#include <sys/time.h>

static BOOL canonical(NSString *path) {
    char buffer[PATH_MAX];
    return realpath(CW_PATH(path), buffer) && !strcmp(buffer, CW_PATH(path));
}

static BOOL safe(struct stat st, mode_t mode) {
    return S_ISREG(st.st_mode) && (st.st_mode & 07777) == mode &&
           st.st_uid == geteuid() && st.st_nlink == 1;
}

static BOOL directory(NSString *p, BOOL restricted) {
    struct stat st;
    return canonical(p) && !lstat(CW_PATH(p), &st) && S_ISDIR(st.st_mode) && st.st_uid == geteuid() &&
        !(st.st_mode & 07022) && (!restricted || (st.st_mode & 0777) == 0700);
}

BOOL privateDirectory(NSString *p, BOOL fresh) {
    if (mkdir(CW_PATH(p), 0700) && (fresh || errno != EEXIST)) return NO;
    return directory(p, YES);
}

NSString *kitDirectory(Session *s) {
    char path[PATH_MAX];
    uint32_t n = sizeof(path);
    if (_NSGetExecutablePath(path, &n) || getuid() != geteuid() || !getuid()) return nil;
    NSString *binary = [NSString stringWithUTF8String:path].stringByStandardizingPath;
    if (!binary || !canonical(binary) || [binary containsString:@":"] ||
        [binary rangeOfCharacterFromSet:NSCharacterSet.controlCharacterSet].location != NSNotFound ||
        strlen(CW_PATH(binary)) > PATH_MAX - 256 || ![binary.lastPathComponent isEqual:@"cw-fte"]) return nil;
    NSString *kit = binary.stringByDeletingLastPathComponent;
    NSString *root = kit.stringByDeletingLastPathComponent;
    struct stat self, users;
    struct statfs fs;
    NSNumber *internal = nil;
    NSURL *url = [NSURL fileURLWithPath:kit isDirectory:YES];
    if (![kit.lastPathComponent isEqual:@"kit"] || ![root.lastPathComponent isEqual:@"FTEReady"] ||
        !directory(kit, NO) || !directory(root, NO) || lstat(CW_PATH(binary), &self) || !safe(self, 0500) ||
        statfs(CW_PATH(kit), &fs) || strcmp(fs.f_fstypename, "apfs") || !(fs.f_flags & MNT_LOCAL) ||
        (fs.f_flags & (MNT_RDONLY | MNT_NOEXEC)) || stat("/Users", &users) ||
        ![url getResourceValue:&internal forKey:NSURLVolumeIsInternalKey error:NULL] ||
        !internal) return nil;
    if (internal.boolValue) {
        NSString *home = NSHomeDirectoryForUser(NSUserName());
        if (![home.stringByDeletingLastPathComponent isEqual:@"/Users"] ||
            ![kit hasPrefix:[home stringByAppendingString:@"/"]] || self.st_dev != users.st_dev) return nil;
        s->reserve = CW_HOME_RESERVE;
    } else {
        if (strncmp(fs.f_mntonname, "/Volumes/", 9) || self.st_dev == users.st_dev) return nil;
        s->reserve = CW_EXTERNAL_RESERVE;
    }
    s->kitDevice = self.st_dev;
    return kit;
}

static uint64_t nanos(struct timespec t) { return t.tv_sec * 1000000000ULL + t.tv_nsec; }

NSDictionary *diskIdentity(struct stat st) {
    return @{@"inode":@(st.st_ino), @"device":@(st.st_dev), @"size":@(st.st_size)};
}

static NSDictionary *token(struct stat st) {
    NSMutableDictionary *result = [diskIdentity(st) mutableCopy];
    result[@"mtime_ns"] = @(nanos(st.st_mtimespec));
    result[@"ctime_ns"] = @(nanos(st.st_ctimespec));
    result[@"allocated_blocks_512"] = @(st.st_blocks);
    result[@"mode"] = @(st.st_mode & 07777);
    return result;
}

static BOOL stable(NSString *path, NSDictionary *stamp) {
    struct stat st;
    return canonical(path) && !lstat(CW_PATH(path), &st) &&
           safe(st, [stamp[@"mode"] unsignedShortValue]) && [stamp isEqual:token(st)];
}

void cwPanelStep(Session *s, unsigned step) {
    if (s->panel && !writeJSON(STDOUT_FILENO, @{@"cw_phase":@(step)}))
        s->panel = NO;
}

static NSString *hashFile(int fd, Session *s, NSMutableData *copy, uint64_t diskSize) {
    NSMutableData *data = [NSMutableData dataWithLength:2*MIB];
    CC_SHA256_CTX ctx;
    CC_SHA256_Init(&ctx);
    uint64_t readBytes = 0;
    unsigned decile = 0;
    if (diskSize) cwPanelStep(s, CW_DISK_FIRST);
    for (;;) {
        if (cancelled(s)) return nil;
        ssize_t n = read(fd, data.mutableBytes, data.length);
        if (n == 0) break;
        if (n < 0 && errno == EINTR) continue;
        if (n < 0) return nil;
        CC_SHA256_Update(&ctx, data.bytes, (CC_LONG)n);
        if (diskSize && s->panel) {
            readBytes += (uint64_t)n;
            unsigned step = (unsigned)(readBytes / (diskSize / 10 + 1));
            if (step > decile && step < 10) {
                cwPanelStep(s, CW_DISK_FIRST + step);
                decile = step;
            }
        }
        if (copy) [copy appendBytes:data.bytes length:(NSUInteger)n];
    }
    unsigned char sha[CC_SHA256_DIGEST_LENGTH];
    char hex[2*CC_SHA256_DIGEST_LENGTH + 1];
    CC_SHA256_Final(sha, &ctx);
    for (size_t i = 0; i < sizeof sha; i++) snprintf(hex + i*2, 3, "%02x", sha[i]);
    return [NSString stringWithUTF8String:hex];
}

static BOOL checkFile(NSString *kit, NSString *name, Session *s, NSDictionary *entry,
                      NSDictionary *snapshot, NSMutableDictionary *stamps, NSMutableData *data) {
    NSString *p = CW_JOIN(kit, name);
    if (!canonical(p)) return NO;
    int fd = open(CW_PATH(p), O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK);
    if (fd < 0) return NO;
    BOOL isBase = [name isEqual:CW_DISK];
    struct stat st;
    BOOL ok = !fstat(fd, &st) && safe(st, [entry[@"mode"] unsignedShortValue] ?: 0400) &&
        st.st_size == [entry[@"bytes"] longLongValue] && !flock(fd, LOCK_SH | LOCK_NB);
    if (ok) {
        NSDictionary *stamp = token(st);
        // Only the original, full-hashed APFS object qualifies. A fresh clone,
        // restored file or remount with a different device ID takes the slow path.
        ok = ((isBase && [stamp isEqual:snapshot]) ||
              [hashFile(fd, s, data, isBase ? (uint64_t)st.st_size : 0) isEqual:entry[@"sha256"]]) &&
            stable(p, stamp);
        if (ok) stamps[name] = stamp;
    }
    if (ok && isBase) s->base = fd;
    else close(fd);
    return ok;
}

static BOOL inventory(NSString *kit, NSArray *names, BOOL controller) {
    NSMutableDictionary<NSString *, NSMutableSet *> *dirs = [NSMutableDictionary dictionary];
    for (NSString *relative in (controller ? [names arrayByAddingObject:@"cw-fte"] : names)) {
        NSString *parent = kit;
        for (NSString *piece in relative.pathComponents) {
            if (!dirs[parent]) dirs[parent] = [NSMutableSet set];
            [dirs[parent] addObject:piece];
            parent = CW_JOIN(parent, piece);
        }
    }
    for (NSString *p in dirs) {
        if (!directory(p, ![p isEqual:kit] && ![p hasPrefix:CW_JOIN(kit, @"runtime/guest-inputs")])) return NO;
        NSArray *listed = [NSFileManager.defaultManager contentsOfDirectoryAtPath:p error:NULL];
        if (!listed || ![dirs[p] isEqualToSet:[NSSet setWithArray:listed]]) return NO;
    }
    return YES;
}

BOOL unchanged(NSString *kit, NSDictionary *stamps) {
    if (!inventory(kit, stamps.allKeys, YES)) return NO;
    for (NSString *name in stamps) if (!stable(CW_JOIN(kit, name), stamps[name])) return NO;
    return YES;
}

// A session generation has one immutable asset tree shared by DX11 and DX12.
// No VM, viewer or game from an earlier generation participates in a launch.
static NSString *assets(NSString *kit) {
    NSString *root = kit.stringByDeletingLastPathComponent;
    root = root.stringByDeletingLastPathComponent.stringByDeletingLastPathComponent;
    return CW_JOIN(root, @"assets");
}

static BOOL thin(NSString *kit) {
    return inventory(kit, @[@"manifest.json"], YES);
}

static BOOL sourceOK(NSString *kit, NSDictionary *stamps) {
    NSString *source = assets(kit);
    NSMutableArray *names = [stamps.allKeys mutableCopy];
    [names removeObject:@"manifest.json"];
    if (names.count != CW_SOURCE_COUNT || !directory(source, YES) ||
        !inventory(source, names, NO)) return NO;
    for (NSString *name in stamps) {
        NSString *base = [name isEqual:@"manifest.json"] ? kit : source;
        if (!stable(CW_JOIN(base, name), stamps[name])) return NO;
    }
    return YES;
}

#include "application.inc"
static BOOL stageText(NSString *kit, NSString *name, NSString *text, Session *s,
                      NSDictionary *entry, NSMutableDictionary *local) {
    NSString *path = CW_JOIN(kit,name);
    NSData *data = [text dataUsingEncoding:NSUTF8StringEncoding];
    int fd = open(CW_PATH(path), O_WRONLY|O_CREAT|O_EXCL|O_NOFOLLOW|O_CLOEXEC, 0600);
    if (fd < 0) return NO;
    const unsigned char *bytes = data.bytes;
    size_t left = data.length;
    while (left && !cancelled(s)) {
        ssize_t n = write(fd,bytes,left);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) break;
        bytes += n;
        left -= n;
    }
    BOOL ok = !left && !fchmod(fd,0444) && checkFile(kit,name,s,entry,nil,local,nil);
    struct stat st;
    if (!ok && !fstat(fd,&st) && stable(path,token(st))) unlink(CW_PATH(path));
    return close(fd) == 0 && ok;
}

static NSArray *folderID(NSString *path) {
    struct stat st;
    if (!directory(path,NO) || lstat(CW_PATH(path),&st) || !S_ISDIR(st.st_mode)) return nil;
    return @[@(st.st_dev), @(st.st_ino)];
}

static BOOL recordFolder(NSMutableDictionary *made, NSString *path) {
    NSArray *identity = folderID(path);
    if (!identity || made[path]) return NO;
    made[path] = identity;
    return YES;
}

static BOOL stageRuntime(NSString *kit, Session *s, NSDictionary *local,
                     BOOL (^stage)(NSMutableDictionary *)) {
    NSMutableDictionary *made = [NSMutableDictionary dictionary];
    NSString *root = CW_JOIN(kit,@"runtime");
    if (s->lease < 0 || s->spawned || !recordFolder(made,root)) return NO;
    if (stage(made)) return YES;
    if (s->lease < 0 || s->spawned || !stable(CW_JOIN(kit,@"manifest.json"),local[@"manifest.json"])) return NO;
    for (NSString *p in made)
        if (![made[p] isEqual:folderID(p)]) return NO;
    for (NSString *name in local) {
        if (![name hasPrefix:@"runtime/"]) continue;
        NSString *path = CW_JOIN(kit,name);
        if (stable(path,local[name])) unlink(CW_PATH(path));
    }
    for (NSString *p in [[made.allKeys sortedArrayUsingSelector:@selector(compare:)] reverseObjectEnumerator])
        if ([made[p] isEqual:folderID(p)]) rmdir(CW_PATH(p));
    return NO;
}

BOOL borrow(NSString *kit, Session *s, NSDictionary *manifest, NSMutableDictionary *stamps) {
    if (s->base<0 || s->lease<0 || !thin(kit) || !sourceOK(kit,stamps)) return NO;
    NSString *rt=CW_JOIN(kit,@"runtime");
    if (!privateDirectory(rt,YES)) return NO;
    NSDictionary *entries=manifest[@"entries"];
    NSMutableDictionary *local=[@{@"manifest.json":stamps[@"manifest.json"]} mutableCopy];
    return stageRuntime(kit,s,local,^BOOL(NSMutableDictionary *made){
    for (NSString *name in entries) @autoreleasepool {
        if (cancelled(s)) return NO;
        BOOL disk=[name isEqual:CW_DISK];
        NSString *src=CW_JOIN(assets(kit),name), *dst=CW_JOIN(kit,name);
        NSString *p=kit;
        for (NSString *part in name.stringByDeletingLastPathComponent.pathComponents) {
            p=CW_JOIN(p,part);
            BOOL guest=[p hasPrefix:CW_JOIN(kit,@"runtime/guest-inputs")];
            if (mkdir(CW_PATH(p),0700)==0) {
                if (!recordFolder(made,p)) return NO;
                if (guest && chmod(CW_PATH(p),0755)) return NO;
            } else if (errno!=EEXIST) return NO;
            if (!directory(p,!guest)) return NO;
        }
        NSString *addon=manifest[@"addons"][name];
        if (addon || [name isEqual:APP_BLOB]) {
            if (!appStage(kit,name,addon,s,entries[name],local,SIZE_MAX)) return NO;
            continue;
        }
        NSString *text=manifest[@"payload_text"][name];
        if (text) {
            if (!stageText(kit,name,text,s,entries[name],local)) return NO;
            continue;
        }
        int fd=disk ? s->base : open(CW_PATH(src),O_RDONLY|O_CLOEXEC|O_NOFOLLOW|O_NONBLOCK);
        if (fd<0) return NO;
        struct stat from,to;
        mode_t mode=[entries[name][@"mode"] unsignedShortValue];
        BOOL ok=!fstat(fd,&from) && safe(from,mode) && [token(from) isEqual:stamps[name]] &&
            (disk || !flock(fd,LOCK_SH|LOCK_NB)) && stable(src,stamps[name]) &&
            !fclonefileat(fd,AT_FDCWD,CW_PATH(dst),0) && !lstat(CW_PATH(dst),&to) &&
            safe(to,mode) && to.st_dev==from.st_dev && to.st_ino!=from.st_ino &&
            to.st_size==from.st_size && stable(src,stamps[name]) && stable(dst,token(to));
        if (!disk) close(fd);
        if (!ok) return NO;
        // The already verified source descriptor was cloned directly. Keep
        // the individual clone's identity, not the asset token, for launch.
        local[name]=token(to);
    }
    if (s->mappedCount && !appStageMapped(kit,s,local)) return NO;
    if (!unchanged(kit,local) || !sourceOK(kit,stamps)) return NO;
    NSString *base=CW_JOIN(kit,CW_DISK);
    int clone=open(CW_PATH(base),O_RDONLY|O_CLOEXEC|O_NOFOLLOW|O_NONBLOCK);
    if (clone<0) return NO;
    struct stat st;
    if (fstat(clone,&st) || !safe(st,0400) || ![token(st) isEqual:local[CW_DISK]] ||
        flock(clone,LOCK_SH|LOCK_NB) || !stable(base,local[CW_DISK])) {
        close(clone);
        return NO;
    }
    close(s->base);
    s->base=clone;
    [stamps setDictionary:local];
    return YES;
    });
}

BOOL giveBack(NSString *kit, Session *s, NSDictionary *stamps) {
    if (s->lease<0 || (s->spawned && !s->reaped) || !unchanged(kit,stamps)) return NO;
    NSMutableSet *dirs=[NSMutableSet set];
    for (NSString *name in stamps) {
        if ([name isEqual:@"manifest.json"]) continue;
        if (![name hasPrefix:@"runtime/"]) return NO;
        NSString *p=CW_JOIN(kit,name);
        if (!stable(p,stamps[name]) || unlink(CW_PATH(p))) return NO;
        for (p=p.stringByDeletingLastPathComponent; ![p isEqual:kit]; p=p.stringByDeletingLastPathComponent)
            [dirs addObject:p];
    }
    for (NSString *p in [[dirs.allObjects sortedArrayUsingSelector:@selector(compare:)] reverseObjectEnumerator])
        if (!directory(p,NO) || rmdir(CW_PATH(p))) return NO;
    return thin(kit) && stable(CW_JOIN(kit,@"manifest.json"),stamps[@"manifest.json"]);
}

NSDictionary *preflight(NSString *kit, Session *s, BOOL full, NSMutableDictionary *stamps) {
    NSMutableData *data = [NSMutableData data];
    if (!kit || !checkFile(kit, @"manifest.json", s, @{@"bytes":@(CW_LENGTH), @"sha256":@CW_SEAL},
                           nil, stamps, data)) return nil;
    NSDictionary *manifest = [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL];
    NSDictionary *entries = manifest[@"source_entries"];
    NSString *source = assets(kit);
    if (entries.count != CW_SOURCE_COUNT || !entries[CW_DISK] || !thin(kit) ||
        !directory(source, YES) || !inventory(source, entries.allKeys, NO)) return nil;
    for (NSString *name in entries) @autoreleasepool {
        if (cancelled(s) || !checkFile(source, name, s, entries[name], full ? nil : manifest[@"base_snapshot"],
                                      stamps, nil)) return nil;
    }
    return sourceOK(kit, stamps) ? appProjection(kit,s,manifest) : nil;
}

BOOL writeJSON(int fd, NSDictionary *object) {
    NSMutableData *blob = [[NSJSONSerialization dataWithJSONObject:object
                        options:NSJSONWritingSortedKeys | NSJSONWritingWithoutEscapingSlashes error:NULL] mutableCopy];
    if (!blob || blob.length >= 16384) return NO;
    [blob appendBytes:"\n" length:1];
    const char *b = blob.bytes;
    size_t n = blob.length;
    while (n) {
        ssize_t result = write(fd, b, n);
        if (result < 0 && errno == EINTR) continue;
        if (result <= 0) return NO;
        b += result;
        n -= (size_t)result;
    }
    return YES;
}

BOOL recordJSON(NSString *file, NSDictionary *object) {
    int fd = open(CW_PATH(file), O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0600);
    if (fd < 0) return NO;
    BOOL ok = writeJSON(fd, object);
    return close(fd) == 0 && ok;
}

NSString *readLog(NSString *file) {
    struct stat st;
    if (!canonical(file) || lstat(CW_PATH(file), &st) || !safe(st, 0600) ||
        (uint64_t)st.st_size > CW_LOG_LIMIT) return @"";
    NSData *data = [NSData dataWithContentsOfFile:file options:NSDataReadingUncached error:NULL];
    if (!data || data.length != (uint64_t)st.st_size || !stable(file, token(st))) return @"";
    return [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] ?:
           [[NSString alloc] initWithData:data encoding:NSISOLatin1StringEncoding] ?: @"";
}

BOOL cloneDisk(Session *s, NSString *disk, NSString *source, NSString *dir,
               NSString *receipt, struct stat *clone) {
    struct stat b, st;
    if (fstat(s->base, &b) || !safe(b, 0400) || !stable(source, token(b)) ||
        lstat(CW_PATH(disk), &st) != -1 || errno != ENOENT ||
        fclonefileat(s->base, AT_FDCWD, CW_PATH(disk), 0)) return NO;
    int fd = open(CW_PATH(disk), O_RDONLY | O_NOFOLLOW | O_CLOEXEC);
    if (fd < 0) return NO;
    BOOL ok = !fstat(fd, &st) && safe(st, 0400) && st.st_dev == b.st_dev && st.st_ino != b.st_ino &&
        st.st_size == b.st_size && !fchmod(fd, 0600) && !fstat(fd, &st) && safe(st, 0600);
    close(fd);
    if (!ok) return NO;
    *clone = st;
    return stable(source, token(b)) && stable(disk, token(st)) && budget(s) &&
        recordJSON(receipt, @{@"root":dir, @"source":source, @"writable_clone":disk,
            @"source_identity":diskIdentity(b), @"clone_identity":diskIdentity(st)});
}

BOOL reclaimDisk(Session *s, NSString *disk, struct stat clone) {
    if (!clone.st_ino || (s->spawned && !s->reaped) || !canonical(disk)) return NO;
    int fd = open(CW_PATH(disk), O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
    if (fd < 0) return NO;
    struct stat st;
    BOOL ok = !flock(fd, LOCK_EX | LOCK_NB) && !fstat(fd, &st) && safe(st, 0600) &&
        [diskIdentity(st) isEqual:diskIdentity(clone)] && stable(disk, token(st)) && !unlink(CW_PATH(disk));
    close(fd);
    return ok;
}

NSDictionary *statusManifest(NSString *kit, Session *s) {
    NSMutableData *data=[NSMutableData data];
    if (!kit || !checkFile(kit, @"manifest.json", s, @{@"bytes":@(CW_LENGTH), @"sha256":@CW_SEAL},
                          nil, [NSMutableDictionary dictionary], data)) return nil;
    NSDictionary *m=[NSJSONSerialization JSONObjectWithData:data options:0 error:NULL];
    NSString *state=CW_JOIN(kit.stringByDeletingLastPathComponent,@"state");
    struct stat st;
    BOOL busy=NO;
    if (lstat(CW_PATH(state),&st)==0) {
        if (!directory(state,YES)) return nil;
        int fd=open(CW_PATH(state), O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
        if (fd<0) return nil;
        int rc=flock(fd, LOCK_SH | LOCK_NB);
        int err=errno;
        close(fd);
        if (rc && err!=EWOULDBLOCK) return nil;
        busy=rc!=0;
    } else if (errno!=ENOENT) return nil;
    return @{@"busy":CW_BOOL(busy),@"base_identity_match":CW_BOOL(stable(CW_JOIN(assets(kit),CW_DISK),m[@"base_snapshot"])),
             @"runtime_verified":@NO,@"guest_off":NSNull.null};
}
