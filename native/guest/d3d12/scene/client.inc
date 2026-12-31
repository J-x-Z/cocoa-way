#include "../neptune_abi.h"

static int io_error;
__attribute__((format(printf, 1, 2)))
void report(const char *fmt, ...) {
    va_list args;
    va_start(args, fmt);
    if (__stdio_common_vfprintf(0, stdout, fmt, NULL, args) < 0 || fflush(stdout))
        io_error = 1;
    va_end(args);
}

static const char *stage = "start";
static void begin(const char *name) {
    stage = name;
    report("stage=%s\n", name);
}

static int failure(int code, HRESULT hr) {
    report("error=%s hr=0x%08lx code=%d\n", stage, (unsigned long)hr, code);
    return code;
}

static int win_error(int code) {
    DWORD err = GetLastError();
    report("error=%s win32=%lu code=%d\n", stage, err, code);
    return code;
}

#include "../neptune_bootstrap.inc"
