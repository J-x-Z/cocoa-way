#pragma once
#include <Hypervisor/Hypervisor.h>
#include <stddef.h>
#include <stdint.h>

enum { CW_CODE = 0x40000000, CW_DATA = 0x40010000 };
typedef struct {
    hv_vcpu_t cpu;
    const hv_vcpu_exit_t *trap;
    void *ram;
    size_t bytes;
} CWBoard;

// Calls the worker on the vCPU thread, with one RX page of linked guest
// code and one separate RW page for the mailbox and guest stack.
int cw_hvf_session(int (*worker)(const CWBoard *));
