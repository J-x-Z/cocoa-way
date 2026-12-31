#include <stdio.h>
#include "npt_library.h"
#include "npt_com.h"
#include "npt_context.h"
#include "neptune_hw.h"
#include "neptune-protocol/npt_protocol_defs.h"
#include "neptune-protocol/npt_protocol_transport.h"
#include "drm-uapi/virtgpu_drm.h"

#define METHOD(obj, name) NPT_COM_VTBL_FUNC(PFN_##name, npt_com_vtable(obj), NPT_VTBL_##name)
enum {
    WIDTH = 37, HEIGHT = 19, IMMEDIATE_ID = 1, RTV_ID = 2, TARGET_ID = 3, STAGING_ID = 4,
    SRC_X = 3, SRC_Y = 5, DST_X = 11, DST_Y = 2, COPY_W = 17, COPY_H = 9,
    UPDATE_X = 5, UPDATE_Y = 6, UPDATE_W = 13, UPDATE_H = 7, UPDATE_PITCH = UPDATE_W * 4 + 12,
    SOURCE_PITCH = WIDTH * 4 + 12, PAD = 0xa5,
    CLEAR_BYTES = 56, COPY_BYTES = 92, UPDATE_BYTES = 528,
};

static FILE *report;
static uint8_t submitted[CLEAR_BYTES + COPY_BYTES + UPDATE_BYTES];
static size_t submitted_size;

/* Snapshot the three local commands in submission order. Never replay input. */
static bool submit_fixture(struct npt_context *ctx, const void *cmd, size_t size, size_t offset)
{
    if (offset != submitted_size || size > sizeof(submitted) - submitted_size) return false;
    memcpy(submitted + offset, cmd, size);
    submitted_size += size;
    return npt_context_submit_cmd(ctx, cmd, size) && !ctx->cs_fatal_error;
}

static bool wire_clear(struct npt_context *ctx, const FLOAT rgba[4])
{
    /* Wire v2: generated ClearRenderTargetView decoder reads a view ID,
       a uint64_t array count and four floats. No host pointers on the wire. */
    struct {
        struct npt_command_header header;
        uint64_t view, count;
        FLOAT color[4];
    } cmd = {
        .header = {
            .cmd_type = NPT_CMD_TYPE(255, NPT_IFACE_ID_ID3D11DeviceContext,
                                    NPT_METHOD_ID3D11DeviceContext_ClearRenderTargetView),
            .object_id = IMMEDIATE_ID, .cmd_size = sizeof(cmd),
        },
        .view = RTV_ID, .count = 4,
    };
    _Static_assert(NPT_PROTOCOL_WIRE_VERSION == 2 && sizeof(cmd.header) == 24 &&
                   sizeof(cmd) == CLEAR_BYTES, "Neptune clear layout");
    memcpy(cmd.color, rgba, sizeof(cmd.color));
    return submit_fixture(ctx, &cmd, sizeof(cmd), 0);
}

static bool wire_copy(struct npt_context *ctx)
{
    /* Wire v2 puts the 64-bit presence count immediately after SrcSubresource
       at byte 60, with no alignment gap before it or padding after the box. */
    struct __attribute__((packed)) {
        struct npt_command_header header;
        uint64_t dst;
        uint32_t dst_subresource, x, y, z;
        uint64_t src;
        uint32_t src_subresource;
        uint64_t box_present;
        D3D11_BOX box;
    } cmd = {
        .header = {
            .cmd_type = NPT_CMD_TYPE(255, NPT_IFACE_ID_ID3D11DeviceContext,
                                    NPT_METHOD_ID3D11DeviceContext_CopySubresourceRegion),
            .object_id = IMMEDIATE_ID, .cmd_size = sizeof(cmd),
        },
        .dst = STAGING_ID, .x = DST_X, .y = DST_Y, .src = TARGET_ID, .box_present = 1,
        .box = {SRC_X, SRC_Y, 0, SRC_X + COPY_W, SRC_Y + COPY_H, 1},
    };
    _Static_assert(sizeof(cmd) == COPY_BYTES, "Neptune region copy layout");
    return submit_fixture(ctx, &cmd, sizeof(cmd), CLEAR_BYTES);
}

