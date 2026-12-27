#include <unistd.h>
#include "coast.h"
#include "neptune-protocol/npt_protocol_transport.h"

enum {
    DEV = 1, IMM, VS, PS, BACK, RTV, STAGING, CB,
    REPLIES = 101, PIXELS = 102, REPLY_BYTES = 128, MAP_BYTES = MAX_PITCH * HEIGHT,
};
#define COM(iface, method) NPT_CMD_TYPE(255, NPT_IFACE_ID_##iface, NPT_METHOD_##iface##_##method)
#define DEVICE(method) begin(COM(ID3D11Device, method), DEV)
#define CTX(method) begin(COM(ID3D11DeviceContext, method), IMM)
#define RESOURCE(op) NPT_TRANSPORT_CMD_TYPE(NPT_TRANSPORT_SUBGROUP_RESOURCE, NPT_TRANSPORT_RESOURCE_##op)

_Static_assert(NPT_PROTOCOL_WIRE_VERSION == 2 && sizeof(struct npt_command_header) == 24 &&
               sizeof(struct npt_reply_header) == 8, "NPT2 framing");
_Static_assert(sizeof(D3D11_TEXTURE2D_DESC) == 44 && sizeof(D3D11_BUFFER_DESC) == 24 &&
               sizeof(D3D11_VIEWPORT) == 24 && sizeof(levels) == 12, "inline NPT2 descriptors");

static struct npt_context *wire;
static uint8_t *reply, *pixels;
static unsigned commands, command_bytes, replies, mapped_bytes;
static unsigned shader_bytes;

/* Local Neptune SHM only. Ownership of the unlinked fd passes to the context. */
static struct npt_resource *shm(uint32_t id, size_t size)
{
    char path[] = COAST_BUILD "/tmp/npt-XXXXXX";
    int fd = mkstemp(path);
    if (fd < 0) return NULL;
    if (unlink(path) || ftruncate(fd, (off_t)size) ||
        !npt_context_import_resource(wire, id, VIRGL_RESOURCE_FD_SHM, fd, size)) {
        close(fd);
        return NULL;
    }
    return npt_context_get_resource(wire, id);
}

/* Every generated method requests a reply, even Draw. A reply-less COM call
 * can be silently dropped for a missing handle. RESOURCE_UPDATE has no reply. */
static bool dispatch(const void *packet, size_t size, size_t expected)
{
    struct npt_command_header h;
    if (size < sizeof(h) || size > MAX_CSO + 56 || expected > REPLY_BYTES) return false;
    memcpy(&h, packet, sizeof(h));
    if (h.cmd_size != size || h.reserved || (size & 3) ||
        h.cmd_flags != (expected ? NPT_CMD_FLAG_REPLY : 0) ||
        (!expected && h.cmd_type != RESOURCE(UPDATE))) return false;
    memset(reply, 0xff, REPLY_BYTES);
    npt_cs_encoder_seek_stream(&wire->encoder, 0);
    bool ok = !wire->cs_fatal_error && npt_context_submit_cmd(wire, packet, size) &&
              !wire->cs_fatal_error && wire->encoder.cur == reply + expected;
    struct npt_reply_header r;
    memcpy(&r, reply, sizeof(r));
    if (!ok || (expected && (r.cmd_type != h.cmd_type || r.cmd_return))) {
        fprintf(stderr, "npt2: command=%u type=0x%08x reply=0x%08x hr=0x%08x fatal=%d\n",
                commands, h.cmd_type, r.cmd_type, r.cmd_return, wire->cs_fatal_error);
        return false;
    }
    ++commands;
    command_bytes += (unsigned)size;
    replies += expected != 0;
    return true;
}

/* COM arguments are packed on a 4-byte grid, including 64-bit array counts.
 * No packet, id, dimension or method selector is accepted from the caller. */
static struct {
    struct npt_command_header header;
    uint8_t args[MAX_CSO + 32];
} cmd;

static void begin(uint32_t type, uint64_t id)
{
    cmd.header = (struct npt_command_header){
        .cmd_type = type, .cmd_flags = NPT_CMD_FLAG_REPLY, .object_id = id,
        .cmd_size = sizeof(cmd.header),
    };
}

static void put(const void *p, size_t n)
{
    size_t pos = cmd.header.cmd_size;
    if (pos < sizeof(cmd.header) || pos > sizeof(cmd) || n > sizeof(cmd) - pos) {
        cmd.header.cmd_size = 0;
        return;
    }
    memcpy(cmd.args + pos - sizeof(cmd.header), p, n);
    cmd.header.cmd_size += (uint32_t)n;
}

