/* Include once after npt_protocol_host_dispatch.h in the private npt_ring.c.
 * One cw_npt11_batch per npt_ring_submit_cmd, not per context or thread.
 * Replace just the profiled peek and dispatch call with cw_npt11_dispatch_one;
 * leave the failure, profiling, head, wake, watch and feedback tails in place. */
#include "plan.h"
#include "npt_event.h"
#include "npt_resource.h"
#include "neptune-protocol/npt_protocol_transport.h"

#define CW11_UNMAP NPT_TRANSPORT_CMD_TYPE(NPT_TRANSPORT_SUBGROUP_RESOURCE, NPT_TRANSPORT_RESOURCE_UNMAP)

_Static_assert(CW11_UNMAP == 0x30002 && sizeof(struct npt_cmd_unmap_resource) == 80 &&
               offsetof(struct npt_cmd_unmap_resource, context_id) == 24 &&
               offsetof(struct npt_cmd_unmap_resource, resource_id) == 32 &&
               offsetof(struct npt_cmd_unmap_resource, subresource) == 40 &&
               offsetof(struct npt_cmd_unmap_resource, shmem_res_id) == 44 &&
               offsetof(struct npt_cmd_unmap_resource, written_range_begin) == 48 &&
               offsetof(struct npt_cmd_unmap_resource, written_range_end) == 56 &&
               offsetof(struct npt_cmd_unmap_resource, byte_size) == 64 &&
               offsetof(struct npt_cmd_unmap_resource, access_flags) == 72 &&
               offsetof(struct npt_cmd_unmap_resource, shmem_offset) == 76 &&
               (NPT_MAP_ACCESS_WRITE | NPT_MAP_ACCESS_DISCARD) == 6 &&
               (NPT_MAP_ACCESS_WRITE | NPT_MAP_ACCESS_NO_OVERWRITE) == 10, "Neptune upload ABI");

