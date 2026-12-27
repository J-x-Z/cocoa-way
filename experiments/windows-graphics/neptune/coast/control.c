#include "coast.h"

#define METHOD(obj, name) NPT_COM_VTBL_FUNC(PFN_##name, npt_com_vtable(obj), NPT_VTBL_##name)
#define DEVICE(name, ...) METHOD(device, ID3D11Device_##name)(device, __VA_ARGS__)
#define CTX(name, ...) METHOD(ctx, ID3D11DeviceContext_##name)(ctx, ##__VA_ARGS__)
#define CREATE(dst, call) do { \
    HRESULT status = (call); \
    if (status || !(dst)) { \
        fprintf(stderr, "control: create %s hr=0x%08x\n", #dst, (unsigned)status); \
        return false; \
    } \
} while (0)

_Static_assert(NPT_VTBL_ID3D11DeviceContext_Draw * sizeof(void *) == 0x68, "D3D11 Draw ABI");
static ID3D11Device *device;
static ID3D11DeviceContext *ctx;
static ID3D11Texture2D *back, *staging;
static ID3D11RenderTargetView *target;
static ID3D11VertexShader *vs;
static ID3D11PixelShader *ps;
static ID3D11Buffer *constants;

static bool start(const struct inputs *in)
{
    D3D_FEATURE_LEVEL level = 0;
    CREATE(device, npt_renderer_get_library()->pfn_D3D11CreateDevice(
        NULL, D3D_DRIVER_TYPE_HARDWARE, 0, 0, levels, ARRAY_SIZE(levels),
        D3D11_SDK_VERSION, &device, &level, &ctx));
    if (!ctx || level < D3D_FEATURE_LEVEL_10_0) return false;
    printf("create=hardware hr=0x00000000 feature_level=0x%x\n", (unsigned)level);
    CREATE(vs, DEVICE(CreateVertexShader, in->vs.data, in->vs.size, NULL, &vs));
    CREATE(ps, DEVICE(CreatePixelShader, in->ps.data, in->ps.size, NULL, &ps));

    D3D11_TEXTURE2D_DESC d = texture_desc(false);
    CREATE(back, DEVICE(CreateTexture2D, &d, NULL, &back));
    METHOD(back, ID3D11Texture2D_GetDesc)(back, &d);
    if (d.Width != WIDTH || d.Height != HEIGHT || d.Format != DXGI_FORMAT_R8G8B8A8_UNORM ||
        d.SampleDesc.Count != 1) return false;
    CREATE(target, DEVICE(CreateRenderTargetView, (ID3D11Resource *)back, NULL, &target));
    d = texture_desc(true);
    CREATE(staging, DEVICE(CreateTexture2D, &d, NULL, &staging));
    CREATE(constants, DEVICE(CreateBuffer, &cb_desc, NULL, &constants));
    CTX(RSSetViewports, 1, &viewport);
    CTX(IASetPrimitiveTopology, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    CTX(VSSetShader, vs, NULL, 0);
    CTX(PSSetShader, ps, NULL, 0);
    CTX(PSSetConstantBuffers, 0, 1, &constants);
    return true;
}

static bool draw(const FLOAT cb[4])
{
    CTX(UpdateSubresource, (ID3D11Resource *)constants, 0, NULL, cb, 0, 0);
    CTX(OMSetRenderTargets, 1, &target, NULL);
    CTX(ClearRenderTargetView, target, black);
    CTX(Draw, 3, 0);
    CTX(OMSetRenderTargets, 0, NULL, NULL);
    return true;
}

static bool readback(uint8_t *rgba)
{
    ID3D11Resource *dst = (ID3D11Resource *)staging;
    D3D11_MAPPED_SUBRESOURCE map = {0};
    CTX(CopyResource, dst, (ID3D11Resource *)back);
    HRESULT hr = CTX(Map, dst, 0, D3D11_MAP_READ, 0, &map);
    if (hr) {
        fprintf(stderr, "control: Map hr=0x%08x\n", (unsigned)hr);
        return false;
    }
    bool ok = pack_rows(rgba, map.pData, map.RowPitch, map.DepthPitch);
    CTX(Unmap, dst, 0);
    return ok;
}

static bool stop(void)
{
    if (ctx) CTX(ClearState);
    void *refs[] = {constants, ps, vs, staging, target, back, ctx, device};
    for (size_t i = 0; i < ARRAY_SIZE(refs); ++i)
        if (refs[i]) npt_com_release(refs[i]);
    return true;
}

const struct backend control = {start, draw, readback, stop};
