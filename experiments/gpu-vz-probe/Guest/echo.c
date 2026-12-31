#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/stat.h>
#include <sys/utsname.h>
#include <time.h>
#include <unistd.h>

/* A lab-only, RAM-only userspace PCI driver. This is not virtio_gpu or G1. */
#define LAB_PCI_ID (0x1040 + 63)
#define QSIZE 8
struct descriptor { uint64_t address; uint32_t length; uint16_t flags, next; };
struct request {
    uint32_t magic; uint16_t version, opcode;
    uint32_t sequence, payload_length; uint64_t address;
    uint32_t memory_length, reserved;
};
_Static_assert(sizeof(struct request) == 32, "wire header size");
static char device_path[512];
static volatile uint8_t *common, *isr, *notify, *shared;
static size_t shared_size;
static uint32_t notify_multiplier;
static uint32_t notify_length;
static uint16_t notify_offset, available_index, consumed_index;
static struct descriptor *descriptors;
static volatile uint16_t *available;
static volatile uint8_t *used;
static uint8_t *outgoing, *incoming, *guest_ram;
static int interrupts_seen;
static uint32_t sequence;
#ifdef G0_UIO_IRQ
static int irq_fd = -1, pci_fd = -1;
static uint32_t irq_receipts;
static void fail(const char *reason);
static void enable_irq(void) {
    uint16_t command;
    if (pread(pci_fd, &command, sizeof(command), 4) != sizeof(command)) fail("read INTx command");
    command &= (uint16_t)~0x400;
    if (pwrite(pci_fd, &command, sizeof(command), 4) != sizeof(command)) fail("enable INTx");
}
#endif

static uint64_t ns(void) {
    struct timespec time; clock_gettime(CLOCK_MONOTONIC, &time);
    return (uint64_t)time.tv_sec * 1000000000 + time.tv_nsec;
}
static void barrier(void) { __atomic_thread_fence(__ATOMIC_SEQ_CST); }
static void wait_ms(int ms) { struct timespec t = {ms / 1000, (ms % 1000) * 1000000}; nanosleep(&t, NULL); }
static void poweroff(void) {
    fflush(stdout);
#ifdef G0_AGENT_CHILD
    _exit(0);
#else
    reboot(RB_POWER_OFF); for (;;) pause();
#endif
}
static void fail(const char *reason) {
    printf("G0_GUEST_FAIL reason=%s errno=%d detail=%s\n", reason, errno, strerror(errno));
#ifdef G0_AGENT_CHILD
    _exit(1);
#else
    poweroff();
#endif
}
static uint16_t r16(volatile uint8_t *p) { return *(volatile uint16_t *)p; }
static uint32_t r32(volatile uint8_t *p) { return *(volatile uint32_t *)p; }
static void w16(volatile uint8_t *p, uint16_t v) { *(volatile uint16_t *)p = v; barrier(); }
static void w32(volatile uint8_t *p, uint32_t v) { *(volatile uint32_t *)p = v; barrier(); }
static void w64(volatile uint8_t *p, uint64_t v) { w32(p, (uint32_t)v); w32(p + 4, v >> 32); }

static void write_file(const char *path, const char *data) {
    int fd = open(path, O_WRONLY);
    if (fd < 0 || write(fd, data, strlen(data)) != (ssize_t)strlen(data)) fail(path);
    close(fd);
}

static void *page(void) {
    void *pointer = NULL;
    if (posix_memalign(&pointer, 4096, 4096)) fail("allocate page");
    memset(pointer, 0, 4096);
    if (mlock(pointer, 4096)) fail("mlock");
    return pointer;
}

static uint64_t physical(const void *pointer) {
    uint64_t entry = 0;
    int fd = open("/proc/self/pagemap", O_RDONLY);
    off_t offset = ((uintptr_t)pointer / 4096) * 8;
    if (fd < 0 || pread(fd, &entry, 8, offset) != 8) fail("pagemap read");
    close(fd);
    uint64_t pfn = entry & ((1ULL << 55) - 1);
    if (!(entry & (1ULL << 63)) || !pfn) fail("pagemap PFN unavailable");
    return pfn * 4096 + ((uintptr_t)pointer & 4095);
}

