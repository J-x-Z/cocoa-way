#import "receipt.h"
#include <errno.h>
#include "../../../graphics/core/venus_limits.h"
#if READY_QA || !READY_UMU
#error Local applications require the interactive UMU supervisor
#endif
#ifndef CW_I386_GENERAL
#define CW_I386_GENERAL 0
#endif
#if CW_I386_GENERAL && (CW_I386_GENERAL != 1 || CW_I386 != 1 || CW_DX12 || CW_COMPOSITION)
#error General PE32 receipts require the WoW64 DX11 seat
#endif
// Only the catalog puts its native PE and DXVK modules in app/bin.
// Both PE32 seats still require the same i386 DXVK version below.
#define CW_I386_CATALOG (CW_I386 && !CW_I386_GENERAL)

static NSArray *words(NSString *s) { return [s componentsSeparatedByString:@" "]; }

static NSUInteger count(NSString *s, NSString *key) {
    NSUInteger n = 0, i = 0;
    while (i < s.length) {
        NSRange r = [s rangeOfString:key options:NSLiteralSearch range:NSMakeRange(i, s.length - i)];
        if (r.location == NSNotFound) break;
        ++n;
        i = NSMaxRange(r);
    }
    return n;
}

static BOOL loaded(NSString *s) {
    return count(s, @"G2_VEE_MVK_") == 1 && ![s containsString:@"G2_VKR_PROVIDER"] &&
        [[s componentsSeparatedByString:@"\n"] containsObject:@"G2_VEE_MVK_LOADED sha256=" CW_VEE];
}

static BOOL boolean(id x, BOOL value) {
    return x && CFGetTypeID((__bridge CFTypeRef)x) == CFBooleanGetTypeID() && [x boolValue] == value;
}

static uint64_t number(id x) {
    if ([x isKindOfClass:NSNumber.class] && !boolean(x, YES) && !boolean(x, NO) &&
        strchr("cislqCISLQ", [x objCType][0]) && [x longLongValue] >= 0) return [x unsignedLongLongValue];
    return UINT64_MAX;
}

static BOOL zeros(NSDictionary *row, NSString *keys) {
    for (NSString *key in words(keys)) if (number(row[key]) != 0) return NO;
    return YES;
}

static NSRegularExpression *pattern(NSString *expr) {
    return [NSRegularExpression regularExpressionWithPattern:expr options:0 error:NULL];
}

// Host JSON is flat. Reject truncated/duplicate fields instead of accepting
// JSONSerialization's last value, and never mix guest serial into this stream.
static BOOL events(NSString *s, void (^visit)(NSDictionary *)) {
    NSRegularExpression *key = pattern(@"\"[a-z0-9_]+\"\\s*:");
    NSRegularExpression *tag = pattern(@"\"event\"\\s*:\\s*\"g2_");
    NSUInteger seen = 0;
    for (NSString *line in [s componentsSeparatedByString:@"\n"]) @autoreleasepool {
        if (![line containsString:@"\"event\""]) continue;
        NSRange part = NSMakeRange(0, line.length);
        if (![tag numberOfMatchesInString:line options:0 range:part]) continue;
        if (line.length > 16384 || ++seen > 150000) return NO;
        id row = [NSJSONSerialization JSONObjectWithData:[line dataUsingEncoding:NSUTF8StringEncoding]
                                                options:0 error:NULL];
        if (![row isKindOfClass:NSDictionary.class] || ![row[@"event"] isKindOfClass:NSString.class] ||
            ![row[@"event"] hasPrefix:@"g2_"] || [row count] != [key numberOfMatchesInString:line options:0 range:part])
            return NO;
        visit(row);
    }
    return seen > 0 && seen == [tag numberOfMatchesInString:s options:0 range:NSMakeRange(0, s.length)];
}

static BOOL closed(NSDictionary *e, BOOL quiet) {
    return boolean(e[@"renderer_closed"], YES) && number(e[@"native_opens"]) == 1 &&
        number(e[@"native_closes"]) == 1 && zeros(e, @"maps pins resources aliases") &&
        zeros(e, quiet ? @"contexts alias_pending close_result" : @"failures actual_live_resets");
}

BOOL CWProvider(NSString *log) {
    __block unsigned n = 0;
    __block BOOL valid = NO, quiet = NO;
    BOOL parsed = events(log, ^(NSDictionary *e) {
        n++;
        if (n == 1) {
            quiet = [e[@"event"] isEqual:@"g2_venus_renderer_quiescent"] && closed(e, YES);
            return;
        }
        valid = [e[@"event"] isEqual:@"g2_app_provider_checked"] && [e[@"profile"] isEqual:@"game"] &&
            [e[@"namespace"] isEqual:CW_NS] && number(e[@"budget"]) == CW_VENUS_GAME_BYTES &&
            number(e[@"aperture"]) == CW_VENUS_APERTURE_BYTES && boolean(e[@"opposite_rejected"], YES) &&
            boolean(e[@"image_opened"], NO) && boolean(e[@"vm_created"], NO) && e.count == 8;
    });
    return parsed && quiet && valid && n == 2 && loaded(log);
}

static NSDictionary *record(NSString *text, NSString *tag, NSString *keys) {
    NSString *start = [tag stringByAppendingString:@" "];
    if (count(text, start) != 1) return nil;
    for (NSString *line in [text componentsSeparatedByString:@"\n"]) {
        if (![line hasPrefix:start]) continue;
        NSArray *tokens = words(line), *names = words(keys);
        if (tokens.count != names.count + 1) return nil;
        NSMutableDictionary *result = [NSMutableDictionary dictionary];
        for (NSUInteger i = 0; i < names.count; ++i) {
            NSArray *pair = [tokens[i + 1] componentsSeparatedByString:@"="];
            if (pair.count != 2 || ![pair[0] isEqual:names[i]]) return nil;
            NSString *digits = pair[1];
            long long value = digits.longLongValue;
            if (value < 0 || ![digits isEqualToString:@(value).stringValue]) return nil;
            result[names[i]] = @(value);
        }
        return result;
    }
    return nil;
}

// Append to the pinned local receipt reader. The serial and host streams are distinct.
static NSString *plain(NSString *s) {
    NSString *t = [s stringByReplacingOccurrencesOfString:@"\r\n" withString:@"\n"];
    // agetty can leave this exact prompt on the serial line. Consume it
    // only before a complete journal header, never before a bare marker.
    return [pattern(@"(?m)^(?:alarm login: )?\\[[ \\t]*\\d+\\.\\d+\\][ \\t]+(?:bash|sh)\\[\\d+\\]: ")
            stringByReplacingMatchesInString:t options:0 range:NSMakeRange(0, t.length) withTemplate:@""];
}

// Inserted into the pinned Kit receipt reader. The two event streams never share authority.
static NSArray *playFields(NSString *text,NSString *prefix,NSString *regex) {
    if (count(text,prefix)!=1) return nil;
    for (NSString *line in [text componentsSeparatedByString:@"\n"]) {
        if (![line hasPrefix:prefix]) continue;
        NSTextCheckingResult *m=[pattern(regex) firstMatchInString:line options:0 range:NSMakeRange(0,line.length)];
        if (!m || m.range.location || m.range.length!=line.length) return nil;
        NSMutableArray *a=[NSMutableArray array];
        for (NSUInteger i=1;i<m.numberOfRanges;i++) [a addObject:[line substringWithRange:[m rangeAtIndex:i]]];
        return a;
    }
    return nil;
}

