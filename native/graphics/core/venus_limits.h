#ifndef CW_VENUS_LIMITS_H
#define CW_VENUS_LIMITS_H

#include <stdbool.h>
#include <stdint.h>

/* Count mapped and unmapped blobs alike; backing bytes have a separate limit. */
#define CW_VENUS_GAME_RESOURCES 64

/* Keep the native allocator, VZ address window and receipt reader on one
 * policy. A game may upload a 128 MiB heap alongside existing surfaces.
 * The aperture is address space; only live backing counts against the cap. */
#define CW_VENUS_DEVICE_MIB 128
#define CW_VENUS_GAME_MIB 384
#define CW_VENUS_APERTURE_MIB 512
#define CW_VENUS_DEVICE_BYTES (CW_VENUS_DEVICE_MIB * 1048576ULL)
#define CW_VENUS_GAME_BYTES (CW_VENUS_GAME_MIB * 1048576ULL)
#define CW_VENUS_APERTURE_BYTES (CW_VENUS_APERTURE_MIB * 1048576ULL)

static inline bool cw_venus_room(uint64_t occupied, uint64_t bytes, uint64_t limit) {
    return bytes && bytes <= limit && occupied <= limit - bytes;
}

#endif
