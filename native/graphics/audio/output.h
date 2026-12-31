#ifndef CW_AUDIO_OUTPUT_H
#define CW_AUDIO_OUTPUT_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* One background owner serializes open, push and close. No run loop needed.
 * Primes the default macOS output with one silent frame, then idles.
 * Returns NULL if setup failed. */
typedef struct cw_output cw_output;
cw_output *cw_output_open(void);

/* Validated CWA4 samples: 1..480 frames of 48 kHz interleaved signed S16LE
 * stereo. The borrow ends on return. 1 = admitted to the bounded output
 * queue, 0 = busy (drop), -1 = bad input or output failed. Asynchronous
 * device errors are sticky and reported by subsequent pushes. */
int cw_output_push(cw_output *output, const int16_t *stereo, uint32_t frames);

/* Only the dedicated PCM reader can retry a busy packet. Wait for the next
 * slot for at most 8 ms per full period, scaled down for partial packets. */
int cw_output_retry(cw_output *output, const int16_t *stereo, uint32_t frames);

/* Consumes output. Optional count covers normal AudioQueue buffer returns,
 * not forced returns, hardware playback timestamps or proof of audibility. */
void cw_output_close(cw_output *output, uint64_t *completed_frames);

#ifdef __cplusplus
}
#endif
#endif