static BOOL outputProof(NSMutableDictionary *r,NSString *text) {
    NSArray *pre=playFields(text,@"CW352_PROFILE ",@"CW352_PROFILE made=[1-3] uid=65534 empty=1 defaults=2 inode=([1-9][0-9]{0,18})");
    NSArray *reg=playFields(text,@"CW352_REG ",@"CW352_REG id=CWV0160 matches=1 inode=([1-9][0-9]{0,18}) edid=([0-9a-f]{256})");
    BOOL temp=pre && reg && [pre[0] isEqual:reg[0]];
    BOOL edid=temp && [reg[1] isEqual:@"00ffffffffffff000ef6600100000000ff880104a000007806ee91a3544c99260f505400000001010101010101010101010101010101624580a070383b403020350000000000001a000000fc004357205649525455414c0a202000000010000000000000000000000000000000000010000000000000000000000000000000e3"];
    r[@"temp_profile_valid"]=CW_BOOL(temp);
    r[@"edid_registry_valid"]=CW_BOOL(edid);
    return edid;
}

static const unsigned char reset358[] =
    "\033[!p\033]104\033\\\033[0m\033[?7h\033[1G\033[0J"
    "\0337\033[32766;32766H\033[6n\0338";
_Static_assert(sizeof(reset358)-1==50, "getty length");

static BOOL hasReset358(NSString *raw) {
    if (raw.length<sizeof(reset358)) return NO;
    for (NSUInteger i=0;i<sizeof(reset358)-1;i++)
        if ([raw characterAtIndex:i]!=reset358[i]) return NO;
    return YES;
}

static NSData *unpackLog(NSString *, NSMutableDictionary *);

// Match only complete controller journal records, never application output.
static NSDictionary *appFields(NSString *body) {
    NSMutableDictionary *fields=[NSMutableDictionary dictionary];
    for (NSString *pair in words(body)) {
        NSArray *kv=[pair componentsSeparatedByString:@"="];
        if (kv.count!=2 || ![kv[0] length] || ![kv[1] length] || fields[kv[0]]) return nil;
        fields[kv[0]]=kv[1];
    }
    return fields;
}

static BOOL appJournal(NSMutableDictionary *r, NSString *serial, NSArray *hashNames) {
    NSMutableSet *missing=[NSMutableSet setWithArray:hashNames];
    if (missing.count!=READY_COUNT || missing.count!=hashNames.count ||
        ![missing containsObject:@"Payload/files.cwa"] || [missing containsObject:@"Ready/payload.json"]) return NO;
    NSRegularExpression *header=pattern(@"^(?:alarm login: )?\\[ *([0-9]{1,6})\\.([0-9]{6})\\] bash\\[([1-9][0-9]{0,8})\\]: ([!-~][ -~]{0,480})\\r?$");
    NSRegularExpression *pidRx=pattern(@"^[1-9][0-9]{0,8}$");
    NSString *driver=@"G2_ICD_FORCED driver=/usr/share/vulkan/icd.d/virtio_icd.json";
    NSString *shell=nil,*router=nil,*app=nil,*controller=nil,*resultOwner=nil,*writer=nil;
    BOOL prefix=NO, started=NO, logOpen=NO, logClosed=NO;
    BOOL profile=NO, primary=NO, live=NO, waited=NO, exited=NO, reg=NO, done=NO;
    NSUInteger helpers=0;
    uint64_t previous=0;
    for (NSString *raw in [serial componentsSeparatedByString:@"\n"]) @autoreleasepool {
        if (![raw containsString:@": OK"] && ![raw containsString:@"G2_ICD_FORCED"] &&
            ![raw containsString:@"G2_ICD_GUEST_RESULT"] && ![raw containsString:@"CW352_"] &&
            ![raw containsString:@"CW_APP_"] && ![raw containsString:@"CW_LINK_WAIT"] &&
            ![raw containsString:@"CW_WSI_CLIENT"] && ![raw containsString:@"CW_WLOG_"]) continue;
        BOOL reset=hasReset358(raw);
        NSString *line=reset?[raw substringFromIndex:sizeof(reset358)-1]:raw;
        NSRange range=NSMakeRange(0,line.length);
        NSTextCheckingResult *m=[header firstMatchInString:line options:0 range:range];
        if (done || !m || !NSEqualRanges(m.range,range)) return NO;
        uint64_t now=[[line substringWithRange:[m rangeAtIndex:1]] longLongValue]*1000000ULL+
                     [[line substringWithRange:[m rangeAtIndex:2]] longLongValue];
        if (!now || now<previous) return NO;
        previous=now;
        NSString *pid=[line substringWithRange:[m rangeAtIndex:3]];
        NSString *body=[line substringWithRange:[m rangeAtIndex:4]];
        if (reset && (!controller || live || ![line hasPrefix:@"["] ||
            !((!shell && [body hasPrefix:@"CW_APP_REGISTER "]) ||
              (!router && [body hasPrefix:@"CW_WSI_CLIENT "])))) return NO;
        if ([body hasSuffix:@": OK"]) {
            NSString *name=[body substringToIndex:body.length-4];
            if (resultOwner || ![missing containsObject:name]) return NO;
            [missing removeObject:name];
            continue;
        }
        if ([body isEqual:driver]) {
            if (missing.count || resultOwner) return NO;
            resultOwner=pid;
            continue;
        }
        if (!resultOwner) return NO;
        NSRange space=[body rangeOfString:@" "];
        if (space.location==NSNotFound) return NO;
        NSString *tag=[body substringToIndex:space.location];
        // Validate writer provenance here. unpackLog verifies the bounded
        // stderr transport (sequence, gzip, SHA), not the text of a program.
        if ([tag hasPrefix:@"CW_WLOG_"]) {
            if (!exited || logClosed) return NO;
            if ([tag isEqual:@"CW_WLOG_BEGIN"] && !logOpen && [pid isEqual:controller]) logOpen=YES;
            else if ([tag isEqual:@"CW_WLOG_DATA"] && logOpen && (!writer || [writer isEqual:pid])) writer=pid;
            else if ([tag isEqual:@"CW_WLOG_END"] && writer && [pid isEqual:controller]) logClosed=YES;
            else return NO;
            continue;
        }
        NSDictionary *f=appFields([body substringFromIndex:NSMaxRange(space)]);
        if (!f) return NO;
        if ([tag isEqual:@"CW_APP_PREFIX"]) {
#if CW_I386_CATALOG
            if (prefix || ![body isEqual:@"CW_APP_PREFIX exe=Heaven.exe version=win10 scope=AppDefaults method=user.reg seed=before-servers readback=1 reg_clients=0"]) return NO;
#else
            if (prefix || ![body isEqual:@"CW_APP_PREFIX exe=game.exe version=win10 scope=AppDefaults method=user.reg seed=before-servers readback=1 reg_clients=0"]) return NO;
#endif
            prefix=YES;
            controller=pid;
        } else if ([tag isEqual:@"CW352_PROFILE"]) {
            if (!prefix || profile) return NO;
            profile=YES;
        } else if ([tag isEqual:@"CW_APP_BEGIN"]) {
            if (!profile || started || ![pid isEqual:controller] ||
#if CW_I386_CATALOG
                ![body isEqual:@"CW_APP_BEGIN route=umu11 profile=interactive uid=65534 net=lo ports=4 app=Heaven.exe"]) return NO;
#else
                ![body isEqual:@"CW_APP_BEGIN route=umu11 profile=interactive uid=65534 net=lo ports=4 app=game.exe"]) return NO;
#endif
            started=YES;
        } else if ([tag isEqual:@"CW_APP_REGISTER"]) {
            if (!started || shell || [pid isEqual:controller] || !f[@"python"] || !f[@"pid"] ||
                ![pidRx firstMatchInString:f[@"python"] options:0 range:NSMakeRange(0,[f[@"python"] length])] ||
                [f[@"python"] intValue]<=1 || [f[@"python"] isEqual:f[@"pid"]] ||
                [pid isEqual:f[@"python"]]) return NO;
            shell=pid;
            app=f[@"pid"];
        } else if ([tag isEqual:@"CW_WSI_CLIENT"]) {
            // The Wayland router and /proc observer run concurrently.
            if (!started || waited || (router && ![pid isEqual:router]) || f.count!=1) return NO;
            router=pid;
            if ([f[@"role"] isEqual:@"primary"] && !primary) primary=YES;
            else if (![f[@"role"] isEqual:@"helper"] || ++helpers>8) return NO;
        } else if ([tag isEqual:@"CW_APP_LIVE"]) {
            if (live || ![shell isEqual:pid] || ![app isEqual:f[@"pid"]] ||
                !f[@"pid"] || ![pidRx firstMatchInString:f[@"pid"] options:0 range:NSMakeRange(0,[f[@"pid"] length])] ||
                [f[@"pid"] intValue]<=1 || [pid isEqual:f[@"pid"]] ||
                ![f[@"required"] isEqual:(CW_DX12 ? @"16" : @"15")] || ![f[@"renderD128"] isEqual:@"1"]) return NO;
            live=YES;
        } else if ([tag isEqual:@"CW_LINK_WAIT"]) {
            if (waited || ![shell isEqual:pid] || ![f[@"pid"] isEqual:app] ||
                ![f[@"path"] isEqual:@"proton-timeout"] || f.count!=4 ||
                ![f[@"live"] isEqual:(live ? @"1" : @"0")]) return NO;
            if (!live || ![f[@"code"] isEqual:@"0"]) {
                // Preserve only the observed phase and a common loader exit.
                // A module not yet mapped by /proc is not necessarily missing.
                int code=[f[@"code"] intValue];
                if (code>=0 && code<=255 && [f[@"code"] isEqual:@(code).stringValue])
                    r[@"cw_app_failure"]=live ? @"runtime" : (code==53 ? @"early53" : @"early");
                return NO;
            }
            if (!primary || [router isEqual:shell] || [router isEqual:app]) return NO;
            waited=YES;
        } else if ([tag isEqual:@"CW_APP_EXIT"]) {
            if (!waited || exited || ![f[@"code"] isEqual:@"0"] || ![f[@"live"] isEqual:@"1"] ||
                (f[@"pid"] && ![f[@"pid"] isEqual:app]) ||
                ![pid isEqual:shell]) return NO;
            exited=YES;
        } else if ([tag isEqual:@"CW352_REG"]) {
            if (!logClosed || reg) return NO;
            reg=YES;
        } else if ([tag isEqual:@"CW_APP_END"]) {
            if (!reg || r[@"bridge_status"] || ![controller isEqual:pid] ||
                ![body isEqual:@"CW_APP_END status=0"]) return NO;
            r[@"bridge_status"]=@([f[@"status"] intValue]);
        } else if ([tag isEqual:@"G2_ICD_GUEST_RESULT"]) {
            if (!r[@"bridge_status"] || ![pid isEqual:resultOwner] || ![body isEqual:@"G2_ICD_GUEST_RESULT exit=0"]) return NO;
            r[@"guest_status"]=@([f[@"exit"] intValue]);
            done=YES;
        } else return NO;
    }
    return done;
}