static bool wire_update(struct npt_context *ctx, uint8_t reference[][SOURCE_PITCH])
{
    /* The generated COM decoder cannot marshal pSrcData. Wire v2 uses
       RESOURCE_UPDATE with inline bytes and context_id 0 for immediate. */
    struct {
        struct npt_cmd_resource_update update;
        uint8_t pixels[UPDATE_H][UPDATE_PITCH];
    } cmd = {
        .update = {
            .header = {
                .cmd_type = NPT_TRANSPORT_CMD_TYPE(NPT_TRANSPORT_SUBGROUP_RESOURCE,
                                                   NPT_TRANSPORT_RESOURCE_UPDATE),
                .object_id = TARGET_ID, .cmd_size = sizeof(cmd),
            },
            .row_pitch = UPDATE_PITCH, .depth_pitch = sizeof(cmd.pixels),
            .byte_size = sizeof(cmd.pixels), .has_box = 1,
            .box_left = UPDATE_X, .box_top = UPDATE_Y, .box_front = 0,
            .box_right = UPDATE_X + UPDATE_W, .box_bottom = UPDATE_Y + UPDATE_H, .box_back = 1,
        },
    };
    _Static_assert(sizeof(cmd.update) == 80 && sizeof(cmd) == UPDATE_BYTES &&
                   sizeof(cmd) == 80 + sizeof(cmd.pixels), "Neptune update layout");
    _Static_assert(UPDATE_X > 0 && UPDATE_X + UPDATE_W < WIDTH &&
                   UPDATE_Y > 0 && UPDATE_Y + UPDATE_H < HEIGHT, "Require a surrounding border");
    memset(cmd.pixels, 0xe7, sizeof(cmd.pixels));
    for (unsigned y = 0; y < UPDATE_H; ++y) {
        for (unsigned x = 0; x < UPDATE_W; ++x) {
            uint8_t *p = cmd.pixels[y] + 4 * x;
            p[0] = 192 + x;
            p[1] = 96 + y;
            p[2] = 11 * x + 5 * y;
            p[3] = 128 - x - y;
        }
        memcpy(reference[UPDATE_Y + y] + 4 * UPDATE_X, cmd.pixels[y], UPDATE_W * 4);
    }
    return submit_fixture(ctx, &cmd, sizeof(cmd), CLEAR_BYTES + COPY_BYTES);
}

static bool check_pixels(const D3D11_MAPPED_SUBRESOURCE *map,
                         const uint8_t reference[][SOURCE_PITCH], bool check_padding)
{
    /* Require actual padding on this DXMT fixture, not just stride-aware code. */
    if (!map->pData || map->RowPitch <= WIDTH * 4 ||
        map->DepthPitch < (size_t)map->RowPitch * HEIGHT) {
        fprintf(stderr, "Expected padded staging rows: row=%u depth=%u\n",
                map->RowPitch, map->DepthPitch);
        return false;
    }
    for (unsigned y = 0; y < HEIGHT; ++y) {
        const uint8_t *row = (const uint8_t *)map->pData + (size_t)y * map->RowPitch;
        for (unsigned x = 0; x < WIDTH; ++x) {
            const uint8_t *p = row + 4 * x;
            const uint8_t *expected = reference[y] + 4 * x;
            if (memcmp(p, expected, 4)) {
                fprintf(stderr, "Pixel (%u,%u): got %02x%02x%02x%02x expected %02x%02x%02x%02x\n",
                        x, y, p[0], p[1], p[2], p[3], expected[0], expected[1], expected[2], expected[3]);
                return false;
            }
        }
        if (check_padding) {
            for (unsigned i = WIDTH * 4; i < map->RowPitch; ++i) {
                if (row[i] != PAD) {
                    fprintf(stderr, "Staging padding changed at row %u byte %u: %02x\n", y, i, row[i]);
                    return false;
                }
            }
        }
    }
    return true;
}

