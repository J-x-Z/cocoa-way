// Session-specific projection of a sealed UMU runtime. Only an opaque CWA1
// descriptor and its digest vary. No host path, command or environment from
// the application manifest is interpreted here.
#define APP_BLOB @"runtime/guest-inputs/Payload/files.cwa"
#define APP_READY @"runtime/guest-inputs/Ready/"

static NSString *appAddons(NSString *kit) {
    return CW_JOIN(kit.stringByDeletingLastPathComponent,@"addons");
}

// Only the inherited owner input is anonymous. Runtime files and clones
// still require the ordinary single-link invariant.
static BOOL appInput(struct stat st) {
    return S_ISREG(st.st_mode) && (st.st_mode & 07777)==0400 &&
           st.st_uid==geteuid() && st.st_nlink==0;
}

static BOOL appDigest(const char *s) {
    return s && strlen(s)==64 && strspn(s,"0123456789abcdef")==64;
}

static NSDictionary *appProjection(NSString *kit, Session *s, NSDictionary *manifest) {
    NSDictionary *source=manifest[@"source_entries"], *entries=manifest[@"entries"];
    NSString *addons=appAddons(kit);
    if (![manifest[@"variant"] isEqual:@"LocalSession-v1"] || source.count!=CW_SOURCE_COUNT ||
        entries.count!=READY_COUNT+8 || !directory(addons,YES) ||
        ![manifest[@"payload_aliases"] isEqual:@{}] || !entries[APP_BLOB] || !entries[CW_SUMS])
        return nil;
    for (NSString *name in entries) {
        if ([name isEqual:APP_BLOB] || [name isEqual:CW_SUMS]) continue;
        NSDictionary *entry=entries[name];
        NSString *leaf=manifest[@"addons"][name];
        if (!leaf) {
            if (![entry isEqual:source[name]]) return nil;
            continue;
        }
        if (![name isEqual:[APP_READY stringByAppendingString:leaf]] ||
            ![leaf isEqual:leaf.lastPathComponent] || ![entry[@"mode"] isEqual:@(0444)] ||
            ![entry[@"executable"] isEqual:@NO]) return nil;
        NSMutableDictionary *pin=[entry mutableCopy];
        pin[@"mode"]=@(0400);
        if (!checkFile(addons,leaf,s,pin,nil,[NSMutableDictionary dictionary],nil)) return nil;
    }
    if (s->payload < 0) return manifest;  // --check, never launches

    uint8_t header[8];
    struct stat data, root;
    int flags=fcntl(s->payload,F_GETFL);
    if (flags<0 || (flags&O_ACCMODE)!=O_RDONLY || !appDigest(s->digest) ||
        fstat(s->payload,&data) || !appInput(data) || lstat(CW_PATH(kit),&root) ||
        data.st_dev!=root.st_dev || data.st_size<72+256 || (uint64_t)data.st_size>513*MIB+72 ||
        flock(s->payload,LOCK_SH|LOCK_NB) || pread(s->payload,header,8,0)!=8 ||
        memcmp(header,"CWA1",4)) return nil;
    uint32_t n=(uint32_t)header[4] | ((uint32_t)header[5]<<8) |
               ((uint32_t)header[6]<<16) | ((uint32_t)header[7]<<24);
    if (!n || n>MIB || 72ULL+n+256>(uint64_t)data.st_size ||
        (uint64_t)data.st_size-72-n>512*MIB) return nil;

    // Replace the sole package line in the approved guest inventory. The
    // guest checks this list before dispatch; the host hashes the APFS clone.
    NSString *pin=[NSString stringWithUTF8String:s->digest];
    NSString *marker=[entries[APP_BLOB][@"sha256"] stringByAppendingString:@"  Payload/files.cwa\n"];
    NSArray *parts=[manifest[@"payload_text"][CW_SUMS] componentsSeparatedByString:marker];
    if (parts.count!=2) return nil;
    NSString *sums=[parts componentsJoinedByString:[pin stringByAppendingString:@"  Payload/files.cwa\n"]];
    NSData *raw=[sums dataUsingEncoding:NSASCIIStringEncoding];
    if (!raw.length || raw.length!=[entries[CW_SUMS][@"bytes"] unsignedLongLongValue] ||
        raw.length>32768) return nil;
    uint8_t hash[CC_SHA256_DIGEST_LENGTH];
    char hex[65];
    CC_SHA256(raw.bytes,(CC_LONG)raw.length,hash);
    for (size_t i=0;i<sizeof(hash);i++) snprintf(hex+i*2,3,"%02x",hash[i]);
    NSMutableDictionary *files=[entries mutableCopy], *doc=[manifest mutableCopy];
    files[APP_BLOB]=@{@"bytes":@(data.st_size),@"sha256":pin,@"mode":@(0444),@"executable":@NO};
    files[CW_SUMS]=@{@"bytes":@(raw.length),@"sha256":[NSString stringWithUTF8String:hex],
                     @"mode":@(0444),@"executable":@NO};
    doc[@"entries"]=files;
    doc[@"payload_text"]=@{CW_SUMS:sums};
    return doc;
}

// The private driver/guest code and the application file use the same
// clone-and-authenticate path. No full application-sized buffer on the host.
static BOOL appStage(NSString *kit, NSString *name, NSString *addon, Session *s,
                     NSDictionary *entry, NSMutableDictionary *local) {
    if (s->lease<0 || s->base<0 || s->spawned || s->payload<0 || cancelled(s) ||
        local[name] || !budget(s) || ((addon!=nil)==[name isEqual:APP_BLOB])) return NO;
    NSString *path=CW_JOIN(kit,name);
    int flags=O_RDONLY|O_CLOEXEC|O_NONBLOCK|O_NOFOLLOW;
    int fd=addon ? open(CW_PATH(CW_JOIN(appAddons(kit),addon)),flags) : s->payload;
    if (fd<0) return NO;
    struct stat src,dst,opened;
    BOOL cloned=!fstat(fd,&src) && (addon ? safe(src,0400) : appInput(src)) &&
        [entry[@"bytes"] isEqual:@(src.st_size)] &&
        !fclonefileat(fd,AT_FDCWD,CW_PATH(path),0);
    if (addon) close(fd);
    if (!cloned || lstat(CW_PATH(path),&dst) || !safe(dst,0400) ||
        src.st_dev!=dst.st_dev || src.st_ino==dst.st_ino) return NO;
    int copy=open(CW_PATH(path),flags);
    BOOL ok=copy>=0 && !fstat(copy,&opened) && [token(opened) isEqual:token(dst)] &&
        !fchmod(copy,0444) && !fstat(copy,&opened) && safe(opened,0444) &&
        checkFile(kit,name,s,entry,nil,local,nil) && [token(opened) isEqual:local[name]] && budget(s);
    if (copy>=0 && close(copy)) ok=NO;
    if (!ok) {
        [local removeObjectForKey:name];
        if (!lstat(CW_PATH(path),&opened) && opened.st_dev==dst.st_dev &&
            opened.st_ino==dst.st_ino && stable(path,token(opened))) unlink(CW_PATH(path));
    }
    return ok;
}