static BOOL guest(NSMutableDictionary *r, NSString *serial, NSString *host, NSArray *hashNames) {
    NSString *text=plain(serial);
    NSDictionary *input=record(host,@"CW_LOCAL_INPUT",@"keys buttons relative locks focus sent answered rejected");
    if (input) r[@"input"]=input;
    uint64_t left=number(input[@"sent"]);
    BOOL complete=input && left==number(input[@"answered"]) && number(input[@"rejected"])==0;
    BOOL all=complete;
    for (NSString *key in words(@"keys buttons relative locks focus")) {
        uint64_t n=number(input[key]);
        if (!n) all=NO;
        if (n>left) complete=NO;
        else left-=n;
    }
    r[@"input_transport_complete"]=CW_BOOL(complete);
    r[@"all_input_classes_seen"]=CW_BOOL(all && complete);
    r[@"cw_app_api"] = CW_DX12 ? @"d3d12" : @"d3d11";
    BOOL separated=![host containsString:@"CW_APP_"] && ![host containsString:@"CW_LINK_WAIT"] &&
        ![host containsString:@"CW_READY_"] && ![host containsString:@"CW_WSI_CLIENT"] &&
        ![text containsString:@"CW_LOCAL_INPUT"] && ![text containsString:@"\"event\":\"g2_"] &&
        ![text containsString:@"CW_WSI_ROUTER_ERROR"] && ![text containsString:@"CW_LINK_BRIDGE"] &&
        ![text containsString:@"CW_PROTON_DIAG"] && ![text containsString:@"Traceback (most recent call last)"];
    // Failed launches also include CW_LINK_BRIDGE. Never promote their
    // partial journal into evidence, even if an earlier record is valid.
    NSMutableDictionary *journal=separated ? r : [NSMutableDictionary dictionary];
    BOOL route=appJournal(journal,serial,hashNames) && separated;
    if (!separated && journal[@"cw_app_failure"]) r[@"cw_app_failure"]=journal[@"cw_app_failure"];
    BOOL monitor=outputProof(r,text);
    NSData *log=route ? unpackLog(serial,r) : nil;
    BOOL logOK=log!=nil;
    // Corroborate the sealed module inventory with the active renderer.
    // Program output can veto a route; it never establishes one on its own.
    NSString *runtime=log ? [[NSString alloc] initWithData:log encoding:NSISOLatin1StringEncoding] : nil;
#if CW_DX12
    BOOL swap=[runtime containsString:@"info:vkd3d-proton:dxgi_vk_swap_chain_recreate_swapchain_in_present_task: Got "];
#else
    BOOL swap=[runtime containsString:@"Presenter: Actual swapchain"];
#endif
    // Wine helpers have their own reduced Wayland globals. Identify the
    // primary Windows process by its native PE, not a fixed Wine PID.
#if CW_I386_CATALOG
    NSRegularExpression *image=pattern(@"(?im)^([0-9a-f]{4,8}):[0-9a-f]{4,8}:trace:loaddll:build_module Loaded L\"[^\"\\r\\n]*\\\\\\\\kit\\\\\\\\app\\\\\\\\bin\\\\\\\\Heaven\\.exe\" at [0-9a-f]+: native\\r?$");
#else
    NSRegularExpression *image=pattern(@"(?im)^([0-9a-f]{4,8}):[0-9a-f]{4,8}:trace:loaddll:build_module Loaded L\"[^\"\\r\\n]*\\\\\\\\kit\\\\\\\\app\\\\\\\\game\\.exe\" at [0-9a-f]+: native\\r?$");
#endif
    NSTextCheckingResult *hit=runtime ? [image firstMatchInString:runtime options:0 range:NSMakeRange(0,runtime.length)] : nil;
    NSString *pid=hit ? [runtime substringWithRange:[hit rangeAtIndex:1]] : nil;
    BOOL pointer=NO, relative=NO, dxgi=NO, api=NO;
#if CW_COMPOSITION
    BOOL dcomp=NO;
#endif
    if (pid && strtoul(pid.UTF8String,NULL,16)) {
        NSString *prefix=[pid stringByAppendingString:@":"];
        for (NSString *line in [runtime componentsSeparatedByString:@"\n"]) {
            if (![line hasPrefix:prefix]) continue;
            if ([line containsString:@":trace:waylanddrv:registry_handle_global interface="]) {
                pointer |= [line containsString:@"=zwp_pointer_constraints_v1 version=1 id="];
                relative |= [line containsString:@"=zwp_relative_pointer_manager_v1 version=1 id="];
            } else if ([line containsString:@":trace:loaddll:build_module Loaded "] &&
                       [line hasSuffix:@": native"]) {
#if CW_I386_CATALOG
                dxgi |= [line.lowercaseString containsString:@"\\\\kit\\\\app\\\\bin\\\\dxgi.dll\" at "];
#else
                dxgi |= [line.lowercaseString containsString:@"\\\\kit\\\\app\\\\dxgi.dll\" at "];
#if CW_COMPOSITION
                dcomp |= [line.lowercaseString containsString:@"\\\\kit\\\\app\\\\dcomp.dll\" at "];
#endif
#endif
#if CW_DX12
                api |= [line.lowercaseString containsString:@"\\\\kit\\\\app\\\\d3d12.dll\" at "];
#else
#if CW_I386_CATALOG
                api |= [line.lowercaseString containsString:@"\\\\kit\\\\app\\\\bin\\\\d3d11.dll\" at "];
#else
                api |= [line.lowercaseString containsString:@"\\\\kit\\\\app\\\\d3d11.dll\" at "];
#endif
#endif
            }
        }
    }
    r[@"pointer_protocols_advertised"]=CW_BOOL(pointer && relative);
    r[@"native_modules_verified"]=CW_BOOL(dxgi && api);
#if CW_I386
    NSString *version=@"info:  DXVK: v2.6-cwq1";
#elif CW_COMPOSITION
    NSString *version=@"info:  DXVK: v2.6-cwcomp1";
#else
    NSString *version=@"info:  DXVK: 2.6.0";
#endif
    BOOL driver=dxgi && api && swap && [runtime containsString:version] &&
        [runtime containsString:@"Virtio-GPU Venus (Apple "] && [runtime containsString:@"Driver : venus "];
    if (!swap && dxgi && api && ([runtime containsString:@"CW_DXGI_COMPOSITION unsupported"] ||
                                [runtime containsString:@"CW_DXGI_COMPOSITION dummy"]))
        r[@"cw_app_failure"]=@"composition";
#if CW_COMPOSITION
    // Ordinary HWND games do not need DComp. A binding witness, however,
    // requires the matched native module in the same primary process.
    BOOL bound=[runtime containsString:@"CW: Composition window bound"];
    if (bound && !dcomp) driver=NO;
    r[@"composition_bound"]=CW_BOOL(bound && dcomp && dxgi && api);
#endif
    r[@"swapchain_verified"]=CW_BOOL(driver);
    r[@"window_log_verified"]=CW_BOOL(logOK);
    r[@"journal_order_valid"]=CW_BOOL(route);
    r[@"route_valid"]=CW_BOOL(route && monitor);
    r[@"cw_app_seen"]=CW_BOOL(route && monitor);
    return route && monitor && logOK && driver && complete && number(r[@"bridge_status"])==0;
}