static volatile uint8_t *bar_address(uint8_t bar, uint64_t offset, uint64_t length) {
    static volatile uint8_t *maps[6];
    static uint64_t sizes[6];
    if (bar >= 6 || !length) fail("invalid BAR");
    if (!maps[bar]) {
        char path[1024]; snprintf(path, sizeof(path), "%s/resource", device_path);
        FILE *file = fopen(path, "r");
        if (!file) fail("resource file");
        for (int i = 0; i <= bar; ++i) {
            unsigned long long start, end, flags;
            if (fscanf(file, "%llx %llx %llx", &start, &end, &flags) != 3) fail("resource parse");
            if (i == bar) sizes[bar] = end >= start && start ? end - start + 1 : 0;
        }
        fclose(file);
        if (!sizes[bar] || sizes[bar] > 1024 * 1024) fail("BAR size limit");
        snprintf(path, sizeof(path), "%s/resource%u", device_path, bar);
        int fd = open(path, O_RDWR | O_SYNC);
        if (fd < 0) fail("open BAR");
        void *mapped = mmap(NULL, sizes[bar], PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
        close(fd);
        if (mapped == MAP_FAILED) fail("mmap BAR");
        maps[bar] = mapped;
    }
    if (offset > sizes[bar] || length > sizes[bar] - offset) fail("capability bounds");
    return maps[bar] + offset;
}

static void discover(void) {
    DIR *directory = opendir("/sys/bus/pci/devices");
    if (!directory) fail("PCI sysfs");
    struct dirent *entry;
    uint8_t config[256]; int fd = -1;
    while ((entry = readdir(directory))) {
        if (entry->d_name[0] == '.') continue;
        char path[1024];
        snprintf(device_path, sizeof(device_path), "/sys/bus/pci/devices/%s", entry->d_name);
        snprintf(path, sizeof(path), "%s/config", device_path);
        fd = open(path, O_RDWR);
        if (fd < 0) continue;
        if (pread(fd, config, sizeof(config), 0) == sizeof(config) &&
            config[0] == 0xf4 && config[1] == 0x1a &&
            (config[2] | config[3] << 8) == LAB_PCI_ID) break;
        close(fd); fd = -1;
    }
    closedir(directory);
    if (fd < 0) fail("lab PCI identity missing");
    printf("G0_IDENTITY pci=1af4:%04x class=%02x subclass=%02x virtio_id=63 queues=1\n",
           LAB_PCI_ID, config[11], config[10]);
    if (config[11] != 0xff || config[10] != 0) fail("PCI class mismatch");
    char path[1024]; snprintf(path, sizeof(path), "%s/driver/unbind", device_path);
    if (access(path, F_OK) == 0) write_file(path, strrchr(device_path, '/') + 1);
    snprintf(path, sizeof(path), "%s/enable", device_path); write_file(path, "1");
    uint16_t command = (uint16_t)((config[4] | config[5] << 8 | 6) & ~0x400);
    if (pwrite(fd, &command, 2, 4) != 2) fail("PCI command");
#ifdef G0_UIO_IRQ
    snprintf(path, sizeof(path), "%s/driver_override", device_path);
    write_file(path, "uio_pci_generic");
    write_file("/sys/bus/pci/drivers/uio_pci_generic/bind", strrchr(device_path, '/') + 1);
    snprintf(path, sizeof(path), "%s/uio", device_path);
    DIR *uio = opendir(path);
    if (!uio) fail("UIO binding did not create IRQ device");
    while ((entry = readdir(uio))) {
        if (strncmp(entry->d_name, "uio", 3)) continue;
        snprintf(path, sizeof(path), "/dev/%s", entry->d_name);
        irq_fd = open(path, O_RDWR | O_NONBLOCK);
        if (irq_fd >= 0) break;
    }
    closedir(uio);
    if (irq_fd < 0) fail("open UIO interrupt device");
    pci_fd = dup(fd);
    if (pci_fd < 0) fail("retain PCI config for INTx");
    puts("G0_LAB63_UIO_BOUND kernel_IRQ_handler=uio_pci_generic");
#endif
    uint8_t position = config[0x34];
    unsigned visited = 0;
    while (position) {
        if (++visited > 48 || position < 0x40 || position > 0xe8) fail("PCI capability chain");
        uint8_t *cap = config + position;
        if (cap[0] == 9) {
            uint32_t offset, length;
            memcpy(&offset, cap + 8, 4); memcpy(&length, cap + 12, 4);
            if (cap[2] < 16 || cap[2] > sizeof(config) - position) fail("capability length");
            printf("G0_CAP type=%u bar=%u offset=%u length=%u id=%u\n", cap[3], cap[4], offset, length, cap[5]);
            switch (cap[3]) {
            case 1:
                if (length < 56) fail("common config length");
                common = bar_address(cap[4], offset, length); break;
            case 2:
                if (cap[2] < 20) fail("notify capability length");
                notify = bar_address(cap[4], offset, length);
                notify_length = length;
                memcpy(&notify_multiplier, cap + 16, 4); break;
            case 3: isr = bar_address(cap[4], offset, length); break;
            case 8: {
                uint32_t offset_hi, length_hi;
                if (cap[2] < 24) fail("shared capability length");
                memcpy(&offset_hi, cap + 16, 4); memcpy(&length_hi, cap + 20, 4);
                uint64_t full_length = (uint64_t)length_hi << 32 | length;
                if (cap[5] == 0) {
                    shared = bar_address(cap[4], (uint64_t)offset_hi << 32 | offset, full_length);
                    shared_size = full_length;
                }
                break;
            }
            default: break;
            }
        }
        position = cap[1];
    }
    close(fd);
    if (!common || !notify || !isr || !shared || shared_size != 65536) fail("missing capabilities");
}

static void negotiate(void) {
    * (common + 20) = 0; barrier();
    uint64_t deadline = ns() + 1000000000;
    while (*(common + 20)) { if (ns() > deadline) fail("reset timeout"); wait_ms(1); }
    wait_ms(30);
    *(common + 20) = 1; barrier(); *(common + 20) = 3; barrier();
    w32(common, 0); uint32_t low = r32(common + 4);
    w32(common, 1); uint32_t high = r32(common + 4);
    printf("G0_FEATURES offered_low=%08x offered_high=%08x\n", low, high);
    if (!(high & 1)) fail("VIRTIO_F_VERSION_1 missing");
    if ((low & 7) != 7) fail("lab feature offer missing");
    uint32_t accepted_low = 5;
#ifdef G0_REJECT_FEATURES
    accepted_low = 1;
#endif
    w32(common + 8, 0); w32(common + 12, accepted_low);
    w32(common + 8, 1); w32(common + 12, 1);
    *(common + 20) = 11; barrier();
#ifdef G0_REJECT_FEATURES
    if (*(common + 20) & 8) fail("mandatory feature rejection not enforced");
    puts("G0_NEGOTIATION_REJECTION_OK required_bit2_omitted");
    poweroff();
#endif
    if (!(*(common + 20) & 8)) fail("FEATURES_OK rejected");
    w16(common + 22, 0);
    if (r16(common + 24) < QSIZE || r16(common + 18) != 1) fail("queue size/count");
    w16(common + 24, QSIZE); w16(common + 26, 0xffff);
    memset(descriptors, 0, 4096); memset((void *)available, 0, 4096); memset((void *)used, 0, 4096);
    available_index = consumed_index = 0;
    w64(common + 32, physical(descriptors));
    w64(common + 40, physical((void *)available));
    w64(common + 48, physical((void *)used));
    notify_offset = r16(common + 30);
    if (notify_length < 2 || (uint64_t)notify_offset * notify_multiplier > notify_length - 2) fail("notify bounds");
    w16(common + 28, 1);
    *(common + 20) = 15; barrier();
    printf("G0_DRIVER_OK accepted_low=%08x accepted_high=00000001 queue_size=%u\n", accepted_low, QSIZE);
}

static size_t prepare(uint16_t opcode, size_t payload) {
    memset(outgoing, 0, 4096); memset(incoming, 0xcc, 4096);
    struct request header = {.magic = 0x5a563047, .version = 1, .opcode = opcode,
                             .sequence = ++sequence, .payload_length = payload};
    memcpy(outgoing, &header, sizeof(header));
    for (size_t i = 0; i < payload; ++i) outgoing[32 + i] = (uint8_t)(i ^ sequence);
    return 32 + payload;
}

static void submit(size_t length) {
    descriptors[0] = (struct descriptor){physical(outgoing), length, 1, 1};
    descriptors[1] = (struct descriptor){physical(incoming), 4096, 2, 0};
    available[2 + available_index % QSIZE] = 0;
    barrier(); available[1] = ++available_index; barrier();
    w16(notify + notify_offset * notify_multiplier, 0);
}

static int await_completion(unsigned timeout_ms, size_t length) {
    uint64_t deadline = ns() + (uint64_t)timeout_ms * 1000000;
#ifdef G0_UIO_IRQ
    for (;;) {
        uint64_t now = ns();
        if (now >= deadline) return 0;
        struct pollfd interrupt = {irq_fd, POLLIN, 0};
        int milliseconds = (int)((deadline - now + 999999) / 1000000);
        int result = poll(&interrupt, 1, milliseconds);
        if (!result) return 0;
        if (result < 0 && errno == EINTR) continue;
        if (result < 0 || !(interrupt.revents & POLLIN)) fail("UIO IRQ wait");
        uint32_t count;
        if (read(irq_fd, &count, sizeof(count)) != sizeof(count)) fail("UIO IRQ counter");
        if (count <= irq_receipts) fail("UIO IRQ count did not advance");
        irq_receipts = count;
        uint8_t status = *isr;
        barrier();
        enable_irq();
        if (status & 1) interrupts_seen++;
        // Inspect the used ring only after a real kernel IRQ-handler receipt.
        if (r16(used + 2) != consumed_index) break;
    }
#else
    while (r16(used + 2) == consumed_index) {
        if (ns() > deadline) return 0;
        wait_ms(1);
    }
#endif
    barrier();
    volatile uint8_t *element = used + 4 + 8 * (consumed_index % QSIZE);
    uint32_t id = r32(element), size = r32(element + 4);
    if (id != 0 || size != length || memcmp(outgoing, incoming, length)) fail("echo mismatch/used length");
    consumed_index++;
#ifndef G0_UIO_IRQ
    if (*isr & 1) interrupts_seen++;
#endif
    return 1;
}

static void transact(size_t length) {
    submit(length);
    if (!await_completion(2000, length)) fail("queue timeout");
}

static void malformed_tests(void) {
    prepare(1, 0); submit(8);
    if (!await_completion(2000, 0)) fail("short request rejection timeout");
    prepare(99, 0); submit(32);
    if (!await_completion(2000, 0)) fail("unknown opcode rejection timeout");
    prepare(2, 0); ((struct request *)outgoing)->address = UINT64_MAX - 7;
    ((struct request *)outgoing)->memory_length = 16; submit(32);
    if (!await_completion(2000, 0)) fail("overflow mapping rejection timeout");
    prepare(2, 0); ((struct request *)outgoing)->address = UINT64_MAX - 4095;
    ((struct request *)outgoing)->memory_length = 16; submit(32);
    if (!await_completion(2000, 0)) fail("unmapped GPA rejection timeout");
    puts("G0_MALFORMED_REJECTED cases=4 used_length=0");
}

static int compare_u64(const void *a, const void *b) {
    uint64_t x = *(const uint64_t *)a, y = *(const uint64_t *)b;
    return x > y ? 1 : x < y ? -1 : 0;
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    mkdir("/proc", 0755); mkdir("/sys", 0755); mkdir("/dev", 0755);
    const char *targets[] = {"/proc", "/sys", "/dev"};
    const char *types[] = {"proc", "sysfs", "devtmpfs"};
    for (int i = 0; i < 3; ++i) {
        if (mount(types[i], targets[i], types[i], 0, NULL) && errno != EBUSY)
            fail("mount RAM-only pseudo filesystems");
    }
    struct utsname kernel; uname(&kernel);
    printf("G0_GUEST_BEGIN kernel=%s machine=%s page=%ld\n", kernel.release, kernel.machine, sysconf(_SC_PAGESIZE));
    if (sysconf(_SC_PAGESIZE) != 4096) fail("test requires 4 KiB guest pages");
    descriptors = page(); available = page(); used = page(); outgoing = page(); incoming = page(); guest_ram = page();
    discover(); negotiate();
    transact(prepare(1, 224));
    if (memcmp((void *)shared, "HOSTMAP!", 8)) fail("host shared marker");
    printf("G0_SHARED_HOST_TO_GUEST_OK region=0 bytes=%zu\n", shared_size);
    size_t length = prepare(2, 0);
    ((struct request *)outgoing)->address = physical(guest_ram);
    ((struct request *)outgoing)->memory_length = 16;
    transact(length);
    if (memcmp(guest_ram, "G0-GUEST-RAM-OK!!", 16)) fail("guestMemoryMapping marker");
    puts("G0_GUEST_RAM_MAPPING_OK");
    memcpy((void *)shared, "GUESTOK!", 8); barrier();
    transact(prepare(3, 0));
    if (memcmp((void *)shared, "REMAPPED", 8)) fail("shared remap marker");
    puts("G0_SHARED_BIDIRECTIONAL_UNMAP_REMAP_OK");
    malformed_tests();
    uint64_t samples[64], start = ns();
    for (int i = 0; i < 64; ++i) {
        uint64_t begin = ns(); transact(prepare(1, 224)); samples[i] = ns() - begin;
    }
    uint64_t elapsed = ns() - start;
    qsort(samples, 64, sizeof(samples[0]), compare_u64);
    printf("G0_BENCH samples=64 wire_bytes=256 p50_ns=%" PRIu64 " p95_ns=%" PRIu64
           " p99_ns=%" PRIu64 " elapsed_ns=%" PRIu64 " rps=%.2f\n",
           samples[31], samples[60], samples[63], elapsed, 64e9 / (double)elapsed);
    length = prepare(5, 64); submit(length);
    if (await_completion(30, length)) fail("timeout injection completed too early");
    puts("G0_TIMEOUT_EXPECTED bounded_ms=30");
    if (!await_completion(2000, length)) fail("delayed completion absent");
    puts("G0_TIMEOUT_RECOVERY_OK");
    transact(prepare(4, 0));
    uint64_t deadline = ns() + 2000000000;
    while (!(*(common + 20) & 64)) { if (ns() > deadline) fail("DEVICE_NEEDS_RESET timeout"); wait_ms(1); }
    puts("G0_HOST_RESET_REQUEST_SEEN");
    negotiate(); transact(prepare(1, 64));
    if (memcmp((void *)shared, "HOSTMAP!", 8)) fail("shared memory after reset");
    printf("G0_RESET_RENEGOTIATION_ECHO_OK interrupt_status_observations=%d\n", interrupts_seen);
    length = prepare(5, 32); submit(length);
    if (await_completion(30, length)) fail("pending reset request completed too soon");
    negotiate(); transact(prepare(1, 64));
    wait_ms(250);
    puts("G0_PENDING_RESET_CANCEL_OK");
#ifdef G0_UIO_IRQ
    printf("G0_LAB63_CPU_IRQ_PASS kernel_handler=uio_pci_generic counter=%u completions=75\n", irq_receipts);
#else
    puts("G0_INTERRUPT_BOUNDARY ISR observed; no guest IRQ handler installed; CPU interrupt receipt unverified");
#endif
    puts("G0_GUEST_PASS");
    poweroff();
}
