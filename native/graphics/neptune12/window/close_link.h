#ifndef CW_NEPTUNE_CLOSE_LINK_H
#define CW_NEPTUNE_CLOSE_LINK_H
#include <stdbool.h>
#include <stdint.h>

struct cwn_close_link;
/* Accept one already authorized, connected AF_UNIX stream. Consumes fd. */
#if defined(CW_NPT_START_GATE) && CW_NPT_START_GATE == 1
#define CWN_LINK_GATE 1
/* Borrow ctx_fd only for a private cancellation reference. The port stays
 * unread until the control thread publishes a successful session attach. */
struct cwn_close_link *cwn_link_open_gated(int fd, uint64_t session, uint64_t generation,
                                           uint32_t context, int ctx_fd);
void cwn_link_attached(struct cwn_close_link *link);
void cwn_link_retire(struct cwn_close_link *link);
#else
#define CWN_LINK_GATE 0
struct cwn_close_link *cwn_link_open(int fd, uint64_t session, uint64_t generation);
#endif
/* Nonblocking. May be called before LISTEN, from AppKit or the ring. */
void cwn_link_stop(void *link);
/* Only after both callers are quiescent; joins the transport, not the GPU. */
bool cwn_link_finish(struct cwn_close_link *link, bool drained);
#endif