static bool texture_probe(ID3D11Device *device, ID3D11DeviceContext *immediate)
{
    D3D11_TEXTURE2D_DESC desc = {
        .Width = WIDTH, .Height = HEIGHT, .MipLevels = 1, .ArraySize = 1,
        .Format = DXGI_FORMAT_R8G8B8A8_UNORM, .SampleDesc = {1, 0},
        .Usage = D3D11_USAGE_DEFAULT, .BindFlags = D3D11_BIND_RENDER_TARGET,
    };
    ID3D11Texture2D *target = NULL, *staging = NULL;
    ID3D11RenderTargetView *view = NULL;
    struct npt_context *wire = NULL;
    bool ok = false;
    PFN_ID3D11Device_CreateTexture2D create = METHOD(device, ID3D11Device_CreateTexture2D);
    const char *step = "create target";
    HRESULT hr = create(device, &desc, NULL, &target);
    if (hr || !target) goto out;
    step = "create view";
    hr = METHOD(device, ID3D11Device_CreateRenderTargetView)(
        device, (ID3D11Resource *)target, NULL, &view);
    if (hr || !view) goto out;
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ | D3D11_CPU_ACCESS_WRITE;
    step = "create staging";
    hr = create(device, &desc, NULL, &staging);
    if (hr || !staging) goto out;

    /* Keep the original renderer context test. A separate local decoder
       borrows the COM references until they are unregistered below. */
    step = "create local decoder";
    wire = npt_context_create(2, NULL, 5, "clear");
    if (!wire) goto out;
    npt_context_register_object(wire, IMMEDIATE_ID, immediate, NPT_OBJECT_TYPE_ID3D11DEVICECONTEXT);
    npt_context_register_object(wire, RTV_ID, view, NPT_OBJECT_TYPE_ID3D11RENDERTARGETVIEW);
    npt_context_register_object(wire, TARGET_ID, target, NPT_OBJECT_TYPE_ID3D11TEXTURE2D);
    npt_context_register_object(wire, STAGING_ID, staging, NPT_OBJECT_TYPE_ID3D11TEXTURE2D);

    static const uint8_t colors[][4] = {
        {17, 83, 199, 255}, {0, 255, 0, 0}, {17, 83, 199, 255}, {255, 35, 73, 128},
    };
    ID3D11Resource *src = (ID3D11Resource *)target, *dst = (ID3D11Resource *)staging;
    const size_t last = sizeof(colors) / sizeof(colors[0]) - 1;
    UINT pitch = 0;
    uint8_t expected[HEIGHT][SOURCE_PITCH];
    for (size_t i = 0; i <= last; ++i) {
        const uint8_t *rgba = colors[i];
        FLOAT color[4];
        for (unsigned c = 0; c < 4; ++c) color[c] = rgba[c] / 255.0f;
        /* Repeat the first color only after a different clear: a dropped
           reply-less command must not pass by reading the previous pixels. */
        if (i == 2) {
            step = "Neptune wire clear";
            if (!wire_clear(wire, color)) goto out;
        } else {
            METHOD(immediate, ID3D11DeviceContext_ClearRenderTargetView)(immediate, view, color);
        }
        METHOD(immediate, ID3D11DeviceContext_CopyResource)(immediate, dst, src);
        D3D11_MAPPED_SUBRESOURCE map = {0};
        step = "map staging";
        hr = METHOD(immediate, ID3D11DeviceContext_Map)(
            immediate, dst, 0, i == last ? D3D11_MAP_READ_WRITE : D3D11_MAP_READ, 0, &map);
        if (hr) goto out;
        step = "validate staging";
        for (unsigned y = 0; y < HEIGHT; ++y)
            for (unsigned x = 0; x < WIDTH; ++x)
                memcpy(expected[y] + 4 * x, rgba, 4);
        bool match = check_pixels(&map, expected, false);
        if (match && i == last) {
            /* Preserve the verified clear as the border and mark every row tail. */
            pitch = map.RowPitch;
            for (unsigned y = 0; y < HEIGHT; ++y)
                memset((uint8_t *)map.pData + (size_t)y * pitch + WIDTH * 4, PAD, pitch - WIDTH * 4);
        }
        METHOD(immediate, ID3D11DeviceContext_Unmap)(immediate, dst, 0);
        if (!match) goto out;
        fprintf(report, "clear=%s rgba=%02x%02x%02x%02x size=%dx%d row_pitch=%u pixels=%d\n",
               i == 2 ? "wire" : "direct", rgba[0], rgba[1], rgba[2], rgba[3],
               WIDTH, HEIGHT, map.RowPitch, WIDTH * HEIGHT);
    }

    /* Do not do a full readback until the region copy has been checked. */
    uint8_t source[HEIGHT][SOURCE_PITCH];
    memset(source, 0xcd, sizeof(source));
    for (unsigned y = 0; y < HEIGHT; ++y) {
        for (unsigned x = 0; x < WIDTH; ++x) {
            uint8_t *p = source[y] + 4 * x;
            p[0] = x;
            p[1] = y;
            p[2] = 3 * x + 7 * y;
            p[3] = 255 - x - y;
        }
    }
    METHOD(immediate, ID3D11DeviceContext_UpdateSubresource)(
        immediate, src, 0, NULL, source, SOURCE_PITCH, sizeof(source));
    step = "Neptune wire CopySubresourceRegion";
    if (!wire_copy(wire)) goto out;
    D3D11_MAPPED_SUBRESOURCE result = {0};
    step = "map region copy";
    hr = METHOD(immediate, ID3D11DeviceContext_Map)(immediate, dst, 0, D3D11_MAP_READ, 0, &result);
    if (hr) goto out;
    step = "validate region copy";
    for (unsigned y = 0; y < COPY_H; ++y)
        memcpy(expected[DST_Y + y] + 4 * DST_X, source[SRC_Y + y] + 4 * SRC_X, COPY_W * 4);
    bool copied = result.RowPitch == pitch && check_pixels(&result, expected, true);
    METHOD(immediate, ID3D11DeviceContext_Unmap)(immediate, dst, 0);
    if (!copied) goto out;
    fprintf(report, "copy=wire src=(%d,%d) dst=(%d,%d) size=%dx%d upload_pitch=%d row_pitch=%u "
           "copied=%d outside=%d padding_bytes=%u\n",
           SRC_X, SRC_Y, DST_X, DST_Y, COPY_W, COPY_H, SOURCE_PITCH, pitch,
           COPY_W * COPY_H, WIDTH * HEIGHT - COPY_W * COPY_H, (pitch - WIDTH * 4) * HEIGHT);

    /* The target still holds the unshifted pattern. Read back all of it to
       catch dropped updates, a wrong box origin, and writes past any edge. */
    step = "Neptune wire UpdateSubresource";
    if (!wire_update(wire, source)) goto out;
    METHOD(immediate, ID3D11DeviceContext_CopyResource)(immediate, dst, src);
    D3D11_MAPPED_SUBRESOURCE updated = {0};
    step = "map updated texture";
    hr = METHOD(immediate, ID3D11DeviceContext_Map)(immediate, dst, 0, D3D11_MAP_READ, 0, &updated);
    if (hr) goto out;
    step = "validate updated texture";
    ok = updated.RowPitch == pitch && check_pixels(&updated, source, true);
    METHOD(immediate, ID3D11DeviceContext_Unmap)(immediate, dst, 0);
    if (ok)
        fprintf(report, "update=wire dst=(%d,%d) size=%dx%d upload_pitch=%d payload_bytes=%d row_pitch=%u "
               "updated=%d outside=%d padding_bytes=%u\n",
               UPDATE_X, UPDATE_Y, UPDATE_W, UPDATE_H, UPDATE_PITCH, UPDATE_PITCH * UPDATE_H, pitch,
               UPDATE_W * UPDATE_H, WIDTH * HEIGHT - UPDATE_W * UPDATE_H, (pitch - WIDTH * 4) * HEIGHT);
out:
    if (!ok) fprintf(stderr, "%s failed (last HRESULT=0x%08x)\n", step, (unsigned)hr);
    if (wire) {
        npt_context_unregister_object(wire, STAGING_ID);
        npt_context_unregister_object(wire, TARGET_ID);
        npt_context_unregister_object(wire, RTV_ID);
        npt_context_unregister_object(wire, IMMEDIATE_ID);
        npt_context_destroy(wire);
    }
    if (staging) npt_com_release(staging);
    if (view) npt_com_release(view);
    if (target) npt_com_release(target);
    return ok;
}