static BOOL counters(NSDictionary *p) {
    BOOL cadence = p[@"cadence_span_ns"] != nil;
    if (p.count != (cadence ? 19 : 12)) return NO;
    if (cadence) {
        if (number(p[@"unique_presented"]) < 2 || number(p[@"unique_presented"]) > 65536) return NO;
        for (NSString *key in words(@"cadence_span_ns cadence_p50_ns cadence_p95_ns cadence_p99_ns "
                                    @"cadence_longest_ns cadence_slow_1_ns cadence_slow_01_ns"))
            if (number(p[key]) == UINT64_MAX) return NO;
    }
    for (NSString *k in words(@"surface_frames mtl_submitted presented_nonzero presented_missing unique_presented receipt_pending receipt_overflow rx_to_presented_samples"))
        if (number(p[k]) == UINT64_MAX) return NO;
    uint64_t shown = number(p[@"presented_nonzero"]), missing = number(p[@"presented_missing"]);
    uint64_t n = number(p[@"rx_to_presented_samples"]), unique = number(p[@"unique_presented"]);
    uint64_t pending = number(p[@"receipt_pending"]), overflow = number(p[@"receipt_overflow"]);
    uint64_t a = number(p[@"rx_to_presented_p50_ns"]), b = number(p[@"rx_to_presented_p95_ns"]);
    uint64_t c = number(p[@"rx_to_presented_p99_ns"]);
    id trunc = p[@"rx_to_presented_truncated"];
    if (shown>UINT64_MAX-missing || pending>UINT64_MAX-overflow) return NO;
    BOOL validTimes = n ? (c != UINT64_MAX && a <= b && b <= c && (n > 1 || a == c)) :
        (p[@"rx_to_presented_p50_ns"] == NSNull.null && p[@"rx_to_presented_p95_ns"] == NSNull.null &&
         p[@"rx_to_presented_p99_ns"] == NSNull.null);
    return shown + missing == number(p[@"mtl_submitted"]) && pending + overflow <= missing &&
        pending <= 128 && unique <= shown && unique <= number(p[@"surface_frames"]) &&
        n <= unique && n <= 65536 && validTimes &&
        (boolean(trunc, NO) || (boolean(trunc, YES) && n == 65536 && n < unique));
}

#include "../../../graphics/core/venus_context.h"

#ifndef CW_GAME_SLOT
#define CW_GAME_SLOT 0
#endif

static BOOL replyValid(NSDictionary *e, uint64_t *submissions, uint64_t *fences, BOOL *staging) {
    uint64_t cmd = number(e[@"command"]), code = number(e[@"code"]);
    if (code < 0x1100 || code >= 0x1200 || cmd > UINT32_MAX) return NO;
    if (cmd == 0x10c) {
        uint64_t size = number(e[@"blob_size"]), ident = number(e[@"blob_id"]);
        BOOL frame = CW_GAME_SLOT && !ident && size == CW_VENUS_FRAME_BYTES;
        if (ident == UINT64_MAX || !size || (!frame && size > (ident ? CW_VENUS_DEVICE_BYTES : 8*MIB))) return NO;
        if (ident && size == 32*MIB) *staging = YES;
    }
    if (cmd == 0x207) {
        ++*submissions;
        uint64_t ring = number(e[@"ring"]), size = number(e[@"submit_bytes"]);
        if (ring == 1) ++*fences;
        if (ring > 255 || size > UINT32_MAX || (!size && (ring != 1 ||
            !boolean(e[@"fenced"], YES) || number(e[@"request_bytes"]) != 32))) return NO;
    }
    return YES;
}

static BOOL mapping(NSDictionary *e, BOOL opening, NSMutableSet *seen, NSMutableDictionary *live) {
    id key = e[@"serial"];
    if (number(key) == UINT64_MAX || !boolean(e[@"success"], YES) || number(e[@"aperture"]) != CW_VENUS_APERTURE_BYTES)
        return NO;
    uint64_t b = number(e[@"bytes"]), off = number(e[@"offset"]), t = number(e[@"monotonic_ns"]);
    if (!cw_venus_room(off,b,CW_VENUS_APERTURE_BYTES) || t == UINT64_MAX || number(e[@"host_pointer"]) == UINT64_MAX)
        return NO;
    if (opening) {
        if ([seen containsObject:key]) return NO;
        [seen addObject:key];
        live[key] = e;
    } else {
        NSDictionary *start = live[key];
        if (!start || number(start[@"monotonic_ns"]) >= t) return NO;
        for (NSString *name in words(@"host_pointer offset bytes"))
            if (![start[name] isEqual:e[name]]) return NO;
        [live removeObjectForKey:key];
    }
    return YES;
}

static BOOL actionClosed(NSDictionary *e, BOOL quiet, unsigned n) {
    return n>=1 && boolean(e[@"renderer_closed"], YES) &&
        number(e[@"native_opens"])==n && number(e[@"native_closes"])==n &&
        zeros(e,@"maps pins resources aliases") &&
        zeros(e,quiet ? @"contexts alias_pending close_result" : @"failures actual_live_resets");
}

// The renderer can outlive a context. CTX_CREATE/DESTROY delimit generations;
// only a balanced zero-resource notification closes a renderer epoch.
typedef cw_venus_context Context;
typedef struct {
    unsigned opens, closes, pending, begins, ends, active, probes, games, concurrent, frameContexts;
    unsigned waiting, attachDue, resources;
    uint32_t displayOwner, displayResource, retiringID;
    BOOL displayBound, capsetRead;
    Context context[CW_VENUS_DRAW_CONTEXTS + CW_GAME_SLOT];
    cw_venus_blob_book blobs;
    uint64_t callbackSerial, callbackSize, callbackOffset;
    BOOL finalUnref;
    uint64_t maps, mapReplies, unmaps, mappedDevice, peakDevice;
    uint64_t bytesLive, retiring, peakBytes, accounted, completed, finalSyncs, setupFences;
} Epoch;

