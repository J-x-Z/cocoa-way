// Session-specific projection of a sealed UMU runtime. Application names are
// pin keys only, never components of a host path or commands to execute.
#define APP_BLOB @"runtime/guest-inputs/Payload/files.cwa"
#define APP_READY @"runtime/guest-inputs/Ready/"
#define APP_TOTAL (8192*MIB)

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

static BOOL appSnapshot(int fd, dev_t volume, struct stat *st) {
    int flags=fcntl(fd,F_GETFL), status=fcntl(fd,F_GETFD);
    return fd>STDERR_FILENO && flags>=0 && (flags&(O_ACCMODE|O_EVTONLY))==O_RDONLY &&
           status>=0 && (status&FD_CLOEXEC) && !fstat(fd,st) && appInput(*st) &&
           st->st_dev==volume && !flock(fd,LOCK_SH|LOCK_NB);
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
    if (!appDigest(s->digest) || lstat(CW_PATH(kit),&root) ||
        !appSnapshot(s->payload,root.st_dev,&data) ||
        data.st_size<72+256 || (uint64_t)data.st_size>513*MIB+72 ||
        pread(s->payload,header,8,0)!=8 || memcmp(header,s->mappedCount ? "CWA2" : "CWA1",4)) return nil;
    uint32_t n=(uint32_t)header[4] | ((uint32_t)header[5]<<8) |
               ((uint32_t)header[6]<<16) | ((uint32_t)header[7]<<24);
    if (!n || n>MIB || 72ULL+n+256>(uint64_t)data.st_size ||
        (uint64_t)data.st_size-72-n>512*MIB) return nil;
    if (s->mappedCount) {
        if (CW_I386 || s->mappedCount>CW_MAPPED_LIMIT) return nil;
        NSMutableSet *seen=[NSMutableSet setWithObject:@(data.st_ino)];
        uint64_t total=(uint64_t)data.st_size-72-n;
        for (size_t i=0;i<s->mappedCount;i++) {
            struct stat part;
            if (!appSnapshot(s->mapped[i],root.st_dev,&part) || part.st_size<=0 ||
                (uint64_t)part.st_size>APP_TOTAL-total || [seen containsObject:@(part.st_ino)]) return nil;
            total+=(uint64_t)part.st_size;
            [seen addObject:@(part.st_ino)];
        }
    }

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

static BOOL appResource(int fd, off_t size) {
    uint8_t tag[4]={0};
    ssize_t n=size<4 ? size : 4;
    if (n<=0 || pread(fd,tag,(size_t)n,0)!=n || !memcmp(tag,"MZ",2) || !memcmp(tag,"#!",2)) return NO;
    uint32_t magic=((uint32_t)tag[0]<<24)|((uint32_t)tag[1]<<16)|((uint32_t)tag[2]<<8)|tag[3];
    switch (magic) {
        case 0x7f454c46: case 0xfeedface: case 0xfeedfacf: case 0xcefaedfe:
        case 0xcffaedfe: case 0xcafebabe: case 0xcafebabf: return NO;
        default: return YES;
    }
}

// Only the controller may name a sidecar. Every clone is hashed and stamped
// in the same private view, including those not listed in the boot journal.
static BOOL appStage(NSString *kit, NSString *name, NSString *addon, Session *s,
                     NSDictionary *entry, NSMutableDictionary *local, size_t index) {
    BOOL mapped=index!=SIZE_MAX;
    if (mapped) {
        if (name || addon || index>=s->mappedCount) return NO;
        name=[NSString stringWithFormat:@"runtime/guest-inputs/Payload/d%03zu",index];
    } else if ((addon!=nil)==[name isEqual:APP_BLOB]) return NO;
    if (s->lease<0 || s->base<0 || s->spawned || s->payload<0 || cancelled(s) ||
        local[name] || !budget(s)) return NO;
    NSString *path=CW_JOIN(kit,name);
    int flags=O_RDONLY|O_CLOEXEC|O_NONBLOCK|O_NOFOLLOW;
    int fd=addon ? open(CW_PATH(CW_JOIN(appAddons(kit),addon)),flags) :
           mapped ? s->mapped[index] : s->payload;
    if (fd<0) return NO;
    struct stat src,dst,opened;
    BOOL cloned=!fstat(fd,&src) && (addon ? safe(src,0400) : appInput(src)) &&
        [entry[@"bytes"] isEqual:@(src.st_size)] &&
        !fclonefileat(fd,AT_FDCWD,CW_PATH(path),0);
    if (addon) close(fd);
    if (!cloned || lstat(CW_PATH(path),&dst) || !safe(dst,0400) ||
        src.st_dev!=dst.st_dev || src.st_ino==dst.st_ino) return NO;
    int copy=open(CW_PATH(path),flags);
    char magic[4];
    BOOL ok=copy>=0 && !fstat(copy,&opened) && [token(opened) isEqual:token(dst)] &&
        (addon || (mapped ? appResource(copy,opened.st_size) :
            pread(copy,magic,4,0)==4 && !memcmp(magic,s->mappedCount ? "CWA2" : "CWA1",4))) &&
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

// Keep the Selected resource grammar separate from the fixed entry and the
// in-package SDL exceptions. None of these strings is used for filesystem I/O.
static BOOL appDataName(NSString *name) {
    if (!name.length || name.length>180 || ![name canBeConvertedToEncoding:NSASCIIStringEncoding]) return NO;
    NSArray *parts=[name componentsSeparatedByString:@"/"];
    if (parts.count>12) return NO;
    for (NSString *part in parts) {
        const char *p=part.UTF8String;
        if (!part.length || part.length>96 || !p || !strchr("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_",p[0]) ||
            strspn(p,"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_. ()+-")!=part.length ||
            [part hasSuffix:@" "] || [part hasSuffix:@"."]) return NO;
    }
    NSString *reserved=@"(?:^|/)(?:con|prn|aux|nul|com[0-9]|lpt[0-9]) *(?:\\.|/|$)"
        @"|(?:^|/)(?:proton|wine|wine64|wineserver|dxvk\\.conf|vkd3d\\.conf)(?:/|$)"
        @"|\\.(?:so|dll|exe)(?:\\.|/|$)"
        @"|\\.(?:com|bat|cmd|drv|sys|py|pyd|pyc|scr|cpl|ocx|msi|ps1|vbs|vbe|js|jse|wsf|wsh|"
        @"msix|msp|hta|sh|jar|dylib|asi|lnk|pif|bash|zsh)(?:/|$)";
    return [name.lowercaseString rangeOfString:reserved options:NSRegularExpressionSearch].location==NSNotFound;
}

static NSString *appArray(NSArray *values) {
    NSData *raw=[NSJSONSerialization dataWithJSONObject:values options:NSJSONWritingWithoutEscapingSlashes error:NULL];
    return raw ? [[NSString alloc] initWithData:raw encoding:NSASCIIStringEncoding] : nil;
}

// Parse only the authenticated, stamped clone. Reproduce the compact form
// with literal ASCII ordering (Foundation's SortedKeys is not ASCII order).
static NSArray *appMappedPins(NSData *raw, uint64_t body, size_t count) {
    NSDictionary *doc=[NSJSONSerialization JSONObjectWithData:raw options:0 error:NULL];
    if (![doc isKindOfClass:NSDictionary.class] || doc.count!=7 || ![doc[@"version"] isEqual:@2] ||
        ![doc[@"entry"] isEqual:@"game.exe"] || ![doc[@"cwd"] isEqual:@"."] ||
        ![doc[@"backend"] isEqual:(CW_DX12 ? @"d3d12-vkd3d32-venus" : @"d3d11-dxvk26")]) return nil;
    NSDictionary *files=doc[@"files"];
    NSArray *mapped=doc[@"mapped"], *argv=doc[@"argv"];
    if (![files isKindOfClass:NSDictionary.class] || !files[@"game.exe"] || files.count>2048 ||
        ![mapped isKindOfClass:NSArray.class] || !count || count>CW_MAPPED_LIMIT || mapped.count!=count ||
        ![argv isKindOfClass:NSArray.class] || argv.count>64 || body>512*MIB) return nil;
    NSUInteger argBytes=0;
    for (NSString *arg in argv) {
        if (![arg isKindOfClass:NSString.class] || !arg.length || arg.length>512 ||
            (argBytes+=arg.length+1)>8192) return nil;
        for (NSUInteger i=0;i<arg.length;i++) {
            unichar c=[arg characterAtIndex:i];
            if (c<32 || c>126) return nil;
        }
    }
    NSString *prev=nil;
    for (NSString *name in mapped) {
        if (![name isKindOfClass:NSString.class] || !files[name] || !appDataName(name) ||
            (prev && [prev compare:name options:NSLiteralSearch]!=NSOrderedAscending)) return nil;
        prev=name;
    }
    NSString *args=appArray(argv), *order=appArray(mapped);
    if (!args || !order) return nil;
    NSMutableString *canonical=[NSMutableString stringWithFormat:
        @"{\"argv\":%@,\"backend\":\"%@\",\"cwd\":\".\",\"entry\":\"game.exe\",\"files\":{",args,doc[@"backend"]];
    NSMutableSet *seen=[NSMutableSet set], *dirs=[NSMutableSet set];
    NSMutableArray *pins=[NSMutableArray arrayWithCapacity:count];
    uint64_t total=0;
    NSArray *names=[files.allKeys sortedArrayUsingComparator:^NSComparisonResult(NSString *a, NSString *b) {
        return [a compare:b options:NSLiteralSearch];
    }];
    for (NSString *name in names) @autoreleasepool {
        NSDictionary *item=files[name];
        if (![item isKindOfClass:NSDictionary.class] || item.count!=2 ||
            ![item[@"bytes"] isKindOfClass:NSNumber.class] || ![item[@"sha256"] isKindOfClass:NSString.class]) return nil;
        NSString *sha=item[@"sha256"], *lower=name.lowercaseString;
        uint64_t size=[item[@"bytes"] unsignedLongLongValue];
        BOOL entry=[name isEqual:@"game.exe"];
        BOOL sdl=[lower isEqual:@"sdl2.dll"] || [lower isEqual:@"sdl3.dll"];
        if (sha.length!=64 || !appDigest(sha.UTF8String) || size>APP_TOTAL-total ||
            (entry && size<256) || (!entry && !sdl && !appDataName(name)) ||
            [seen containsObject:lower]) return nil;
        total+=size;
        if (pins.count<count && [name isEqual:mapped[pins.count]]) {
            if (entry || sdl || !size) return nil;
            [pins addObject:@{@"bytes":@(size),@"sha256":sha,@"mode":@(0444),@"executable":@NO}];
        } else {
            if (size>body) return nil;
            body-=size;
        }
        for (NSUInteger i=0;i<name.length;i++)
            if ([name characterAtIndex:i]=='/') [dirs addObject:[name substringToIndex:i]];
        if (dirs.count>2048) return nil;
        [canonical appendFormat:@"%@\"%@\":{\"bytes\":%llu,\"sha256\":\"%@\"}",seen.count ? @"," : @"",name,size,sha];
        [seen addObject:lower];
    }
    for (NSString *dir in dirs) {
        if ([seen containsObject:dir.lowercaseString]) return nil;
        [seen addObject:dir.lowercaseString];
    }
    [canonical appendFormat:@"},\"mapped\":%@,\"version\":2}\n",order];
    if (body || pins.count!=count || ![[canonical dataUsingEncoding:NSASCIIStringEncoding] isEqualToData:raw]) return nil;
    return pins;
}

static BOOL appStageMapped(NSString *kit, Session *s, NSMutableDictionary *local) {
    NSString *path=CW_JOIN(kit,APP_BLOB);
    NSDictionary *stamp=local[APP_BLOB];
    if (CW_I386 || !stamp || !stable(path,stamp) || cancelled(s)) return NO;
    int fd=open(CW_PATH(path),O_RDONLY|O_CLOEXEC|O_NONBLOCK|O_NOFOLLOW);
    if (fd<0) return NO;
    uint8_t header[72];
    struct stat st;
    BOOL ok=!fstat(fd,&st) && safe(st,0444) && [token(st) isEqual:stamp] && !flock(fd,LOCK_SH|LOCK_NB) &&
        pread(fd,header,sizeof(header),0)==(ssize_t)sizeof(header) && !memcmp(header,"CWA2",4);
    NSMutableData *raw=nil;
    if (ok) {
        uint32_t n=(uint32_t)header[4] | ((uint32_t)header[5]<<8) |
                   ((uint32_t)header[6]<<16) | ((uint32_t)header[7]<<24);
        ok=n && n<=MIB && 72ULL+n+256<=(uint64_t)st.st_size;
        if (ok) {
            raw=[NSMutableData dataWithLength:n];
            ok=pread(fd,raw.mutableBytes,n,72)==(ssize_t)n;
        }
    }
    if (close(fd) || !ok || !stable(path,stamp)) return NO;
    uint8_t hash[CC_SHA256_DIGEST_LENGTH];
    char hex[65];
    CC_SHA256(raw.bytes,(CC_LONG)raw.length,hash);
    for (size_t i=0;i<sizeof(hash);i++) snprintf(hex+i*2,3,"%02x",hash[i]);
    if (memcmp(header+8,hex,64)) return NO;
    NSArray *pins=appMappedPins(raw,(uint64_t)st.st_size-72-raw.length,s->mappedCount);
    if (!pins || pins.count!=s->mappedCount) return NO;
    for (size_t i=0;i<s->mappedCount;i++) @autoreleasepool {
        if (!appStage(kit,nil,nil,s,pins[i],local,i)) return NO;
    }
    return YES;
}
