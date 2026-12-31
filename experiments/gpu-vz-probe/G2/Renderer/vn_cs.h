#ifndef G2_VN_CS_H
#define G2_VN_CS_H

#include "Shim.h"
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include <vulkan/vulkan.h>

/* Host-side storage callbacks for the real pinned generated protocol encoder. */
typedef uint64_t vn_object_id;
struct vn_cs_encoder { unsigned char *data; size_t capacity, used; bool fatal; };
struct vn_cs_decoder { const unsigned char *data; size_t capacity, used; bool fatal; };
extern _Thread_local const G2RendererCaps *g2_protocol_caps;
static inline bool vn_cs_renderer_protocol_has_api_version(uint32_t version)
{ return g2_protocol_caps && version <= g2_protocol_caps->xml; }
static inline bool vn_cs_renderer_protocol_has_extension(uint32_t number)
{
    return g2_protocol_caps && number < 1024 &&
        (g2_protocol_caps->protocol_extensions[number / 32] & (1u << (number % 32)));
}
static inline size_t vn_cs_encoder_get_len(const struct vn_cs_encoder *s) { return s->used; }
static inline bool vn_cs_encoder_reserve(struct vn_cs_encoder *s, size_t bytes)
{
    if (s->fatal || s->used > s->capacity || bytes > s->capacity - s->used) {
        s->fatal = true; return false;
    }
    return true;
}
static inline void vn_cs_encoder_write(struct vn_cs_encoder *s, size_t wire,
                                       const void *data, size_t bytes)
{
    if (bytes > wire || (!data && bytes) || !vn_cs_encoder_reserve(s, wire)) {
        s->fatal = true; return;
    }
    if (bytes) memcpy(s->data + s->used, data, bytes);
    memset(s->data + s->used + bytes, 0, wire - bytes);
    s->used += wire;
}
static inline void vn_cs_decoder_set_fatal(struct vn_cs_decoder *s) { s->fatal = true; }
static inline void vn_cs_decoder_peek(struct vn_cs_decoder *s, size_t wire, void *data, size_t bytes)
{
    if (s->fatal || bytes > wire || s->used > s->capacity || wire > s->capacity - s->used) {
        s->fatal = true;
        if (data) memset(data, 0, bytes);
        return;
    }
    if (bytes) memcpy(data, s->data + s->used, bytes);
}
static inline void vn_cs_decoder_read(struct vn_cs_decoder *s, size_t wire, void *data, size_t bytes)
{
    vn_cs_decoder_peek(s, wire, data, bytes);
    if (!s->fatal) s->used += wire;
}
/* Guest object IDs are opaque scalar values, never dereferenced host handles. */
static inline vn_object_id vn_cs_handle_load_id(const void **handle, VkObjectType type)
{
    (void)type;
    vn_object_id id;
    _Static_assert(sizeof(void *) == sizeof(id), "64-bit protocol host required");
    memcpy(&id, handle, sizeof(id)); return id;
}
static inline void vn_cs_handle_store_id(void **handle, vn_object_id id, VkObjectType type)
{ (void)type; memcpy(handle, &id, sizeof(id)); }

#endif