// Parse a successful run of Venus SUBMIT_3D(24) in strict wire order.
// Preserve setup and terminal checks; publish nothing on a bad prefix.
static BOOL actionSpan(Epoch *p, NSDictionary *e, uint64_t *submissions, uint64_t *fences) {
    uint64_t id64=number(e[@"context"]), n=number(e[@"count"]);
    NSString *encoded=e[@"lanes"];
    if (e.count!=4 || !id64 || id64>UINT32_MAX || !n || n>1024 ||
        p->finalUnref || p->opens!=p->closes+1 ||
        ![encoded isKindOfClass:NSString.class] || encoded.length!=4*((n+23)/24)) return NO;
    NSData *lanes=[[NSData alloc] initWithBase64EncodedString:encoded options:0];
    const uint8_t *bits=lanes.bytes;
    if (lanes.length!=(n+7)/8 || ![[lanes base64EncodedStringWithOptions:0] isEqual:encoded] ||
        ((n%8) && (bits[n/8]>>(n%8)))) return NO;
    for (size_t i=0; i<sizeof p->context/sizeof *p->context; ++i) {
        Context *c=&p->context[i];
        if (!c->active || c->id!=id64) continue;
        BOOL mapped=cw_venus_device_mapped(&p->blobs,c);
        if (!cw_venus_submit_order(c,p->pending,p->retiring,p->resources,mapped,24))
            return NO;
        Context next=*c;
        for (size_t k=0; k<n; ++k)
            if (!cw_venus_submit(&next,(bits[k/8]>>(k%8))&1,56,24,mapped)) return NO;
        *fences+=next.fences-c->fences;
        *submissions+=n;
        *c=next;
        return YES;
    }
    return NO;
}

static BOOL actionReply(Epoch *p, NSDictionary *e, uint64_t submissions, uint64_t fences) {
    uint64_t cmd=number(e[@"command"]), bytes=number(e[@"request_bytes"]), code=number(e[@"code"]);
    uint64_t ctx=number(e[@"context"]), ring=number(e[@"ring"]);
    uint64_t op=0, ordinal=0;
    if (e[@"vn_op"] || e[@"vn_ring"]) {
        op=number(e[@"vn_op"]);
        ordinal=number(e[@"vn_ring"]);
        if (cmd!=519 || (op!=CW_VN_CREATE && op!=CW_VN_DESTROY) ||
            !ordinal || ordinal>CW_VN_RINGS) return NO;
    }
    BOOL resourceCmd=cmd==268 || cmd==520 || cmd==521 || cmd==514 || cmd==515 || cmd==258;
    uint64_t resource=number(e[@"resource"]);
    if ((resourceCmd ? (!resource || resource>UINT32_MAX) : e[@"resource"]!=nil) ||
        (cmd!=520 && e[@"map_offset"]) || (op!=CW_VN_CREATE && e[@"vn_resource"])) return NO;
    if (ctx>UINT32_MAX || ring>1 || number(e[@"generation"]) || !boolean(e[@"fenced"],ring==1 || (cmd==519 && bytes==48)) ||
        (ring && cmd!=519) || fences>submissions || (p->finalUnref && cmd!=258) ||
        (cmd!=519 && !cw_venus_reply_order(p->pending,cmd,p->retiring,p->resources))) return NO;
    if (cmd==264 || cmd==265) {
        if (ctx || bytes!=32 || code!=(cmd==264 ? 4354 : 4355)) return NO;
        // The display file opens before Mesa's first GET_CAPSET. Only the
        // initial, attached display owner may be live during this query.
        if (p->opens && (cmd!=265 || p->capsetRead || !p->displayBound ||
            !p->displayOwner || p->begins!=1 || p->active!=1 || p->resources!=1 ||
            p->attachDue || p->retiring || submissions)) return NO;
        if (cmd==265) p->capsetRead=YES;
        return YES;
    }
    if (code!=(cmd==520 ? 4358 : 4352)) return NO;
    Context *c=NULL, *slot=NULL;
    for (unsigned i=0;i<sizeof p->context/sizeof *p->context;i++) {
        Context *candidate=&p->context[i];
        if (!candidate->active) slot=candidate;
        else if (candidate->id==ctx) c=candidate;
    }
    if (cmd==512) {
        if (!ctx || c || !slot || bytes!=96 ||
            !cw_venus_context_room(p->active,p->displayOwner!=0)) return NO;
        c=slot;
        if (p->opens==p->closes) {
            if (p->resources || p->active || p->bytesLive || p->retiring) return NO;
            ++p->opens;
        }
        *c=(Context){.active=YES,.id=(uint32_t)ctx,.lifetime=p->begins+1};
        ++p->begins;
        ++p->active;
        p->concurrent=MAX(p->active,p->concurrent);
        return YES;
    }
    cw_venus_blob *blob=resourceCmd ? cw_venus_blob_find(&p->blobs,resource) : NULL;
    if (cmd==258) {
        if (ctx || bytes!=32 || !p->resources || p->pending!=258) return NO;
        if (!p->retiring || p->retiring>p->bytesLive || resource!=p->retiringID ||
            !blob || blob->bytes!=p->retiring || !cw_venus_blob_unref(blob)) return NO;
        p->bytesLive-=p->retiring;
        p->retiring=0;
        p->retiringID=0;
        --p->resources;
        p->pending=0;
        p->finalUnref=NO;
        return YES;
    }
    if (p->opens!=p->closes+1) return NO;
    if (cmd==520 || cmd==521) {
        if (ctx || p->pending!=cmd || bytes!=(cmd==520 ? 40 : 32)) return NO;
        if (cmd==520) {
            if (!p->waiting || number(e[@"map_offset"])!=p->callbackOffset ||
                !cw_venus_blob_map(blob,p->callbackSerial,p->callbackSize)) return NO;
            --p->waiting;
            ++p->mapReplies;
            ++p->attachDue;
            if (blob->device) {
                p->mappedDevice+=blob->bytes;
                p->peakDevice=MAX(p->peakDevice,p->mappedDevice);
            }
        } else {
            if (!blob || p->retiring || blob->bytes>p->bytesLive ||
                (blob->device && blob->bytes>p->mappedDevice) ||
                !cw_venus_blob_unmap(blob,p->callbackSerial,p->callbackSize)) return NO;
            if (blob->device) p->mappedDevice-=blob->bytes;
            p->retiring=blob->bytes;
            p->retiringID=blob->id;
            ++p->unmaps;
        }
        p->callbackSerial=p->callbackSize=p->callbackOffset=0;
        p->pending=cmd==520 ? 0 : 258;
        return YES;
    }
    if (!ctx || !c || (c->terminal && cmd!=515 && cmd!=513 && op!=CW_VN_DESTROY)) return NO;
    if (c->finalSync && !c->terminal && (cmd!=519 || (bytes!=56 && bytes!=48))) return NO;
    switch (cmd) {
        case 268: {
            uint64_t n=number(e[@"blob_size"]);
            BOOL device=number(e[@"blob_id"])!=0, frame=!device && n==CW_VENUS_FRAME_BYTES;
            if (bytes!=56 || number(e[@"blob_flags"])!=1 || number(e[@"blob_mem"])!=2 ||
                p->resources>=CW_VENUS_GAME_RESOURCES || blob || !n || n%16384) return NO;
            if (frame) {
                if (!CW_GAME_SLOT || !cw_venus_frame_create(c,n,device,
                    p->begins==1 && p->active==1 && !p->resources)) return NO;
            } else if (c->frameSlot || (c->created<2 &&
                       (device || n!=(c->created==0 ? 147456 : MIB)))) return NO;
            if (!cw_venus_room(p->bytesLive,n,CW_VENUS_GAME_BYTES) ||
                !cw_venus_blob_create(&p->blobs,c,resource,n,device)) return NO;
            if (frame) {
                c->frameSlot=true;
                p->displayOwner=c->id;
                p->displayResource=(uint32_t)resource;
            }
            p->bytesLive+=n;
            p->peakBytes=MAX(p->peakBytes,p->bytesLive);
            ++p->resources;
            ++p->waiting;
            return YES;
        }
        case 514:
            if (bytes!=32 || !p->attachDue || !cw_venus_blob_attach(blob,c)) return NO;
            --p->attachDue;
            return YES;
        case 515:
            return bytes==32 && cw_venus_blob_detach(blob,c);
        case 519: {
            BOOL mapped=cw_venus_device_mapped(&p->blobs,c);
            cw_venus_blob *backing=op==CW_VN_CREATE ?
                cw_venus_blob_find(&p->blobs,number(e[@"vn_resource"])) : NULL;
            return cw_venus_submit_order(c,p->pending,p->retiring,p->resources,
                                         mapped,number(e[@"submit_bytes"])) &&
                   cw_venus_submit_record(c,ring,bytes,number(e[@"submit_bytes"]),
                                          mapped,op,ordinal,backing);
        }
        case 513:
            if (bytes!=24 || !p->active) return NO;
            switch (cw_venus_closed_role(c)) {
                case CW_VENUS_RENDER: ++p->games; break;
                case CW_VENUS_FRAME:
                    if (p->displayOwner!=c->id || !p->displayBound) return NO;
                    p->displayOwner=0;
                    ++p->frameContexts;
                    break;
                case CW_VENUS_PROBE: ++p->probes; break;
                default: return NO;
            }
            p->finalSyncs+=c->finalSync;
            p->setupFences+=c->setupFences;
            p->accounted+=c->submits;
            p->completed+=c->fences;
            c->active=NO;
            --p->active;
            ++p->ends;
            return YES;
        default: return NO;
    }
}