static void u32(uint32_t v) { put(&v, sizeof(v)); }
static void u64(uint64_t v) { put(&v, sizeof(v)); }

static bool send_com(size_t bytes, size_t response)
{
    return cmd.header.cmd_size == bytes && dispatch(&cmd, bytes, response);
}

static bool registered(uint64_t id, npt_object_type kind)
{
    return npt_context_lookup_object(wire, NULL, id, kind) != NULL;
}

static bool create_device(void)
{
    begin(NPT_CMD_TYPE_TOPLEVEL(2, 0), 0); /* D3D11CreateDevice */
    u64(0); u32(D3D_DRIVER_TYPE_HARDWARE); u64(0); u32(0);
    u64(ARRAY_SIZE(levels)); put(levels, sizeof(levels));
    u32(ARRAY_SIZE(levels)); u32(D3D11_SDK_VERSION); u64(DEV); u64(IMM);
    if (!send_com(92, 20) || !registered(DEV, NPT_OBJECT_TYPE_ID3D11DEVICE) ||
        !registered(IMM, NPT_OBJECT_TYPE_ID3D11DEVICECONTEXT)) return false;
    uint64_t present;
    uint32_t level;
    memcpy(&present, reply + 8, sizeof(present));
    memcpy(&level, reply + 16, sizeof(level));
    if (present != 1 || level < D3D_FEATURE_LEVEL_10_0) return false;
    printf("create=hardware hr=0x00000000 feature_level=0x%x\n", level);
    return true;
}

static bool create_shader(const struct shader *shader, bool vertex)
{
    if (vertex) DEVICE(CreateVertexShader);
    else DEVICE(CreatePixelShader);
    u64(shader->size); put(shader->data, shader->size);
    u64(shader->size); u64(0); u64(vertex ? VS : PS);
    return send_com(56 + shader->size, 8) &&
           registered(vertex ? VS : PS, vertex ? NPT_OBJECT_TYPE_ID3D11VERTEXSHADER :
                                                 NPT_OBJECT_TYPE_ID3D11PIXELSHADER);
}

static bool create_texture(bool staging)
{
    D3D11_TEXTURE2D_DESC d = texture_desc(staging);
    const uint64_t id = staging ? STAGING : BACK;
    DEVICE(CreateTexture2D);
    u64(1); put(&d, sizeof(d)); u64(0); u64(id);
    if (!send_com(92, 8) || !registered(id, NPT_OBJECT_TYPE_ID3D11TEXTURE2D)) return false;
    if (staging) return true;
    begin(COM(ID3D11Texture2D, GetDesc), BACK);
    uint64_t present = 1;
    return send_com(24, 60) && !memcmp(reply + 8, &present, sizeof(present)) &&
           !memcmp(reply + 16, &d, sizeof(d));
}

