#pragma once
#include <asys_queue.h>

// Modern VirtIO input eventq, little-endian host. Keep the source array
// outside guest RAM until consumed. Queue and owner are serialized by the VMM.
typedef struct { uint16_t type, code; uint32_t value; } CWInput;
typedef struct {
    uint32_t delivered, interrupt;
    int32_t status;
} CWDelivery;

// Remove only the delivered prefix, even on error. Issue the reported
// interrupt before handling backpressure. Never wait here for more slots.
CWDelivery cw_input_send(AQQueue *queue, uint64_t owner, const CWInput *events, uint32_t count);
