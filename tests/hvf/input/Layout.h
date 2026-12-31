#pragma once
#include <stdint.h>

enum { QUEUE_SIZE = 64, MAX_BATCH = 32, WRITABLE = 2 };
typedef struct { uint64_t address; uint32_t len; uint16_t flags, next; } Descriptor;
typedef struct { uint32_t id, size; } Completion;
typedef struct { uint16_t type, code; uint32_t value; } InputEvent;

typedef struct {
    _Alignas(128) Descriptor descriptors[QUEUE_SIZE];
    _Alignas(128) struct {
        uint16_t flags, idx, heads[QUEUE_SIZE], event;
    } driver;
    _Alignas(128) struct {
        uint16_t flags, idx;
        Completion used[QUEUE_SIZE];
        uint16_t event;
    } device;
    _Alignas(128) InputEvent data[QUEUE_SIZE];
    _Alignas(128) struct {
        uint32_t batch, iterations, verified;
    } test;
} Ring;

_Static_assert(sizeof(Ring) < 4096 && sizeof(Descriptor) == 16 && sizeof(InputEvent) == 8,
               "VirtIO 1.2 split queue");
