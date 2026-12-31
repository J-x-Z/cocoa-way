#ifndef CW_NEPTUNE_BROKER_H
#define CW_NEPTUNE_BROKER_H

#include "../../core/cwn_owner.h"
#include <sys/types.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Private Mac launcher. Caller verifies the immutable local bundle and
 * the app/client pair before launch. Never fill these paths from a guest. */
struct cwno_bundle {
    const char *server, *dxmt, *d3d12, *temporary;
};

struct cwno_broker;

/* One serialized owner, off the UI thread. Waits up to three seconds for
 * the server to validate the channels before the VMM can use them.
 * On success the caller owns the group leader (waitpid)
 * and two separate connected streams. Pass these by dup2 to 188/189 in the
 * cold VMM only, with CLOEXEC_DEFAULT. Close local copies after spawn. */
struct cwno_broker *cwno_start(const struct cwno_bundle *bundle,
        const struct cwno_target *target,pid_t *server,int *render,int *control);

/* Poll this borrowed FD off the UI thread. Dispatch once for candidate,
 * then once for report. Receipt proves neither VM shutdown nor visibility. */
int cwno_watch(const struct cwno_broker *broker);
bool cwno_candidate(struct cwno_broker *broker,struct cwno_ticket *ticket);
/* One explicit owner decision. A stale or edited response burns the grant. */
bool cwno_decide(struct cwno_broker *broker,const struct cwno_ticket *ticket,bool allow);
bool cwno_collect(struct cwno_broker *broker,struct cwno_report *report);
void cwno_dispose(struct cwno_broker **broker);

#ifdef __cplusplus
}
#endif
#endif
