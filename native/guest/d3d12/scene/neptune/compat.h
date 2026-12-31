/* Local Win64 equivalents of the small Mesa util subset used by Neptune.
 * Use its existing no-futex fallback, not a synthetic completion. */
#pragma once
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>
#define UTIL_FUTEX_SUPPORTED 0
#ifndef ARRAY_SIZE
#define ARRAY_SIZE(a) (sizeof(a)/sizeof((a)[0]))
#endif
#ifndef BITFIELD_BIT
#define BITFIELD_BIT(i) (1u << (i))
#endif
#ifndef BITFIELD64_BIT
#define BITFIELD64_BIT(i) (1ull << (i))
#endif
struct debug_control { const char *name; uint64_t value; };
static inline const char *os_get_option(const char *key) { return getenv(key); }
static inline uint64_t parse_debug_string(const char *s, const struct debug_control *flags)
{
    uint64_t answer = 0;
    while (s && *s) {
        s += strspn(s, ",; \t");
        size_t n = strcspn(s, ",; \t");
        for (const struct debug_control *f = flags; f->name; ++f)
            if (strlen(f->name) == n && !memcmp(f->name, s, n)) answer |= f->value;
        s += n;
    }
    return answer;
}
static inline int64_t os_time_get_nano(void)
{
    LARGE_INTEGER t, hz;
    if (!QueryPerformanceFrequency(&hz) || !QueryPerformanceCounter(&t)) return 0;
    return (t.QuadPart / hz.QuadPart) * 1000000000LL +
           (t.QuadPart % hz.QuadPart) * 1000000000LL / hz.QuadPart;
}
