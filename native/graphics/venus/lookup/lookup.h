/* Included by the private protocol header after the scalar handle decoders. */
#ifndef CW_VENUS_LOOKUP_H
#define CW_VENUS_LOOKUP_H
#include "counts.h"

#ifdef CW_HASH
#if CW_STREAM != 0 || !defined(NDEBUG) || __BYTE_ORDER__ != __ORDER_LITTLE_ENDIAN__
#error "Only the release, little-endian, host-owned ring snapshot is eligible"
#endif
#include "al_xxh32le8.h"
/* Generated from the pinned scalar implementation, changing only the hash input. */
#include "prehashed.inc"
_Static_assert(sizeof(vkr_object_id) == 8, "expected a full Venus ID");

/* Keep the 256-byte result buffer off the scalar stack. ID values are not
 * repacked: only the existing immutable bytes in ring->cmd are hashed. */
#define CW_HANDLE_ARRAY(T, KIND, CAST)                                             \
   static __attribute__((noinline)) void cw_batch_##T(                             \
      struct vn_cs_decoder *dec, T *out, uint32_t n)                              \
   {                                                                               \
      struct vkr_cs_decoder *d = (struct vkr_cs_decoder *)dec;                     \
      uint32_t hashes[64];                                                         \
      CW_HASH(d->cur, hashes, n);                                                  \
      for (uint32_t j = 0; j < n; ++j) {                                          \
         uint64_t id;                                                              \
         vn_decode_uint64_t(dec, &id);                                             \
         out[j] = CAST cw_prehashed(d, id, KIND, hashes[j]);                        \
      }                                                                            \
   }
#include "arrays.inc"
#undef CW_HANDLE_ARRAY
#endif

static inline bool
cw_observe(struct vn_cs_decoder *dec, unsigned site, uint32_t n)
{
   struct vkr_cs_decoder *d = (struct vkr_cs_decoder *)dec;
   if (vkr_cs_decoder_get_fatal(d) || n > (size_t)(d->end - d->cur) / 8)
      return false;
   bool batch = false;
#ifdef CW_HASH
   batch = n >= 16 && n <= 64 && !d->saved_state_valid;
#endif
   cw_count(site, n, batch);
   return batch;
}
#endif