static BOOL actionMap(Epoch *p,NSDictionary *e,BOOL opening,BOOL begin,
                      NSMutableDictionary *state,NSMutableSet *seen,NSMutableDictionary *live) {
    if (p->opens!=p->closes+1 || !p->resources || (opening && !p->active)) return NO;
    uint64_t size=number(e[@"bytes"]), retained=number(e[@"retained"]);
    if (begin) {
        if (state[@"begin"] || p->pending || p->callbackSerial || (opening && !p->waiting) ||
            !boolean(e[@"success"],YES) ||
            number(e[@"monotonic_ns"])==UINT64_MAX || retained!=live.count+opening ||
            (!opening && !live.count)) return NO;
        state[@"begin"]=e;
        p->pending=opening ? 2 : 3;
        return YES;
    }
    NSDictionary *initial=state[@"begin"];
    if (!initial || p->pending!=(opening ? 2 : 3) ||
        number(initial[@"monotonic_ns"])>=number(e[@"monotonic_ns"])) return NO;
    for (NSString *key in words(@"host_pointer offset bytes aperture serial"))
        if (![initial[key] isEqual:e[key]]) return NO;
    if (!mapping(e,opening,seen,live) || retained!=live.count) return NO;
    [state removeObjectForKey:@"begin"];
    // Only the following successful virtio reply identifies this mapping.
    // Never guess its owner or memory class from a matching allocation size.
    p->callbackSerial=number(e[@"serial"]);
    p->callbackSize=size;
    p->callbackOffset=number(e[@"offset"]);
    if (opening) ++p->maps;
    p->pending=opening ? 520 : 521;
    return YES;
}

static BOOL actionClose(Epoch *p,NSDictionary *e,uint64_t submissions,uint64_t fences) {
    if (p->active || p->begins!=p->ends || p->begins!=p->games+p->probes+p->frameContexts ||
        p->opens!=p->closes+1 || p->finalUnref || p->pending!=258 || p->resources!=1 ||
        p->mappedDevice || p->waiting || p->attachDue || !p->maps || p->mapReplies!=p->maps ||
        p->unmaps!=p->maps || !actionClosed(e,YES,p->opens)) return NO;
    // The renderer closes before the last UNREF response, not after it.
    cw_venus_blob *last=cw_venus_blob_find(&p->blobs,p->retiringID);
    if (!last || last->phase!=CW_VN_DETACHED || last->serial || last->bytes!=p->retiring ||
        !p->retiring || p->retiring!=p->bytesLive ||
        p->accounted!=submissions || p->completed!=fences) return NO;
    p->finalUnref=YES;
    ++p->closes;
    return YES;
}

static NSString *physicalAdapter(NSString *host, unsigned epochs) {
    if (!epochs || count(host,@"[mvk-info] GPU device:")!=epochs) return nil;
    NSRegularExpression *adapter=pattern(@"(?m)^\\[mvk-info\\] GPU device:\n\tmodel: (Apple [A-Za-z0-9][A-Za-z0-9 -]{0,62})\n"
                                        @"\ttype: Integrated\n\tvendorID: 0x106[bB]\n\tdeviceID: 0x([0-9A-Fa-f]{1,8})\n");
    NSTextCheckingResult *match=[adapter firstMatchInString:host options:0 range:NSMakeRange(0,host.length)];
    if (!match || count(host,[host substringWithRange:match.range])!=epochs ||
        !strtoul([host substringWithRange:[match rangeAtIndex:2]].UTF8String,NULL,16)) return nil;
    NSString *model=[host substringWithRange:[match rangeAtIndex:1]];
    NSString *name=[NSRegularExpression escapedPatternForString:model];
    NSRegularExpression *open=pattern([NSString stringWithFormat:@"^\\[mvk-info\\] Created VkDevice to run on GPU %@ with the following ([1-9][0-9]{0,3}) Vulkan extensions enabled:$",name]);
    NSRegularExpression *close=pattern([NSString stringWithFormat:@"^\\[mvk-info\\] Destroyed VkDevice on GPU %@ with ([1-9][0-9]{0,3}) Vulkan extensions enabled\\.$",name]);
    NSCountedSet *live=[NSCountedSet set];
    NSUInteger devices=0;
    for (NSString *line in [host componentsSeparatedByString:@"\n"]) {
        BOOL created=[line containsString:@"Created VkDevice"];
        if (!created && ![line containsString:@"Destroyed VkDevice"]) continue;
        NSTextCheckingResult *hit=[(created?open:close) firstMatchInString:line options:0 range:NSMakeRange(0,line.length)];
        if (!hit) return nil;
        NSString *extensions=[line substringWithRange:[hit rangeAtIndex:1]];
        if (created) {
            [live addObject:extensions];
            ++devices;
        } else {
            if (![live countForObject:extensions]) return nil;
            [live removeObject:extensions];
        }
    }
    return devices && !live.count ? model : nil;
}

#include <CommonCrypto/CommonDigest.h>
#include <zlib.h>