#define CW11_CODE(iface, method) \
    NPT_CMD_TYPE(255, NPT_IFACE_ID_##iface, NPT_METHOD_##iface##_##method)

_Static_assert(NPT_PROTOCOL_WIRE_VERSION == 2 && sizeof(struct npt_command_header) == 24 &&
               offsetof(struct npt_command_header, cmd_type) == 0 &&
               offsetof(struct npt_command_header, cmd_flags) == 4 &&
               offsetof(struct npt_command_header, object_id) == 8 &&
               offsetof(struct npt_command_header, cmd_size) == 16 &&
               offsetof(struct npt_command_header, reserved) == 20, "Neptune header ABI");
_Static_assert(sizeof(struct cw_npt11_op) == 48 && offsetof(struct cw_npt11_op, a) == 20 &&
               CW_NPT11_CAP == 32 && CW_NPT11_MAX_BYTES == NPT_RING_BUFFER_MAX_SIZE &&
               sizeof(UINT) == 4 && sizeof(INT) == 4 && sizeof(DXGI_FORMAT) == 4 &&
               sizeof(D3D11_PRIMITIVE_TOPOLOGY) == 4 &&
               sizeof(npt_object_id) == 8 && sizeof(void *) == 8, "planner ABI");
_Static_assert(D3D11_COMMONSHADER_INPUT_RESOURCE_SLOT_COUNT == 128 &&
               D3D11_IA_VERTEX_INPUT_RESOURCE_SLOT_COUNT == 32 &&
               D3D11_COMMONSHADER_CONSTANT_BUFFER_API_SLOT_COUNT == 14, "binding limits");
_Static_assert(CW11_CODE(ID3D11DeviceContext, PSSetShaderResources) == 0xff004c01u &&
               CW11_CODE(ID3D11DeviceContext, DrawIndexed) == 0xff004c05u &&
               CW11_CODE(ID3D11DeviceContext, Draw) == 0xff004c06u &&
               CW11_CODE(ID3D11DeviceContext, IASetInputLayout) == 0xff004c0au &&
               CW11_CODE(ID3D11DeviceContext, DrawIndexedInstanced) == 0xff004c0du &&
               CW11_CODE(ID3D11DeviceContext, IASetPrimitiveTopology) == 0xff004c11u &&
               CW11_CODE(ID3D11DeviceContext, IASetVertexBuffers) == 0xff004c0bu &&
               CW11_CODE(ID3D11DeviceContext, IASetIndexBuffer) == 0xff004c0cu &&
               CW11_CODE(ID3D11DeviceContext1, VSSetConstantBuffers1) == 0xff005b04u &&
               CW11_CODE(ID3D11DeviceContext1, PSSetConstantBuffers1) == 0xff005b08u,
               "Neptune method IDs");

struct cw_npt11_batch {
    uint32_t next, count;
    bool enabled;
    struct cw_npt11_op ops[CW_NPT11_CAP];
};

/* Ring-thread local and emitted once, never used for scheduling. */
struct cw_npt11_totals {
    uint64_t prefixes, planned, draws, fallback;
    uint32_t peak;
    struct { uint64_t calls, bytes, ns; } upload[2][2];
};

static inline void
cw_npt11_note(struct cw_npt11_totals *s, const struct cw_npt11_batch *b, uint32_t op,
              uint64_t dispatch_ns)
{
    if (!b->next) {
        ++s->fallback;
        return;
    }
    if (b->next == 1) {
        ++s->prefixes;
        if (s->peak < b->count)
            s->peak = b->count;
    }
    ++s->planned;
    if (op == CW11_UNMAP) {
        const struct cw_npt11_op *u = &b->ops[b->next - 1];
        const unsigned mode = (u->f & NPT_MAP_ACCESS_NO_OVERWRITE) != 0;
        const unsigned large = u->e >= 65536;
        ++s->upload[mode][large].calls;
        s->upload[mode][large].bytes += u->e;
        s->upload[mode][large].ns += dispatch_ns;
    }
    if (op == CW11_CODE(ID3D11DeviceContext, DrawIndexed) ||
        op == CW11_CODE(ID3D11DeviceContext, DrawIndexedInstanced) ||
        op == CW11_CODE(ID3D11DeviceContext, Draw))
        ++s->draws;
}

static inline void
cw_npt11_finish(const struct cw_npt11_totals *s, uint32_t ctx, uint64_t id)
{
    if (s->planned)
        npt_log("CW-NPT11 ctx=%" PRIu32 " ring=%" PRIu64 " groups=%" PRIu64
                " planned=%" PRIu64 " draws=%" PRIu64 " fallback=%" PRIu64
                " peak=%" PRIu32, ctx, id, s->prefixes, s->planned, s->draws,
                s->fallback, s->peak);
    for (unsigned i = 0; i < 2; ++i)
        for (unsigned j = 0; j < 2; ++j)
            if (s->upload[i][j].calls)
                npt_log("CW-UPLOAD ctx=%" PRIu32 " ring=%" PRIu64 " mode=%s large=%u"
                        " calls=%" PRIu64 " requested=%" PRIu64 " dispatch_ns=%" PRIu64,
                        ctx, id, i ? "append" : "discard", j, s->upload[i][j].calls,
                        s->upload[i][j].bytes, s->upload[i][j].ns);
}

static inline void
cw_npt11_begin(struct cw_npt11_batch *batch, const struct npt_ring *ring,
               const uint8_t *buffer, size_t size)
{
    batch->next = batch->count = 0;
    batch->enabled = buffer == ring->cmd && size <= ring->buffer.size &&
                     size <= CW_NPT11_MAX_BYTES;
}

static inline uint64_t
cw_npt11_id(uint32_t lo, uint32_t hi)
{
    return (uint64_t)lo | ((uint64_t)hi << 32);
}

/* Preserve the generated decoder's allocation order and failure path. */
static inline UINT *
cw_npt11_scalar(struct npt_cs_decoder *dec, uint32_t value)
{
    UINT *p = npt_cs_decoder_alloc_temp_array(dec, sizeof(UINT), 1);
    if (p)
        *p = value;
    return p;
}

/* These methods are void, with no output handles and no reply. Resolve
 * self before arguments, at execution time only. A consumed miss drops this
 * call, never a following call and never another decoder's fatal error. */
#define CW11_CALL(iface, receiver, table, method, ...) do {                    \
    if (npt_cs_decoder_get_fatal(dec)) {                                      \
        npt_log(#iface "_" #method ": malformed arguments");                  \
        return;                                                               \
    }                                                                         \
    args._self = npt_cs_handle_lookup(ctx, id, receiver);                      \
    if (!args._self) {                                                        \
        (void)npt_cs_decoder_take_handle_miss(dec);                            \
        npt_log("dropping " #iface "_" #method                                \
                " on unregistered object 0x%016" PRIx64, id);                  \
        break;                                                                \
    }                                                                         \
    npt_replace_##iface##_##method##_args_handle(ctx, &args);                 \
    if (npt_cs_decoder_take_handle_miss(dec)) {                               \
        npt_log("dropping " #iface "_" #method                                \
                ": an argument handle is unknown to this context");           \
        break;                                                                \
    }                                                                         \
    PFN_##iface##_##method original = NPT_COM_VTBL_FUNC(                      \
        PFN_##iface##_##method, npt_com_vtable(args._self),                   \
        NPT_VTBL_##iface##_##method);                                         \
    if (ctx->table && ctx->table->method)                                     \
        ctx->table->method(ctx, &args, original);                             \
    else                                                                      \
        original(args._self, __VA_ARGS__);                                    \
} while (0)

#define CW11_BASE(method, ...)                                                \
    CW11_CALL(ID3D11DeviceContext, NPT_OBJECT_TYPE_ID3D11DEVICECONTEXT,        \
              id3d11devicecontext_dispatch_overrides, method, __VA_ARGS__)

/* A zero object ID inside a present one-element array still means unbind.
 * Never expose the plan itself as mutable COM argument storage. */
#define CW11_BIND(vector) do {                                                \
    args.vector = npt_cs_decoder_alloc_temp_array(dec, sizeof(void *), 1);     \
    if (args.vector)                                                          \
        args.vector[0] = npt_object_from_id(cw_npt11_id(op->b, op->c));        \
} while (0)

