#include "AetherInput.h"

_Static_assert(sizeof(CWInput) == 8, "VirtIO input wire layout");

enum { budget = 32 };

static CWDelivery send_chains(AQQueue *queue, uint64_t owner, const CWInput *events, uint32_t count) {
    AQRequest pending[budget];
    AQDone done[budget];
    uint32_t taken = 0, copied = 0, irq = 0;
    int32_t rc = aq_take(queue, owner, pending, count, &taken);
    if (!taken) return (CWDelivery){ .status = rc };

    // A short writable chain is returned empty. Subsequent tickets are
    // released in order, but later input cannot overtake the rejected one.
    for (uint32_t i = 0; i < taken; ++i) {
        done[i] = (AQDone){ .ticket = pending[i].ticket };
        if (copied != i) continue;
        if (pending[i].readable || pending[i].writable < sizeof(CWInput)) {
            rc = AQ_LENGTH;
            continue;
        }
        int32_t wrote = aq_write(queue, owner, pending[i].ticket, 0, events + i, sizeof(CWInput));
        if (wrote != AQ_OK) {
            rc = wrote;
            continue;
        }
        done[i].written = sizeof(CWInput);
        ++copied;
    }
    int32_t published = aq_complete(queue, owner, done, taken, &irq);
    if (published != AQ_OK) return (CWDelivery){ .status = published };
    return (CWDelivery){ copied, irq, rc };
}

CWDelivery cw_input_send(AQQueue *queue, uint64_t owner, const CWInput *events, uint32_t count) {
    if (!queue || !events || !count || count > budget)
        return (CWDelivery){ .status = AQ_INVALID };
#if CW_AQ_WRITE_U64
    if (aq_capabilities() & AQ_CAP_WRITE_U64) {
        CWDelivery result = {0};
        result.status = aq_write_u64(queue, owner, events, count,
                                     &result.delivered, &result.interrupt);
        // A variant stops *before* the first noncanonical descriptor. The
        // prefix is already visible and its interrupt must not be dropped.
        if (result.status == AQ_VARIANT && result.delivered < count) {
            CWDelivery rest = send_chains(queue, owner, events + result.delivered,
                                          count - result.delivered);
            result.delivered += rest.delivered;
            result.interrupt |= rest.interrupt;
            result.status = rest.status;
        }
        return result;
    }
#endif
    return send_chains(queue, owner, events, count);
}
