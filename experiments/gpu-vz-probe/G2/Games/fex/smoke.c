#define _GNU_SOURCE
#include <dlfcn.h>
#include <gnu/libc-version.h>
#include <stdio.h>
#include <string.h>
#include <sys/auxv.h>

#if !defined(__x86_64__) || !defined(__LP64__)
#error "This probe must be a Linux x86-64 LP64 binary"
#endif

int main(int argc, char **argv) {
    const char *version = gnu_get_libc_version();
    unsigned long pages = getauxval(AT_PAGESZ);
    if (argc != 2 || strcmp(argv[1], "cw-guest-42")) {
        fputs("CW_FEX_FAIL argv\n", stderr);
        return 11;
    }
    if (strcmp(version, "2.43") || pages != 4096 || !getauxval(AT_BASE)) {
        fprintf(stderr, "CW_FEX_FAIL glibc=%s page=%lu at_base=%lu\n", version, pages, getauxval(AT_BASE));
        return 12;
    }
    void *lib = dlopen("libm.so.6", RTLD_NOW | RTLD_LOCAL);
    if (!lib) {
        fprintf(stderr, "CW_FEX_FAIL dlopen: %s\n", dlerror());
        return 13;
    }
    double (*fn)(double) = (double (*)(double))dlsym(lib, "sqrt");
    if (!fn) {
        fprintf(stderr, "CW_FEX_FAIL dlsym: %s\n", dlerror());
        return 14;
    }
    Dl_info c = {0}, m = {0};
    if (!dladdr((void *)gnu_get_libc_version, &c) || !dladdr((void *)fn, &m) ||
        !strstr(c.dli_fname, "libc.so.6") || !strstr(m.dli_fname, "libm.so.6") ||
        fn(1764.0) != 42.0) {
        fputs("CW_FEX_FAIL loaded-object or math check\n", stderr);
        return 15;
    }
    printf("CW_FEX_MAP libc=%s libm=%s\n", c.dli_fname, m.dli_fname);
    if (dlclose(lib)) return 16;
    puts("CW_FEX_PASS arch=x86_64 glibc=2.43 page=4096 dynamic=1 sqrt=42");
    return 0;
}
