#ifndef CW_NEPTUNE_WINDOW_WIRE_H
#define CW_NEPTUNE_WINDOW_WIRE_H

#include "cwn1.h"

/* CWN1. ID3D12Object private properties, distinct from CWP. No addresses,
 * native handles or guest-minted object IDs. The NPT receiver is the object.
 * Read RECEIPT on the approved DIRECT queue for the initial OFFER and after
 * every command. Write BIND and PRESENT to the actual resource; write
 * RESIZE and CLOSE to the queue. SetPrivateData success is NOT acceptance. */
#define CWN_COMMAND_GUID {0xa2b0c24d,0x196f,0x469e,{0xb7,0x41,0x95,0x75,0x21,0xd5,0xa4,0x88}}
#define CWN_RECEIPT_GUID {0x8ee9686c,0x28ae,0x45c3,{0xb1,0x99,0x43,0x51,0x33,0xce,0x21,0x52}}
/* Event and paced offers. Write the last WAIT receipt to a dedicated fence;
 * retired is replaced by a one-based, monotonic wake ticket. It never
 * changes the resource timeline. Re-read RECEIPT after each notification. */
#define CWN_ARM_GUID {0x45a8483b,0x4795,0x4ae3,{0xb2,0x04,0x4c,0xa9,0xcb,0xc5,0xff,0x37}}

/* Expanded separately against the guest SDK, generated NPT types and
 * vkd3d. None of these native structures are embedded in a CWN packet. */
#define CWN_D3D12_LAYOUT_OK (sizeof(void *)==8 && \
    sizeof(D3D12_COMMAND_QUEUE_DESC)==16 && sizeof(D3D12_HEAP_PROPERTIES)==20 && \
    sizeof(D3D12_RESOURCE_DESC)==56 && offsetof(D3D12_RESOURCE_DESC,Width)==16 && \
    offsetof(D3D12_RESOURCE_DESC,Format)==32 && offsetof(D3D12_RESOURCE_DESC,Layout)==44 && \
    sizeof(D3D12_RANGE)==16 && offsetof(D3D12_RANGE,End)==8 && \
    sizeof(D3D12_PLACED_SUBRESOURCE_FOOTPRINT)==32 && \
    offsetof(D3D12_PLACED_SUBRESOURCE_FOOTPRINT,Footprint.RowPitch)==24 && \
    sizeof(D3D12_RESOURCE_BARRIER)==32 && offsetof(D3D12_RESOURCE_BARRIER,Transition)==8)

#endif
