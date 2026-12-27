/* CRT-free x64 Windows console probe. Only KERNEL32 imports. */
#if !defined(_WIN64) || !defined(__x86_64__)
#error Windows AMD64 required
#endif
typedef unsigned int U32;
typedef unsigned short U16;
typedef void *H;
typedef struct {
    U16 arch, reserved;
    U32 page;
    H lo, hi;
    unsigned long long mask;
    U32 cpus, processor, granularity;
    U16 level, revision;
} SysInfo;
typedef struct {
    U32 size, major, minor, build, platform;
    U16 service_pack[128];
} Version;
_Static_assert(sizeof(SysInfo)==48 && sizeof(Version)==276, "Win64 ABI");
#define API __declspec(dllimport)
API H GetModuleHandleA(const char *);
API H GetProcAddress(H, const char *);
API H GetStdHandle(U32);
API void GetSystemInfo(SysInfo *);
API void GetNativeSystemInfo(SysInfo *);
API int IsWow64Process(H, int *);
API H GetCurrentProcess(void);
API U32 GetCurrentProcessId(void);
API U32 GetEnvironmentVariableA(const char *, char *, U32);
API U32 GetWindowsDirectoryA(char *, U32);
API int WriteFile(H,const void *,U32,U32 *,H);
API __declspec(noreturn) void ExitProcess(U32);

static char row[1024], nonce[80], win[260];
static U32 used;
static Version os;
static SysInfo si, native;
static void add(const char *s) {
    while (*s && used < sizeof(row)-1) row[used++] = *s++;
}
static void number(U32 v) {
    if (v >= 10) number(v/10);
    row[used++] = '0' + v%10;
}
static __declspec(noreturn) void finish(U32 code) {
    U32 n = 0;
    if (code) { add(" CW_PE_API_FAIL="); number(code); }
    add("\n");
    if (!WriteFile(GetStdHandle((U32)-11),row,used,&n,0) || n!=used) ExitProcess(91);
    ExitProcess(code);
}

void mainCRTStartup(void) {
    U32 len = GetEnvironmentVariableA("CW_PE_NONCE",nonce,sizeof(nonce));
    if (!len || len >= sizeof(nonce)) finish(11);
    H ntdll = GetModuleHandleA("ntdll.dll");
    if (!ntdll) finish(12);
    int (*version)(Version *) = (void *)GetProcAddress(ntdll,"RtlGetVersion");
    const char *(*wine)(void) = (void *)GetProcAddress(ntdll,"wine_get_version");
    os.size = sizeof(os);
    if (!version || version(&os) || !wine) finish(13);
    GetSystemInfo(&si);
    GetNativeSystemInfo(&native);
    int wow = -1;
    if (!IsWow64Process(GetCurrentProcess(), &wow)) finish(14);
    len = GetWindowsDirectoryA(win, sizeof(win));
    if (!len || len >= sizeof(win)) finish(15);
    add("CW_PE_INFO nonce="); add(nonce);
    add(" wine="); add(wine());
    add(" windows="); number(os.major); add("."); number(os.minor); add("."); number(os.build);
    add(" nt="); number(os.platform);
    add(" arch="); number(si.arch); add(" native="); number(native.arch);
    add(" wow64="); number(wow); add(" page="); number(si.page);
    add(" cpus="); number(si.cpus); add(" granularity="); number(si.granularity);
    add(" pid="); number(GetCurrentProcessId()); add(" windir="); add(win);
    if (si.arch != 9 || native.arch != 9 || wow || si.page!=4096 || !si.cpus ||
        !os.major || !os.build || os.platform!=2 || !GetCurrentProcessId()) finish(16);
    finish(0);
}