static bool start(const struct inputs *in)
{
    shader_bytes = in->vs.size + in->ps.size;
    wire = npt_context_create(1, NULL, 5, "coast");
    if (!wire) return false;
    struct npt_resource *r = shm(REPLIES, REPLY_BYTES);
    struct npt_resource *s = shm(PIXELS, MAP_BYTES);
    if (!r || !s) return false;
    reply = r->u.data;
    pixels = s->u.data;
    npt_cs_encoder_set_stream(&wire->encoder, r, 0, REPLY_BYTES);
    if (!create_device() || !create_shader(&in->vs, true) ||
        !create_shader(&in->ps, false) || !create_texture(false)) return false;
    DEVICE(CreateRenderTargetView);
    u64(BACK); u64(0); u64(RTV);
    if (!send_com(48, 8) || !registered(RTV, NPT_OBJECT_TYPE_ID3D11RENDERTARGETVIEW) ||
        !create_texture(true)) return false;
    DEVICE(CreateBuffer);
    u64(1); put(&cb_desc, sizeof(cb_desc)); u64(0); u64(CB);
    if (!send_com(72, 8) || !registered(CB, NPT_OBJECT_TYPE_ID3D11BUFFER)) return false;

    CTX(RSSetViewports);
    u32(1); u64(1); put(&viewport, sizeof(viewport));
    if (!send_com(60, 8)) return false;
    CTX(IASetPrimitiveTopology);
    u32(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    if (!send_com(28, 8)) return false;
    CTX(VSSetShader);
    u64(VS); u64(0); u32(0);
    if (!send_com(44, 8)) return false;
    CTX(PSSetShader);
    u64(PS); u64(0); u32(0);
    if (!send_com(44, 8)) return false;
    CTX(PSSetConstantBuffers);
    u32(0); u32(1); u64(1); u64(CB);
    return send_com(48, 8);
}

static bool draw(const FLOAT cb[4])
{
    /* The COM UpdateSubresource decoder has no source data. Inline the
     * complete 16-byte buffer with no box and the immediate context id 0. */
    struct {
        struct npt_cmd_resource_update update;
        FLOAT data[4];
    } update = {
        .update = {
            .header = {.cmd_type = RESOURCE(UPDATE), .object_id = CB, .cmd_size = sizeof(update)},
            .byte_size = sizeof(update.data),
        },
    };
    _Static_assert(sizeof(update) == 96 && sizeof(update.data) == 16, "NPT2 CB update");
    memcpy(update.data, cb, sizeof(update.data));
    if (!dispatch(&update, sizeof(update), 0)) return false;
    CTX(OMSetRenderTargets);
    u32(1); u64(1); u64(RTV); u64(0);
    if (!send_com(52, 8)) return false;
    CTX(ClearRenderTargetView);
    u64(RTV); u64(4); put(black, sizeof(black));
    if (!send_com(56, 8)) return false;
    CTX(Draw);
    u32(3); u32(0);
    if (!send_com(32, 8)) return false;
    CTX(OMSetRenderTargets);
    u32(0); u64(0); u64(0);
    return send_com(44, 8);
}

static bool readback(uint8_t *rgba)
{
    CTX(CopyResource);
    u64(STAGING); u64(BACK);
    if (!send_com(40, 8)) return false;
    const struct npt_cmd_map_resource map = {
        .header = {.cmd_type = RESOURCE(MAP), .cmd_flags = NPT_CMD_FLAG_REPLY, .cmd_size = sizeof(map)},
        .context_id = IMM, .resource_id = STAGING, .shmem_res_id = PIXELS,
        .access_flags = NPT_MAP_ACCESS_READ, .byte_size = MAP_BYTES, .mip_rows = HEIGHT, .mip_depth = 1,
    };
    const struct npt_cmd_unmap_resource unmap = {
        .header = {.cmd_type = RESOURCE(UNMAP), .cmd_flags = NPT_CMD_FLAG_REPLY, .cmd_size = sizeof(unmap)},
        .context_id = IMM, .resource_id = STAGING, .shmem_res_id = PIXELS, .byte_size = MAP_BYTES,
    };
    struct npt_cmd_map_resource_reply m;
    _Static_assert(sizeof(map) == 96 && sizeof(unmap) == 80 && sizeof(m) == 24, "NPT2 sync map");
    if (!dispatch(&map, sizeof(map), sizeof(m))) return false;
    memcpy(&m, reply, sizeof(m));
    bool valid = m.external_cookie == NPT_EXTERNAL_COOKIE_NONE && m.depth_pitch >= m.mapped_size &&
                 m.mapped_size <= MAP_BYTES && m.mapped_size == (size_t)m.row_pitch * HEIGHT &&
                 pack_rows(rgba, pixels, m.row_pitch, m.mapped_size);
    if (valid) mapped_bytes += m.mapped_size;
    return dispatch(&unmap, sizeof(unmap), sizeof(struct npt_cmd_unmap_resource_reply)) && valid;
}

static bool stop(void)
{
    if (!wire) return false;
    bool ok = reply && !wire->cs_fatal_error && registered(IMM, NPT_OBJECT_TYPE_ID3D11DEVICECONTEXT);
    if (ok) {
        CTX(ClearState);
        ok = send_com(24, 8);
    }
    for (unsigned id = CB; id >= DEV; --id) npt_context_release_object(wire, id);
    npt_context_destroy(wire);
    printf("wire=2 commands=%u command_bytes=%u replies=%u map_to_shm_bytes=%u\n",
           commands, command_bytes, replies, mapped_bytes);
    /* Setup including GetDesc, five calls/draw, copy/map/unmap, ClearState. */
    return ok && commands == 13 + 5 * FRAMES + 3 * SAMPLES + 1 && replies == commands - FRAMES &&
           command_bytes == 756 + shader_bytes + 280 * FRAMES + 216 * SAMPLES + 24;
}

const struct backend npt2 = {start, draw, readback, stop};
