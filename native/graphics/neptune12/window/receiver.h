#ifndef CW_NEPTUNE_WINDOW_RECEIVER_H
#define CW_NEPTUNE_WINDOW_RECEIVER_H

#include "host.h"

/* Keep the NPT-generated COM types and vkd3d headers in separate TUs. */
struct cwn_pipe;
struct cwn_receiver {
    struct cwn_consumer sink;
    void *authority; /* device owner, not necessarily the display */
    struct cwn_source_policy sources;
    struct cwn_source_counts totals;
    uint64_t drained_serial;
    uint32_t drained_epochs;
    uint32_t context;
    struct cwn_packet reply;
    struct cwn_pipe *pipe;
    bool in_call, pump_armed;
};

int cwn_write(struct cwn_receiver *r, void *receiver, const struct cwn_packet *request);
int cwn_read(struct cwn_receiver *r, void *queue);
int cwn_watch(struct cwn_receiver *r, void *object, const struct cwn_packet *request);
int cwn_progress(struct cwn_receiver *r);

#endif