// Only complete journal rows. The serial port may split writes arbitrarily,
// but a newline is never dropped in order to repair damaged evidence.
static NSData *unpackLog(NSString *serial, NSMutableDictionary *r) {
    if ([serial containsString:@"CW_WLOG_FAILED"] ||
        count(serial,@"CW_WLOG_BEGIN ")!=1 || count(serial,@"CW_WLOG_END ")!=1) return nil;
    NSString *plainLog=plain(serial);
    NSArray *begin=playFields(plainLog,@"CW_WLOG_BEGIN ",@"CW_WLOG_BEGIN ([1-9][0-9]{0,6}) ([a-f0-9]{64}) gzip");
    if (!begin || (uint64_t)[begin[0] longLongValue]>4*MIB) return nil;
    NSString *expected=begin[1];
    NSMutableData *packed=[NSMutableData data];
    NSUInteger chunks=0,phase=0,lastWidth=384;
    for (NSString *s in [plainLog componentsSeparatedByString:@"\n"]) @autoreleasepool {
        if (![s containsString:@"CW_WLOG_"]) continue;
        if ([s hasPrefix:@"CW_WLOG_BEGIN "] && !phase) { phase=1; continue; }
        if (phase!=1) return nil;
        if ([s isEqual:[@"CW_WLOG_END " stringByAppendingString:expected]]) { phase=2; continue; }
        NSArray *fields=words(s);
        if (fields.count!=3 || ![fields[0] isEqual:@"CW_WLOG_DATA"] ||
            ![fields[1] isEqual:@(++chunks).stringValue] || chunks>15000 || lastWidth!=384) return nil;
        NSString *block=fields[2];
        lastWidth=block.length;
        if (!lastWidth || lastWidth>384 || lastWidth%4) return nil;
        NSData *part=[[NSData alloc] initWithBase64EncodedString:block options:0];
        if (!part || ![[part base64EncodedStringWithOptions:0] isEqual:block]) return nil;
        if ([block hasSuffix:@"="]) lastWidth=0;
        [packed appendData:part];
    }
    if (phase!=2 || !chunks || count(serial,@"CW_WLOG_")!=chunks+2) return nil;
    NSUInteger bytes=[begin[0] integerValue];
    NSMutableData *data=[NSMutableData dataWithLength:bytes];
    z_stream z={0};
    z.next_in=packed.mutableBytes;
    z.avail_in=(uInt)packed.length;
    z.next_out=data.mutableBytes;
    z.avail_out=(uInt)bytes;
    if (inflateInit2(&z,15+16)!=Z_OK) return nil;
    int rc=inflate(&z,Z_FINISH);
    int done=inflateEnd(&z);
    if (rc!=Z_STREAM_END || done!=Z_OK || z.total_out!=bytes || z.total_in!=packed.length) return nil;
    unsigned char sha[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256(data.bytes,(CC_LONG)data.length,sha);
    NSMutableString *actual=[NSMutableString string];
    for (NSUInteger i=0;i<sizeof sha;i++) [actual appendFormat:@"%02x",sha[i]];
    if (![actual isEqual:expected]) return nil;
    r[@"window_log_sha256"]=actual;
    r[@"window_log_bytes"]=@(bytes);
    r[@"window_log_chunks"]=@(chunks);
    return data;
}

NSDictionary *CWEvidence(NSString *host, NSString *serial, NSArray<NSString *> *hashNames) {
    NSMutableDictionary *r = [NSMutableDictionary dictionary];
    BOOL observed = guest(r, serial, host, hashNames);
    BOOL windowOwned = count(serial,@"CW_WINDOW_LIFETIME mode=application")==1;
    r[@"window_owned"]=CW_BOOL(windowOwned);
    NSDictionary *audio=record(host,@"CW_PCM_V4",
        @"streams packets accepted completed busy rejected lost unavailable io");
    if (audio && ![serial containsString:@"CW_PCM_V4 "]) r[@"playback"]=audio;
    observed = observed && windowOwned;
    NSRegularExpression *bad = pattern(@"(?i)CW_GAME_|CW_VQ_|CW_MOUSE_CONFIG|cwprobe\\.cfg|G2_GAME_PRIME|CW_TURN |timedemo|UDPv?[46]? Initialized|lavapipe|llvmpipe|swiftshader|VK_ERROR_|kernel panic|segmentation fault|out of memory|failed to fill whole buffer|pointer capture unavailable|could not release pointer|guest declined input");
    NSString *unsupported=@"[mvk-warn] VK_ERROR_FEATURE_NOT_PRESENT: Metal does not support disabling primitive restart.";
    __block NSUInteger warnings=0;
    __block BOOL hostError=NO;
    [bad enumerateMatchesInString:host options:0 range:NSMakeRange(0,host.length)
                      usingBlock:^(NSTextCheckingResult *m, NSMatchingFlags flags, BOOL *stop) {
        (void)flags;
        NSRange line=[host lineRangeForRange:m.range];
        if (line.length==unsupported.length+1 && [host characterAtIndex:NSMaxRange(line)-1]=='\n' &&
            [host compare:unsupported options:NSLiteralSearch range:NSMakeRange(line.location,unsupported.length)]==NSOrderedSame) {
            ++warnings;
        } else {
            hostError=YES;
            *stop=YES;
        }
    }];
    r[@"primitive_restart_warnings"]=@(warnings);
    BOOL diagnostic = hostError ||
                      [bad firstMatchInString:serial options:0 range:NSMakeRange(0, serial.length)];
    __block Epoch epoch={0};
    NSMutableDictionary *pending=[NSMutableDictionary dictionary];
    NSMutableSet *seen = [NSMutableSet set];
    NSMutableDictionary *live = [NSMutableDictionary dictionary];
    NSArray *app = words(@"g2_app_accepted g2_app_presented g2_app_exit g2_app_released");
    NSSet *errors = [NSSet setWithArray:words(@"g2_guest_error g2_deadline g2_forced_stop g2_stop_callbacks_unsettled g2_present_window g2_venus_submit_failure g2_venus_cleanup_debt g2_venus_map_rejected g2_venus_queue_failed g2_venus_actual_live_reset g2_venus_driver_rejected g2_host_rejected g2_start_error")];
    __block BOOL ok = YES, staging = NO, quiet = NO, drained = NO, shown = NO, lifecycle = YES;
    __block BOOL frameReport = NO;
    __block int vm = 0, driver = 0, stopped = 0, totals = 0, closes = 0;
    __block NSUInteger pos = 0, index = 0, stopAt = 0, totalAt = 0;
    __block uint64_t spans = 0, folded = 0, replies = 0, submissions = 0, fences = 0, peak = 0;
    BOOL parsed = events(host, ^(NSDictionary *e) {
        NSString *name = e[@"event"];
        ++index;
        // Only expose a fixed host classification. This is still a failed
        // receipt, even when the guest subsequently powers down normally.
        if (!r[@"graphics_failure"]) {
            if ([name isEqual:@"g2_venus_submit_failure"]) {
                r[@"graphics_failure"] = number(e[@"status"]) == ETIMEDOUT ? @"timeout" : @"submission";
            } else if ([name isEqual:@"g2_venus_reply"] && number(e[@"command"]) == 0x10c &&
                       number(e[@"request_bytes"]) == 56 && number(e[@"blob_size"]) != UINT64_MAX &&
                       number(e[@"code"]) >= 0x1200 && number(e[@"code"]) <= 0x1205) {
                // Teardown after a failed allocation can itself time out.
                r[@"graphics_failure"] = @"allocation";
            }
        }
        if (!ok || totals || (stopped && ![name isEqual:@"g2_venus_summary"])) {
            if ([name isEqual:@"g2_guest_stopped"]) ++stopped;
            if ([name isEqual:@"g2_vm_started"] || [errors containsObject:name]) lifecycle=NO;
            ok=NO;
            return;
        }
        if (index == 1 && ![name isEqual:@"g2_vm_started"]) ok = NO;
        if ([errors containsObject:name]) lifecycle = NO;
        if ([name isEqual:@"g2_vm_started"]) {
            ++vm;
            if (number(e[@"cpus"]) != 4 || number(e[@"ram_bytes"]) != 4096*MIB ||
                number(e[@"networks"]) != 0) ok = NO;
        } else if ([name isEqual:@"g2_venus_driver_ok"]) {
            ++driver;
            if (number(e[@"device_id"]) != 16 || number(e[@"capset_id"]) != 4 ||
                number(e[@"blob_alignment"]) != 16384 || number(e[@"region_bytes"]) != CW_VENUS_APERTURE_BYTES) ok = NO;
        } else if ([name isEqual:@"g2_venus_span"]) {
            if (driver!=1 || stopped || totals || !actionSpan(&epoch,e,&submissions,&fences)) ok=NO;
            else {
                // events() caps the input at 150000 records of <=1024 submits.
                ++spans;
                folded+=number(e[@"count"]);
                replies+=number(e[@"count"]);
                quiet=NO;
            }
        } else if ([name isEqual:@"g2_venus_reply"]) {
            if (driver!=1) ok=NO;
            ++replies;
            BOOL valid=replyValid(e,&submissions,&fences,&staging);
            if (!valid || stopped || totals || !actionReply(&epoch,e,submissions,fences)) ok=NO;
            quiet=epoch.closes && epoch.closes==epoch.opens && !epoch.finalUnref;
        } else if ([name hasPrefix:@"g2_venus_map_"] || [name hasPrefix:@"g2_venus_unmap_"]) {
            BOOL begin=[name hasSuffix:@"_begin"];
            if (!([name isEqual:@"g2_venus_map_begin"] || [name isEqual:@"g2_venus_unmap_begin"] ||
                  [name isEqual:@"g2_venus_map_callback"] || [name isEqual:@"g2_venus_unmap_callback"])) ok=NO;
            if (stopped || totals || (!begin && ![name hasSuffix:@"_callback"]) ||
                !actionMap(&epoch,e,[name hasPrefix:@"g2_venus_map_"],begin,pending,seen,live)) ok=NO;
        } else if ([name isEqual:@"g2_venus_slot_bound"]) {
            uint64_t id64=number(e[@"resource"]);
            if (!CW_GAME_SLOT || epoch.displayBound || !epoch.displayOwner || epoch.attachDue ||
                pos!=1 || epoch.begins!=1 || epoch.active!=1 ||
                epoch.resources!=1 || epoch.bytesLive!=CW_VENUS_FRAME_BYTES ||
                epoch.maps!=1 || live.count!=1 || epoch.pending || pending[@"begin"] ||
                e.count!=4 || !id64 || id64!=epoch.displayResource || number(e[@"type"])!=3 ||
                number(e[@"bytes"])!=CW_VENUS_FRAME_BYTES) ok=NO;
            epoch.displayBound=YES;
        } else if ([name isEqual:@"g2_shared_frames"]) {
            uint64_t n=number(e[@"frames"]), b=number(e[@"bytes"]);
            if (!epoch.displayBound || frameReport || pos!=1 || e.count!=3 ||
                n>UINT64_MAX/CW_VENUS_FRAME_BYTES || b>n*(CW_VENUS_FRAME_BYTES-16) ||
                b<n*16384) ok=NO;
            else {
                r[@"shared_frames"]=@(n);
                r[@"shared_frame_bytes"]=@(b);
            }
            frameReport=YES;
        } else if ([name hasPrefix:@"g2_app_"]) {
            if (pos >= app.count || ![app[pos] isEqual:name] || stopped) ok = NO;
            ++pos;
            if ([name isEqual:@"g2_app_accepted"]) {
                if (number(e[@"ports"]) != 4 || number(e[@"presentation"]) != 1 || e[@"marker"]) ok = NO;
            } else if ([name isEqual:@"g2_app_exit"]) {
                if (number(e[@"status"]) != 0) ok = NO;
                else r[@"viewer_exit"] = @0;
            } else if ([name isEqual:@"g2_app_presented"]) {
                NSMutableDictionary *p = [e mutableCopy];
                [p removeObjectForKey:@"event"];
                if (!counters(p) || !zeros(p,@"receipt_pending receipt_overflow") ||
                    (number(p[@"rx_to_presented_samples"])!=MIN(number(p[@"unique_presented"]),65536ULL)) ||
                    !boolean(p[@"rx_to_presented_truncated"],number(p[@"unique_presented"])>65536)) {
                    ok=NO;
                    return;
                }
                r[@"presentation"]=p;
                shown=number(p[@"unique_presented"])>0 && number(p[@"presented_nonzero"])>0;
            }
        } else if ([name isEqual:@"g2_venus_renderer_quiescent"]) {
            ++closes;
            quiet=NO;
            if (live.count || pending.count || stopped || !actionClose(&epoch,e,submissions,fences)) ok=NO;
        } else if ([name isEqual:@"g2_guest_stopped"]) {
            ++stopped;
            stopAt = index;
        } else if ([name isEqual:@"g2_venus_summary"]) {
            ++totals;
            totalAt = index;
            drained = quiet && actionClosed(e, NO,epoch.closes) &&
                !epoch.resources && !epoch.pending && !epoch.finalUnref && !epoch.active &&
                !epoch.bytesLive && !epoch.retiring && !epoch.retiringID && !epoch.callbackSerial &&
                !epoch.waiting && !epoch.attachDue &&
                epoch.maps==seen.count && epoch.maps==epoch.mapReplies && epoch.maps==epoch.unmaps;
            peak = number(e[@"peak_blob_bytes"]);
            if (!peak || peak!=epoch.peakBytes || peak > CW_VENUS_GAME_BYTES || number(e[@"replies"]) != replies ||
                number(e[@"submissions"]) != submissions || number(e[@"gpu_context_fences"]) != fences) ok = NO;
        }
    });
    BOOL off = parsed && lifecycle && vm == 1 && stopped == 1;
    drained = ok && off && drained && closes == (int)epoch.closes && totals == 1 && totalAt == index &&
              stopAt + 1 == totalAt && !live.count && seen.count;
    drained = drained && epoch.frameContexts==CW_GAME_SLOT && epoch.displayBound==CW_GAME_SLOT &&
              frameReport==CW_GAME_SLOT;
    // A mapping-only context does not initialize the Vulkan adapter.
    NSString *adapter=drained && loaded(host) ? physicalAdapter(host,epoch.begins-epoch.frameContexts) : nil;
    BOOL gpu=adapter && driver==1 && epoch.games && fences>epoch.setupFences && submissions>=fences &&
        epoch.peakDevice && epoch.peakDevice<=peak && !diagnostic;
    if (gpu) r[@"cw_app_gpu_model"]=adapter;
    r[@"renderer_epochs"]=@(epoch.closes);
    r[@"contexts_created"]=@(epoch.begins);
    r[@"contexts_destroyed"]=@(epoch.ends);
    r[@"probe_contexts"]=@(epoch.probes);
    r[@"game_contexts"]=@(epoch.games);
    if (CW_GAME_SLOT) r[@"frame_contexts"]=@(epoch.frameContexts);
    r[@"peak_contexts"]=@(epoch.concurrent);
    r[@"mapped_device_peak_bytes"]=@(epoch.peakDevice);
    r[@"legacy_staging_32m"]=CW_BOOL(staging);
    r[@"renderer_submissions"]=@(submissions);
    r[@"submit_spans"]=@(spans);
    r[@"folded_submissions"]=@(folded);
    r[@"setup_fences"]=@(epoch.setupFences);
    r[@"post_unmap_fences"]=@(epoch.finalSyncs);
    r[@"guest_off"] = CW_BOOL(off);
    r[@"renderer_drained"] = CW_BOOL(drained);
    r[@"gpu_fences"] = @(fences);
    r[@"peak_blob_bytes"] = @(peak);
    r[@"matched_maps"] = @(seen.count);
    r[@"native_game"] = @NO;
    BOOL viewer=ok && off && pos==app.count && r[@"presentation"] && number(r[@"viewer_exit"])==0;
    BOOL seenApp=boolean(r[@"cw_app_seen"],YES);
    BOOL accelerated=seenApp && gpu && boolean(r[@"swapchain_verified"], YES);
    BOOL presented=seenApp && viewer && shown;
    r[@"cw_app_gpu"]=CW_BOOL(accelerated);
    r[@"cw_app_presented"]=CW_BOOL(presented);
    r[@"viewer_released"]=CW_BOOL(viewer);
    r[@"presentation_valid"]=CW_BOOL(presented);
    r[@"launch_confirmed"]=CW_BOOL(seenApp);
    r[@"qa_input_valid"]=NSNull.null;
    // Missing Core Animation timestamps are not an application or GPU error.
    // The viewer still has to report balanced counters and exit normally.
    r[@"evidence_valid"]=CW_BOOL(observed && accelerated && viewer && number(r[@"guest_status"])==0);
    return r;
}
