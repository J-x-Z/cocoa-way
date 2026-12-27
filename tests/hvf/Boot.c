// Tiny AArch64 UEFI application for the virt board only. Its PL011 is at
// 0x09000000. Not general-purpose boot media or a Windows driver.
#include <stddef.h>
#include <stdint.h>

typedef struct { uint8_t data[16]; } guid;
typedef struct { guid id; void *table; } config;
typedef struct {
    uint64_t header[3];
    void *time[4];
    void *set_virtual_address_map, *convert_pointer;
    uint64_t (*get)(const uint16_t *, const guid *, uint32_t *, uint64_t *, void *);
    void *next;
    uint64_t (*set)(const uint16_t *, const guid *, uint32_t, uint64_t, const void *);
    void *next_high_monotonic_count;
    void (*reset)(uint32_t, uint64_t, uint64_t, void *);
} runtime_services;
typedef struct {
    uint64_t header[3];
    void *before_stall[28];
    uint64_t (*stall)(uint64_t);
    void *after_stall[8];
    uint64_t (*locate)(const guid *, void *, void **);
} boot_services;
typedef struct {
    uint64_t header[3];
    void *vendor;
    uint32_t revision;
    void *consoles[6];
    runtime_services *runtime;
    boot_services *boot;
    uint64_t count;
    config *tables;
} system_table;
typedef struct {
    uint32_t version, width, height, format, masks[4], pitch;
} mode_info;
typedef struct {
    uint32_t count, current;
    mode_info *info;
    uint64_t size, base, length;
} display_mode;
typedef struct { void *functions[3]; display_mode *mode; } graphics;
_Static_assert(offsetof(system_table, runtime) == 88, "EFI 64-bit ABI");
_Static_assert(offsetof(runtime_services, get) == 72 && offsetof(runtime_services, set) == 88, "NVRAM");
_Static_assert(offsetof(runtime_services, reset) == 104, "reset offset");
_Static_assert(offsetof(boot_services, locate) == 320, "locate offset");
_Static_assert(offsetof(boot_services, stall) == 248, "stall offset");
_Static_assert(offsetof(system_table, consoles[1]) == 48, "ConIn offset");

static void serial(const char *s) {
    volatile uint32_t *uart = (volatile uint32_t *)0x09000000;
    while (*s) *uart = (uint8_t)*s++;
}

static void digits(uint32_t n) {
    char str[12], *end = str + 11;
    *end = '\0';
    do { *--end = '0' + (n % 10); n /= 10; } while (n);
    serial(end);
}

static const guid gop = {{0xde,0xa9,0x42,0x90,0xdc,0x23,0x38,0x4a,0x96,0xfb,0x7a,0xde,0xd0,0x80,0x51,0x6a}};
static const guid acpi2 = {{0x71,0xe8,0x68,0x88,0xf1,0xe4,0xd3,0x11,0xbc,0x22,0x00,0x80,0xc7,0x3c,0x88,0x81}};
static const guid tcg = {{0x6c,0x76,0x7f,0x60,0x55,0x74,0xbe,0x42,0x93,0x0b,0xe4,0xd7,0x6d,0xb2,0x72,0x0f}};
static const guid globals = {{0x61,0xdf,0xe4,0x8b,0xca,0x93,0xd2,0x11,0xaa,0x0d,0x00,0xe0,0x98,0x03,0x2b,0x8c}};

typedef struct {
    uint8_t size, version[2], protocol[2];
    uint32_t hashes, logs;
    uint8_t present;
    uint16_t max_command, max_response;
    uint32_t manufacturer, banks, active;
} capability;
typedef struct { uint64_t (*cap)(void *, capability *); } tcg2;
_Static_assert(offsetof(capability, present) == 16 && sizeof(capability) == 36, "TCG2 capability");

static uint32_t flag(runtime_services *rt, const uint16_t *name) {
    uint8_t value = 0;
    uint64_t bytes = 1;
    uint64_t result = rt->get(name, &globals, NULL, &bytes, &value);
    if (result || bytes != 1 || value > 1)
        serial("unknown");
    else digits(value);
    return (uint32_t)result;
}

static void platform_info(system_table *st) {
    void *ptr = NULL;
    capability cap = {.size = sizeof(cap)};
    int found = !st->boot->locate(&tcg, NULL, &ptr) && ptr &&
                !((tcg2 *)ptr)->cap(ptr, &cap) && cap.size >= sizeof(cap) &&
                cap.present && cap.max_command && cap.max_response;
    serial("\r\nCW_PLATFORM TCG2="); digits(found);
    serial(" BANKS="); digits(found ? cap.banks : 0);
    serial(" ACTIVE="); digits(found ? cap.active : 0);
    serial(" SECURE="); uint32_t secure = flag(st->runtime, u"SecureBoot");
    serial(" SETUP="); uint32_t setup = flag(st->runtime, u"SetupMode");
#ifdef CW_DISPOSABLE_VARS
    // A test-owned variable, only compiled into the disposable board probe.
    static const guid cw = {{0x42,0x9c,0x57,0x36,0x04,0xdc,0xab,0x4d,0x8a,0xd3,0xd5,0xed,0x1c,0xce,0xb5,0x17}};
    uint32_t previous = 0, marker = 0x43573131;
    uint64_t size = sizeof(previous);
    uint64_t status = st->runtime->get(u"CWBootProof", &cw, NULL, &size, &previous);
    serial(" VAR=");
    uint64_t write_status = 0;
    if (status == 0x800000000000000eULL) {
        write_status = st->runtime->set(u"CWBootProof", &cw, 7, sizeof(marker), &marker);
        serial(write_status ? "failed" : "written");
    }
    else if (!status && size == sizeof(previous) && previous == marker) serial("restored");
    else serial("failed");
    serial("\r\nCW_NVRAM READ="); digits((uint32_t)status);
    serial(" WRITE="); digits((uint32_t)write_status);
#endif
    serial("\r\nCW_FLAGS SECURE="); digits(secure);
    serial(" SETUP="); digits(setup);
    serial("\r\n");
}

#ifdef CW_CONSOLE_TEST
#include "Console.h"
#endif

uint64_t efi_main(void *image, system_table *st) {
    if (!image || !st || st->header[0] != 0x5453595320494249ULL ||
        !st->boot || !st->runtime || st->count > 1024) return 1;
    unsigned acpi = 0;
    for (uint64_t i = 0; i < st->count; ++i) {
        size_t j = 0;
        while (j < 16 && st->tables[i].id.data[j] == acpi2.data[j]) ++j;
        if (j == 16 && st->tables[i].table) acpi = 1;
    }
    serial("\r\nCW_EFI_V1 ARCH=ARM64 ACPI2=");
    digits(acpi);
    serial(" GOP=");
    void *ptr = NULL;
    if (!st->boot->locate(&gop, NULL, &ptr) && ptr &&
        ((graphics *)ptr)->mode && ((graphics *)ptr)->mode->info) {
        mode_info *mode = ((graphics *)ptr)->mode->info;
        digits(mode->width); serial("x"); digits(mode->height);
    } else serial("none");
    serial(" RESET=shutdown\r\n");
    platform_info(st);
#ifdef CW_CONSOLE_TEST
    if (ptr && console_test(st, ptr)) serial("CW_CONSOLE PASS\r\n");
    else serial("CW_CONSOLE FAIL\r\n");
#endif
    st->runtime->reset(2, 0, 0, NULL);
    return 1;
}
