#include "Session.h"
#include <libkern/OSCacheControl.h>
#include <os/object.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

extern const unsigned char cw_guest_start[], cw_guest_end[];
#define TRY(expr) do { hv_return_t rc = (expr); if (rc != HV_SUCCESS) { \
    fprintf(stderr, "%s: 0x%x\n", #expr, rc); goto finish; } } while (0)

int cw_hvf_session(int (*worker)(const CWBoard *)) {
    const size_t page = (size_t)getpagesize();
    const size_t len = (uintptr_t)cw_guest_end - (uintptr_t)cw_guest_start;
    void *code = NULL, *shared = NULL;
    hv_gic_config_t gic = NULL;
    hv_vcpu_exit_t *trap = NULL;
    hv_vcpu_t cpu = 0;
    bool active = false, executable = false, mapped = false, running = false;
    int status = EXIT_FAILURE;
    if (!len || len % 4 != 0 || page < len || page > CW_DATA - CW_CODE) return status;
    if (posix_memalign(&code, page, page) || posix_memalign(&shared, page, page)) goto finish;
    memset(code, 0, page);
    memset(shared, 0, page);
    memcpy(code, cw_guest_start, len);
    sys_icache_invalidate(code, len);
    // A wedged vCPU must not leave an endless worker behind.
    alarm(10);
    TRY(hv_vm_create(NULL));
    active = true;
    gic = hv_gic_config_create();
    if (!gic) goto finish;
    TRY(hv_gic_config_set_distributor_base(gic, 0x08000000));
    TRY(hv_gic_config_set_redistributor_base(gic, 0x080a0000));
    TRY(hv_gic_create(gic));
    TRY(hv_vm_map(code, CW_CODE, page, HV_MEMORY_READ | HV_MEMORY_EXEC));
    executable = true;
    TRY(hv_vm_map(shared, CW_DATA, page, HV_MEMORY_READ | HV_MEMORY_WRITE));
    mapped = true;
    TRY(hv_vcpu_create(&cpu, &trap, NULL));
    running = true;
    TRY(hv_vcpu_set_reg(cpu, HV_REG_PC, CW_CODE));
    TRY(hv_vcpu_set_reg(cpu, HV_REG_CPSR, 0x3c5)); // EL1h, interrupts masked
    TRY(hv_vcpu_set_reg(cpu, HV_REG_X0, CW_DATA));
    TRY(hv_vcpu_set_sys_reg(cpu, HV_SYS_REG_SP_EL1, CW_DATA + page));
    status = worker(&(CWBoard){cpu, trap, shared, page});

finish:
    if (running && hv_vcpu_destroy(cpu)) status = EXIT_FAILURE;
    if (mapped && hv_vm_unmap(CW_DATA, page)) status = EXIT_FAILURE;
    if (executable && hv_vm_unmap(CW_CODE, page)) status = EXIT_FAILURE;
    if (gic) os_release(gic);
    if (active && hv_vm_destroy()) return EXIT_FAILURE;
    alarm(0);
    free(shared);
    free(code);
    return status;
}
