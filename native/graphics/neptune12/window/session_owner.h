#ifndef CW_NEPTUNE_WINDOW_SESSION_OWNER_H
#define CW_NEPTUNE_WINDOW_SESSION_OWNER_H
#include "display.h"

static inline bool cwn_session_policy_valid(const struct cwn_source_policy *policy)
{
    return cwn_policy_valid(policy) && (!policy ||
        (policy->user && (!policy->reserve_next || policy->fixed_frames)));
}

/* Session owner only, once before the first ring dispatch. */
void cwn_display_reserve_next(cwn_display *display, uint64_t fixed_frames);

/* Private to the native embedding. Do not expose an NPT handle to guests. */
struct npt_context *cwn_session_owned_context(const struct cwn_session *session);
#endif