#define CW11_CB(method)                                                       \
    case CW11_CODE(ID3D11DeviceContext1, method): {                           \
        struct npt_command_ID3D11DeviceContext1_##method args = {             \
            .StartSlot = op->a, .NumBuffers = 1                               \
        };                                                                    \
        CW11_BIND(ppConstantBuffers);                                         \
        if (args.ppConstantBuffers && op->end - op->begin == 72) {            \
            args.pFirstConstant = cw_npt11_scalar(dec, op->d);                \
            if (args.pFirstConstant)                                          \
                args.pNumConstants = cw_npt11_scalar(dec, op->e);             \
        }                                                                     \
        CW11_CALL(ID3D11DeviceContext1, NPT_OBJECT_TYPE_ID3D11DEVICECONTEXT1,  \
                  id3d11devicecontext1_dispatch_overrides, method,             \
                  args.StartSlot, args.NumBuffers, args.ppConstantBuffers,    \
                  args.pFirstConstant, args.pNumConstants);                   \
        break;                                                                \
    }

static inline void
cw_npt11_invoke(struct npt_dispatch_context *ctx, const struct cw_npt11_op *op)
{
    struct npt_cs_decoder *dec = ctx->decoder;
    const uint64_t id = cw_npt11_id(op->self_lo, op->self_hi);
    switch (op->opcode) {
    case CW11_CODE(ID3D11DeviceContext, IASetPrimitiveTopology): {
        struct npt_command_ID3D11DeviceContext_IASetPrimitiveTopology args = {0};
        memcpy(&args.Topology, &op->a, sizeof(args.Topology));
        CW11_BASE(IASetPrimitiveTopology, args.Topology);
        break;
    }
    case CW11_CODE(ID3D11DeviceContext, IASetInputLayout): {
        struct npt_command_ID3D11DeviceContext_IASetInputLayout args = {
            .pInputLayout = npt_object_from_id(cw_npt11_id(op->a, op->b)),
        };
        CW11_BASE(IASetInputLayout, args.pInputLayout);
        break;
    }
    case CW11_CODE(ID3D11DeviceContext, Draw): {
        struct npt_command_ID3D11DeviceContext_Draw args = {
            .VertexCount = op->a, .StartVertexLocation = op->b,
        };
        CW11_BASE(Draw, args.VertexCount, args.StartVertexLocation);
        break;
    }
    case CW11_CODE(ID3D11DeviceContext, DrawIndexedInstanced): {
        struct npt_command_ID3D11DeviceContext_DrawIndexedInstanced args = {
            .IndexCountPerInstance = op->a, .InstanceCount = op->b,
            .StartIndexLocation = op->c, .StartInstanceLocation = op->e,
        };
        memcpy(&args.BaseVertexLocation, &op->d, sizeof(INT));
        CW11_BASE(DrawIndexedInstanced, args.IndexCountPerInstance, args.InstanceCount,
                  args.StartIndexLocation, args.BaseVertexLocation, args.StartInstanceLocation);
        break;
    }
    case CW11_CODE(ID3D11DeviceContext, DrawIndexed): {
        struct npt_command_ID3D11DeviceContext_DrawIndexed args = {
            .IndexCount = op->a, .StartIndexLocation = op->b
        };
        memcpy(&args.BaseVertexLocation, &op->c, sizeof(INT));
        CW11_BASE(DrawIndexed, args.IndexCount, args.StartIndexLocation, args.BaseVertexLocation);
        break;
    }
    case CW11_CODE(ID3D11DeviceContext, IASetIndexBuffer): {
        struct npt_command_ID3D11DeviceContext_IASetIndexBuffer args = {
            .pIndexBuffer = npt_object_from_id(cw_npt11_id(op->a, op->b)), .Offset = op->d
        };
        memcpy(&args.Format, &op->c, sizeof(DXGI_FORMAT));
        CW11_BASE(IASetIndexBuffer, args.pIndexBuffer, args.Format, args.Offset);
        break;
    }
    case CW11_CODE(ID3D11DeviceContext, PSSetShaderResources): {
        struct npt_command_ID3D11DeviceContext_PSSetShaderResources args = {
            .StartSlot = op->a, .NumViews = 1
        };
        CW11_BIND(ppShaderResourceViews);
        CW11_BASE(PSSetShaderResources, args.StartSlot, args.NumViews, args.ppShaderResourceViews);
        break;
    }
    case CW11_CODE(ID3D11DeviceContext, IASetVertexBuffers): {
        struct npt_command_ID3D11DeviceContext_IASetVertexBuffers args = {
            .StartSlot = op->a, .NumBuffers = 1
        };
        CW11_BIND(ppVertexBuffers);
        if (args.ppVertexBuffers)
            args.pStrides = cw_npt11_scalar(dec, op->d);
        if (args.pStrides)
            args.pOffsets = cw_npt11_scalar(dec, op->e);
        CW11_BASE(IASetVertexBuffers, args.StartSlot, args.NumBuffers,
                  args.ppVertexBuffers, args.pStrides, args.pOffsets);
        break;
    }
    CW11_CB(VSSetConstantBuffers1)
    CW11_CB(PSSetConstantBuffers1)
    default:
        npt_cs_decoder_set_fatal(dec);
        return;
    }
    npt_cs_decoder_reset_temp_pool(dec);
}

