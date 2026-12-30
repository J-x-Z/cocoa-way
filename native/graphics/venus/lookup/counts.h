/* One private library, one renderer lifetime. No payloads or hot-path logging. */
#ifndef CW_VENUS_COUNTS_H
#define CW_VENUS_COUNTS_H

#include <stdatomic.h>
#include <stdint.h>

enum { CW_SITES = 33, CW_STREAMS = 3, CW_OVER = 65 };
struct cw_lengths {
   _Atomic uint64_t bins[CW_OVER + 1], overflow_ids, hashed;
};
extern struct cw_lengths cw_lengths[CW_STREAMS][CW_SITES];

#if defined(CW_STREAM)
static inline void
cw_count(unsigned site, uint32_t n, bool hashed)
{
   struct cw_lengths *r = &cw_lengths[CW_STREAM][site];
   atomic_fetch_add_explicit(&r->bins[n < CW_OVER ? n : CW_OVER], 1, memory_order_relaxed);
   if (n >= CW_OVER)
      atomic_fetch_add_explicit(&r->overflow_ids, n, memory_order_relaxed);
   if (hashed)
      atomic_fetch_add_explicit(&r->hashed, 1, memory_order_relaxed);
}
#endif

#ifdef CW_RENDERER
#include <inttypes.h>
#include <stdio.h>
struct cw_lengths cw_lengths[CW_STREAMS][CW_SITES];

/* Called after all contexts (including their ring threads) have stopped. */
static void
cw_finish_counts(void)
{
   static const char *const streams[] = { "ring", "context", "indirect" };
   static const char *const names[CW_SITES] = {
#include "sites.inc"
   };
   unsigned rows = 0;
   for (unsigned s = 0; s < CW_STREAMS; s++) {
      for (unsigned i = 0; i < CW_SITES; i++) {
         struct cw_lengths *r = &cw_lengths[s][i];
         /* At most 66 decimal uint64 counts and 2-digit bin indexes. */
         char bins[2048];
         size_t len = 0;
         for (unsigned n = 0; n <= CW_OVER; n++) {
            uint64_t count = atomic_exchange_explicit(&r->bins[n], 0, memory_order_relaxed);
            if (count)
               len += snprintf(bins + len, sizeof(bins) - len, " %u:%" PRIu64, n, count);
         }
         if (!len)
            continue;
         uint64_t used = atomic_exchange_explicit(&r->hashed, 0, memory_order_relaxed);
         uint64_t large = atomic_exchange_explicit(&r->overflow_ids, 0, memory_order_relaxed);
         fprintf(stderr, "CW_ID1 %s %s %s hashed=%" PRIu64 " gt64_ids=%" PRIu64 "%s\n",
                 CW_POLICY, streams[s], names[i], used, large, bins);
         rows++;
      }
   }
   fprintf(stderr, "CW_ID1 END %s %u\n", CW_POLICY, rows);
}
#endif
#endif