static int probe(void)
{
    /* npt_renderer_init succeeds even when npt_library_init failed. */
    struct npt_d3d_library *lib = npt_renderer_get_library();
    if (!lib || lib->backend != NPT_BACKEND_DXMT || !lib->d3d11_module ||
        lib->d3d11_module != lib->dxgi_module || !lib->pfn_CreateDXGIFactory1 ||
        !lib->pfn_D3D11CreateDevice || !lib->pfn_event_create ||
        !lib->pfn_event_close || !lib->pfn_event_dup_fd) {
        fprintf(stderr, "Neptune initialized without a usable DXMT backend\n");
        return 3;
    }
    struct virgl_renderer_capset_neptune caps = {0};
    if (npt_get_capset(&caps, 0) != sizeof(caps) ||
        caps.wire_format_version != NPT_PROTOCOL_WIRE_VERSION ||
        !npt_renderer_create_context(1, VIRTGPU_DRM_CAPSET_NEPTUNE, 5, "probe")) {
        fprintf(stderr, "Neptune capset or context creation failed\n");
        return 4;
    }

    ID3D11Device *device = NULL;
    ID3D11DeviceContext *immediate = NULL;
    D3D_FEATURE_LEVEL requested = D3D_FEATURE_LEVEL_11_0, level = 0;
    const UINT sdk_version = 7; /* D3D11_SDK_VERSION */
    HRESULT hr = lib->pfn_D3D11CreateDevice(NULL, D3D_DRIVER_TYPE_HARDWARE, 0,
        0, &requested, 1, sdk_version, &device, &level, &immediate);
    int ok = hr == 0 && device && immediate && level == requested;
    fprintf(report, "backend=dxmt abi=%u wire=%u caps=0x%x context=1 "
           "D3D11CreateDevice=0x%08x feature_level=0x%x device=%d immediate=%d\n",
           DXN_ABI_VERSION, caps.wire_format_version, caps.caps_flags,
           (unsigned)hr, (unsigned)level, !!device, !!immediate);
    int result = !ok ? 5 : (texture_probe(device, immediate) ? 0 : 6);
    if (immediate) npt_com_release(immediate);
    if (device) npt_com_release(device);
    npt_renderer_destroy_context(1);
    return result;
}

int main(int argc, char **argv)
{
    if (argc != 2) return 1;
    bool emit = !strcmp(argv[1], "--emit");
    if (!emit && strcmp(argv[1], "--control") && strcmp(argv[1], "--dxmt")) return 1;
    report = emit ? stderr : stdout;
    const char *path = !strcmp(argv[1], "--control") ? LAB_PATH "/absent.dylib"
        : LAB_PATH "/dxmt-build/src/dxmt-native/libdxmt-native.dylib";
    if (setenv("NPT_BACKEND", "dxmt", 1) ||
        setenv("NPT_D3D11_LIBRARY_PATH", path, 1) ||
        setenv("NPT_DXGI_LIBRARY_PATH", path, 1) ||
        setenv("NPT_D3D12_LIBRARY_PATH", path, 1)) return 1;
    @autoreleasepool {
        if (!npt_renderer_init(0, NULL)) return 2;
        int result = probe();
        npt_renderer_fini();
        if (!result && emit &&
            (submitted_size != sizeof(submitted) ||
             fwrite(submitted, 1, sizeof(submitted), stdout) != sizeof(submitted) ||
             fflush(stdout))) return 7;
        return result;
    }
}
