#ifndef CW_GAMEPAD_H
#define CW_GAMEPAD_H
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

enum { CW_PAD_WORDS = 8, CW_PAD_BYTES = 24 };

/* CWP1: one ordered stream, sequence starts at 1, no wraparound. Each
 * packet is a complete state: attached, buttons, LT/RT, LX/LY/RX/RY.
 * The last four words are signed i32 values represented in u32, up positive.
 * Disjoint snapshots, aligned words, byte-aligned packet. A failure returns
 * zero and leaves the caller's destination unchanged. */
uint32_t cw_pad_encode_v1(const uint32_t *words, uint32_t serial, uint8_t *dst, uint32_t len);
uint32_t cw_pad_decode_v1(const uint8_t *src, uint32_t len, uint32_t expected, uint32_t *words);

#ifdef __cplusplus
}
#endif
#endif