#undef CW11_CB
#undef CW11_BIND
#undef CW11_BASE
#undef CW11_CALL
#undef CW11_CODE

static inline bool
cw_npt11_dispatch_one(struct cw_npt11_batch *batch, struct npt_ring *ring,
                      bool profile, uint32_t *cmd_type, uint64_t *t0)
{
    struct npt_cs_decoder *dec = &ring->decoder;
    /* Charge planning to the first command, including unsuccessful attempts. */
    *t0 = profile ? npt_profile_now_ns() : 0;
    if (batch->next == batch->count) {
        /* A short nonempty prefix stopped at this exact fallback boundary. */
        const bool stopped = batch->count && batch->count < CW_NPT11_CAP;
        batch->count = batch->next = 0;
        const size_t left = dec->end - dec->cur;
        if (!stopped && batch->enabled && left >= 24 &&
            (dec->cur[3] == 255 || (dec->cur[3] == 0 && dec->cur[2] == 3)))
            batch->count = cw_npt11_plan_v2(dec->cur, (uint32_t)left, batch->ops);
        if (!batch->count) {
            if (profile) {
                struct npt_command_header peek;
                npt_cs_decoder_peek(dec, sizeof(peek), &peek, sizeof(peek));
                *cmd_type = peek.cmd_type;
            }
            return npt_context_dispatch_one_command(ring->context, &ring->dispatch,
                                                    dec, &ring->encoder);
        }
    }

    const struct cw_npt11_op *op = &batch->ops[batch->next++];
    *cmd_type = op->opcode;
    if (npt_cs_decoder_get_fatal(dec))
        return false;
    if (op->opcode == CW11_UNMAP) {
        /* Same synchronous resource pin, Map/copy/Unmap and result handling
         * as npt_dispatch_unmap_resource for a packet without a reply. No
         * COM event handles are looked up or unpinned for transport packets. */
        dec->cur += op->end - op->begin;
        (void)npt_resource_unmap(ring->context, cw_npt11_id(op->self_lo, op->self_hi),
                                 cw_npt11_id(op->a, op->b), op->c, op->d,
                                 op->g, op->e, op->f, 0, 0);
        return !npt_cs_decoder_get_fatal(dec);
    }
    /* Match npt_dispatch_command's command-local end and post-decode cursor.
     * No second header, argument decode, or speculative handle lookup. */
    const uint8_t *const stream_end = dec->end;
    const uint8_t *const end = dec->cur + (op->end - op->begin);
    dec->cur = dec->end = end;
    cw_npt11_invoke(&ring->dispatch, op);
    dec->cur = end;
    dec->end = stream_end;
    if (npt_cs_decoder_get_fatal(dec))
        npt_log("dispatch error for cmd_type=0x%08x", op->opcode);
    npt_event_unpin_dispatched(ring->context);
    return !npt_cs_decoder_get_fatal(dec);
}
