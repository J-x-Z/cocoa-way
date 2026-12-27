#pragma once
#define _DARWIN_C_SOURCE
#include <acommit.h>
#include <adelta.h>
#include <asurface.h>
#include <atransport.h>

#include <inttypes.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(expr) do { if (!(expr)) { \
    fprintf(stderr, "%s:%d: %s failed\n", __FILE__, __LINE__, #expr); exit(1); \
} } while (0)
#define OK(expr) do { int rc_ = (expr); if (rc_) { \
    fprintf(stderr, "%s:%d: %s returned %d\n", __FILE__, __LINE__, #expr, rc_); exit(1); \
} } while (0)

enum { NATIVE, SDK, SIDES, WARM = 16, TRIALS = 200, CASES = 4 };
typedef struct {
    uint32_t size;
    uint8_t data[ASC_MAX_BYTES];
} Sample;

typedef void (*Step)(void *, unsigned);
typedef void (*Trial)(void *, unsigned, unsigned);
// prepare and verify run once per pair, outside the timed region.
void compare(const char *name, const char *scope, unsigned ops, void *ctx,
             Step prepare, Trial trial, Step verify);
void receiver(const Sample samples[CASES], bool opt_in);
void delta(bool opt_in);
