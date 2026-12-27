#ifndef G2_VN_RING_H
#define G2_VN_RING_H

#include "vn_cs.h"
#include <errno.h>
#include <stdlib.h>
#include <vn_protocol_driver_defines.h>

#define VN_TRACE_FUNC() ((void)0)
/* The generator's submission interface, implemented with real synchronous
 * SUBMIT_3D transport. This is not a MESA shared-memory ring implementation. */
struct vn_ring {
    G2Renderer *renderer;
    uint32_t context;
    unsigned char *reply;
    size_t reply_size;
    int error;
};
struct vn_ring_submit_command {
    struct vn_cs_encoder encoder;
    struct vn_cs_decoder decoder;
};
static inline struct vn_cs_encoder *vn_ring_submit_command_init(struct vn_ring *r,
    struct vn_ring_submit_command *s, void *data, size_t bytes, size_t reply)
{
    r->error = (!bytes || bytes > 65520 || reply > r->reply_size) ? EINVAL : 0;
    *s = (struct vn_ring_submit_command){
        .encoder = {.data = data, .capacity = bytes, .fatal = r->error != 0},
        .decoder = {.data = r->reply, .capacity = reply},
    };
    return &s->encoder;
}
static inline void vn_ring_submit_command(struct vn_ring *r, struct vn_ring_submit_command *s)
{
    if (r->error || s->encoder.fatal || s->encoder.used != s->encoder.capacity) {
        r->error = EPROTO; return;
    }
    _Static_assert(__BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__, "little-endian wire host required");
    size_t bytes = 16 + s->encoder.used;
    unsigned char *stream = malloc(bytes);
    if (!stream) { r->error = ENOMEM; return; }
    const uint32_t seek[4] = {VK_COMMAND_TYPE_vkSeekReplyCommandStreamMESA_EXT, 0, 0, 0};
    memcpy(stream, seek, sizeof(seek));
    memcpy(stream + sizeof(seek), s->encoder.data, s->encoder.used);
    memset(r->reply, 0xa5, r->reply_size);
    r->error = g2_renderer_submit(r->renderer, r->context, stream, bytes);
    free(stream);
}
static inline struct vn_cs_decoder *vn_ring_get_command_reply(struct vn_ring *r,
                                                              struct vn_ring_submit_command *s)
{ return r->error ? NULL : &s->decoder; }
static inline void vn_ring_free_command_reply(struct vn_ring *r, struct vn_ring_submit_command *s)
{
    if (s->decoder.fatal || s->decoder.used != s->decoder.capacity) r->error = EPROTO;
}

#endif
