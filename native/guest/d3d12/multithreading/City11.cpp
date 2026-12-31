/*
The MIT License (MIT)

Copyright (c) 2015 Microsoft

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
*/

// D3D11 port of Microsoft's D3D12Multithreading SquidRoom sample.
// Preserve the unassisted animation, two passes and submission order.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <d3d11.h>
#include <dxgi1_2.h>
#include <wrl/client.h>
#include <cstddef>
#include <cstring>
#include <cwctype>
#include <initializer_list>
#include <string>
#include "DirectXMath.h"

// The generated asset table only uses these three D3D12 names.
using D3D12_INPUT_ELEMENT_DESC = D3D11_INPUT_ELEMENT_DESC;
constexpr auto D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA = D3D11_INPUT_PER_VERTEX_DATA;
constexpr UINT D3D12_REQ_MIP_LEVELS = D3D11_REQ_MIP_LEVELS;
#include "SquidRoom.h"

namespace {
using Microsoft::WRL::ComPtr;
using namespace DirectX;
using namespace SampleAssets;

constexpr UINT Width = 1280, Height = 720, Frames = 480, Ring = 3, Groups = 3;
constexpr UINT TextureCount = _countof(Textures), DrawCount = _countof(Draws);
static_assert(TextureCount == 74 && DrawCount == 1025 && StandardVertexStride == 44);
static_assert(StandardIndexFormat == DXGI_FORMAT_R32_UINT && IndexDataSize % 4 == 0);
static_assert(VertexDataSize % StandardVertexStride == 0 &&
              VertexDataOffset + VertexDataSize == IndexDataOffset);

enum Failure {
    TimerError = 10, WindowError, FactoryError, NoCandidate, DeviceError, SwapError,
    AssetError, LayoutError, BufferError, TextureError, ShaderError, PipelineError,
    DepthError, PresentError, Occluded, DrainError, Removed, Closed, Unexpected
};

void check(HRESULT hr, Failure code)
{
    if (FAILED(hr)) throw code;
}

std::wstring assetDirectory()
{
    std::wstring path(32768, L'\0');
    DWORD n = GetModuleFileNameW(nullptr, path.data(), static_cast<DWORD>(path.size()));
    if (!n || n >= path.size()) throw AssetError;
    path.resize(n);
    auto sep = path.find_last_of(L"\\/");
    if (sep == std::wstring::npos) throw AssetError;
    path.resize(sep + 1);
    return path;
}

struct Mapping {
    const BYTE *bytes = nullptr;
    Mapping(const std::wstring &path, DWORD size)
    {
        HANDLE file = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr,
                                  OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
        if (file == INVALID_HANDLE_VALUE) throw AssetError;
        LARGE_INTEGER length = {};
        HANDLE map = nullptr;
        if (GetFileSizeEx(file, &length) && length.QuadPart == size)
            map = CreateFileMappingW(file, nullptr, PAGE_READONLY, 0, 0, nullptr);
        CloseHandle(file);
        if (!map) throw AssetError;
        bytes = static_cast<const BYTE *>(MapViewOfFile(map, FILE_MAP_READ, 0, 0, size));
        CloseHandle(map);
        if (!bytes) throw AssetError;
    }
    Mapping(const Mapping &) = delete;
    Mapping &operator=(const Mapping &) = delete;
    ~Mapping() { UnmapViewOfFile(bytes); }
};

struct Light {
    XMFLOAT4 position, direction, color, falloff;
    XMFLOAT4X4 view, projection;
};

struct Constants {
    XMFLOAT4X4 model, view, projection;
    XMFLOAT4 ambient;
    UINT sampleShadow, padding[3];
    Light lights[3];
};
static_assert(sizeof(Light) == 192 && sizeof(Constants) == 800);
static_assert(offsetof(Constants, sampleShadow) == 208 && offsetof(Constants, lights) == 224);

bool candidate(const DXGI_ADAPTER_DESC1 &desc)
{
    if (desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE | DXGI_ADAPTER_FLAG_REMOTE)) return false;
    if (desc.VendorId == 0x1414 && (desc.DeviceId == 0x008c || desc.DeviceId == 0x008d ||
                                    desc.DeviceId == 0x5353)) return false;
    std::wstring name;
    for (wchar_t c : desc.Description) {
        if (!c) break;
        if (!std::iswspace(c)) name += static_cast<wchar_t>(std::towlower(c));
    }
    for (auto tag : {L"basic", L"warp", L"software", L"reference", L"llvmpipe",
                     L"softpipe", L"swiftshader", L"lavapipe", L"remotedisplay"})
        if (name.find(tag) != std::wstring::npos) return false;
    return !name.empty();
}

struct Frame {
    ComPtr<ID3D11DepthStencilView> shadow;
    ComPtr<ID3D11ShaderResourceView> shadowView;
    ComPtr<ID3D11Buffer> lightCB, sceneCB;
};

struct City {
    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> ctx;
    ComPtr<IDXGISwapChain1> swap;
    ComPtr<ID3D11RenderTargetView> color;
    ComPtr<ID3D11DepthStencilView> depth;
    ComPtr<ID3D11VertexShader> vs;
    ComPtr<ID3D11PixelShader> ps;
    ComPtr<ID3D11InputLayout> layout;
    ComPtr<ID3D11DepthStencilState> depthState;
    ComPtr<ID3D11SamplerState> wrap, clamp;
    ComPtr<ID3D11ShaderResourceView> textures[TextureCount];
    ComPtr<ID3D11Buffer> vb, ib;
    ComPtr<ID3D11Query> complete;
    Frame ring[Ring];
    Constants scene = {};

    void open(HWND window)
    {
        ComPtr<IDXGIFactory2> factory;
        check(CreateDXGIFactory1(IID_PPV_ARGS(factory.GetAddressOf())), FactoryError);
        constexpr D3D_FEATURE_LEVEL level = D3D_FEATURE_LEVEL_11_0;
        for (UINT i = 0; ; ++i) {
            ComPtr<IDXGIAdapter1> adapter;
            HRESULT hr = factory->EnumAdapters1(i, adapter.GetAddressOf());
            if (hr == DXGI_ERROR_NOT_FOUND) throw NoCandidate;
            check(hr, FactoryError);
            DXGI_ADAPTER_DESC1 desc = {};
            check(adapter->GetDesc1(&desc), FactoryError);
            if (!candidate(desc)) continue;
            D3D_FEATURE_LEVEL actual = {};
            hr = D3D11CreateDevice(adapter.Get(), D3D_DRIVER_TYPE_UNKNOWN, nullptr, 0,
                                   &level, 1, D3D11_SDK_VERSION, device.GetAddressOf(),
                                   &actual, ctx.GetAddressOf());
            if (hr != S_OK || !device.Get() || !ctx.Get() || actual != level) throw DeviceError;
            break;
        }

        DXGI_SWAP_CHAIN_DESC1 sc = {};
        sc.Width = Width;
        sc.Height = Height;
        sc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
        sc.SampleDesc.Count = 1;
        sc.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
        sc.BufferCount = Ring;
        sc.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
        check(factory->CreateSwapChainForHwnd(device.Get(), window, &sc, nullptr, nullptr,
                                              swap.GetAddressOf()), SwapError);
        check(factory->MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER), SwapError);
        ComPtr<ID3D11Texture2D> back;
        check(swap->GetBuffer(0, IID_PPV_ARGS(back.GetAddressOf())), SwapError);
        check(device->CreateRenderTargetView(back.Get(), nullptr, color.GetAddressOf()), SwapError);
    }

    void buffer(UINT size, UINT bind, ID3D11Buffer **out, const BYTE *data = nullptr)
    {
        D3D11_BUFFER_DESC desc = {};
        desc.ByteWidth = size;
        desc.BindFlags = bind;
        desc.Usage = data ? D3D11_USAGE_IMMUTABLE : D3D11_USAGE_DEFAULT;
        D3D11_SUBRESOURCE_DATA init = {data, 0, 0};
        check(device->CreateBuffer(&desc, data ? &init : nullptr, out), BufferError);
    }

    void loadAssets(const std::wstring &dir)
    {
        Mapping file(dir + DataFileName, IndexDataOffset + IndexDataSize);
        constexpr UINT indices = IndexDataSize / sizeof(UINT);
        constexpr UINT vertices = VertexDataSize / StandardVertexStride;
        UINT end = 0;
        for (const auto &draw : Draws) {
            if (draw.DiffuseTextureIndex < 0 || UINT(draw.DiffuseTextureIndex) >= TextureCount - 1 ||
                draw.IndexStart != end || !draw.IndexCount || draw.IndexCount % 3 ||
                draw.IndexCount > indices - end || draw.VertexBase >= vertices)
                throw LayoutError;
            end += draw.IndexCount;
            for (UINT i = draw.IndexStart; i < end; ++i) {
                UINT index;
                std::memcpy(&index, file.bytes + IndexDataOffset + i * sizeof(UINT), sizeof(index));
                if (index >= vertices - draw.VertexBase) throw LayoutError;
            }
        }
        if (end != indices) throw LayoutError;
        buffer(VertexDataSize, D3D11_BIND_VERTEX_BUFFER, vb.GetAddressOf(), file.bytes + VertexDataOffset);
        buffer(IndexDataSize, D3D11_BIND_INDEX_BUFFER, ib.GetAddressOf(), file.bytes + IndexDataOffset);

        for (UINT i = 0; i < TextureCount; ++i) {
            const auto &t = Textures[i];
            const auto &p = t.Data[0];
            const bool bc = t.Format == DXGI_FORMAT_BC1_UNORM;
            UINT pitch = bc ? ((t.Width + 3) / 4) * 8 : t.Width * 4;
            UINT rows = bc ? (t.Height + 3) / 4 : t.Height;
            if ((!bc && t.Format != DXGI_FORMAT_R8G8B8A8_UNORM) || t.MipLevels != 1 ||
                p.Pitch != pitch || p.Size != rows * pitch || p.Offset > VertexDataOffset ||
                p.Size > VertexDataOffset - p.Offset) throw LayoutError;
            D3D11_TEXTURE2D_DESC tex = {};
            tex.Width = t.Width;
            tex.Height = t.Height;
            tex.MipLevels = tex.ArraySize = tex.SampleDesc.Count = 1;
            tex.Format = t.Format;
            tex.Usage = D3D11_USAGE_IMMUTABLE;
            tex.BindFlags = D3D11_BIND_SHADER_RESOURCE;
            D3D11_SUBRESOURCE_DATA data = {file.bytes + p.Offset, p.Pitch, p.Size};
            ComPtr<ID3D11Texture2D> image;
            check(device->CreateTexture2D(&tex, &data, image.GetAddressOf()), TextureError);
            check(device->CreateShaderResourceView(image.Get(), nullptr, textures[i].GetAddressOf()), TextureError);
        }
    }

    void depthTarget(ID3D11DepthStencilView **out, ID3D11ShaderResourceView **read = nullptr)
    {
        D3D11_TEXTURE2D_DESC tex = {};
        tex.Width = Width;
        tex.Height = Height;
        tex.MipLevels = tex.ArraySize = tex.SampleDesc.Count = 1;
        tex.Format = read ? DXGI_FORMAT_R32_TYPELESS : DXGI_FORMAT_D32_FLOAT;
        tex.BindFlags = D3D11_BIND_DEPTH_STENCIL;
        if (read) tex.BindFlags |= D3D11_BIND_SHADER_RESOURCE;
        ComPtr<ID3D11Texture2D> image;
        check(device->CreateTexture2D(&tex, nullptr, image.GetAddressOf()), DepthError);
        D3D11_DEPTH_STENCIL_VIEW_DESC dsv = {};
        dsv.Format = DXGI_FORMAT_D32_FLOAT;
        dsv.ViewDimension = D3D11_DSV_DIMENSION_TEXTURE2D;
        check(device->CreateDepthStencilView(image.Get(), &dsv, out), DepthError);
        if (read) {
            D3D11_SHADER_RESOURCE_VIEW_DESC srv = {};
            srv.Format = DXGI_FORMAT_R32_FLOAT;
            srv.ViewDimension = D3D11_SRV_DIMENSION_TEXTURE2D;
            srv.Texture2D.MipLevels = 1;
            check(device->CreateShaderResourceView(image.Get(), &srv, read), DepthError);
        }
    }

    void pipeline(const std::wstring &dir)
    {
        constexpr UINT vsBytes = 4568, psBytes = 6888;
        Mapping vertex(dir + L"shaders_VSMain.cso", vsBytes);
        Mapping pixel(dir + L"shaders_PSMain.cso", psBytes);
        check(device->CreateVertexShader(vertex.bytes, vsBytes, nullptr, vs.GetAddressOf()), ShaderError);
        check(device->CreatePixelShader(pixel.bytes, psBytes, nullptr, ps.GetAddressOf()), ShaderError);
        check(device->CreateInputLayout(StandardVertexDescription, _countof(StandardVertexDescription),
                                        vertex.bytes, vsBytes, layout.GetAddressOf()), ShaderError);
        depthTarget(depth.GetAddressOf());
        for (auto &frame : ring) {
            depthTarget(frame.shadow.GetAddressOf(), frame.shadowView.GetAddressOf());
            buffer(sizeof(Constants), D3D11_BIND_CONSTANT_BUFFER, frame.lightCB.GetAddressOf());
            buffer(sizeof(Constants), D3D11_BIND_CONSTANT_BUFFER, frame.sceneCB.GetAddressOf());
        }

        D3D11_DEPTH_STENCIL_DESC ds = {};
        ds.DepthEnable = TRUE;
        ds.DepthWriteMask = D3D11_DEPTH_WRITE_MASK_ALL;
        ds.DepthFunc = D3D11_COMPARISON_LESS_EQUAL;
        ds.FrontFace = {D3D11_STENCIL_OP_KEEP, D3D11_STENCIL_OP_KEEP,
                        D3D11_STENCIL_OP_KEEP, D3D11_COMPARISON_ALWAYS};
        ds.BackFace = ds.FrontFace;
        check(device->CreateDepthStencilState(&ds, depthState.GetAddressOf()), PipelineError);
        D3D11_SAMPLER_DESC sampler = {};
        sampler.Filter = D3D11_FILTER_MIN_MAG_MIP_LINEAR;
        sampler.AddressU = sampler.AddressV = sampler.AddressW = D3D11_TEXTURE_ADDRESS_WRAP;
        sampler.MaxAnisotropy = 1;
        sampler.ComparisonFunc = D3D11_COMPARISON_ALWAYS;
        sampler.MaxLOD = D3D11_FLOAT32_MAX;
        check(device->CreateSamplerState(&sampler, wrap.GetAddressOf()), PipelineError);
        sampler.Filter = D3D11_FILTER_MIN_MAG_MIP_POINT;
        sampler.AddressU = sampler.AddressV = sampler.AddressW = D3D11_TEXTURE_ADDRESS_CLAMP;
        check(device->CreateSamplerState(&sampler, clamp.GetAddressOf()), PipelineError);
        D3D11_QUERY_DESC query = {D3D11_QUERY_EVENT, 0};
        check(device->CreateQuery(&query, complete.GetAddressOf()), DrainError);

        const UINT stride = StandardVertexStride, offset = 0;
        ctx->IASetInputLayout(layout.Get());
        ctx->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        ctx->IASetVertexBuffers(0, 1, vb.GetAddressOf(), &stride, &offset);
        ctx->IASetIndexBuffer(ib.Get(), StandardIndexFormat, 0);
        ctx->VSSetShader(vs.Get(), nullptr, 0);
        ID3D11SamplerState *samplers[] = {wrap.Get(), clamp.Get()};
        ctx->PSSetSamplers(0, 2, samplers);
        const D3D11_VIEWPORT viewport = {0, 0, float(Width), float(Height), 0, 1};
        ctx->RSSetViewports(1, &viewport);
        ctx->OMSetDepthStencilState(depthState.Get(), 0);
    }

    void initLights()
    {
        // Camera::Reset and Get3DViewProjMatrices, without interactive rotation.
        const XMVECTOR eye = XMVectorSet(0, 15, -30, 0);
        const XMVECTOR at = XMVectorSet(0, 8, 0, 0);
        const XMVECTOR up = XMVectorSet(0, 1, 0, 0);
        XMStoreFloat4x4(&scene.model, XMMatrixScaling(0.1f, 0.1f, 0.1f));
        XMStoreFloat4x4(&scene.view, XMMatrixTranspose(XMMatrixLookAtRH(eye, at, up)));
        XMStoreFloat4x4(&scene.projection, XMMatrixTranspose(XMMatrixPerspectiveFovRH(
            90.0f * XM_PI / 180.0f, float(Width) / Height, 0.01f, 125.0f)));
        scene.ambient = {0.1f, 0.2f, 0.3f, 1};
        scene.sampleShadow = TRUE;
        for (auto &light : scene.lights) {
            light.position = {0, 15, -30, 1};
            light.falloff = {800, 1, 0, 1};
            light.color = {0.7f, 0.7f, 0.7f, 1};
            light.projection = scene.projection;
        }
    }

    void animate(Frame &frame)
    {
        const XMVECTOR at = XMVectorSet(0, 8, 0, 0);
        const XMVECTOR up = XMVectorSet(0, 1, 0, 0);
        for (UINT i = 0; i < _countof(scene.lights); ++i) {
            auto &light = scene.lights[i];
            const float angle = (i & 1 ? -2.0f : 2.0f) * (1.0f / 90.0f);
            XMStoreFloat4(&light.position, XMVector4Transform(
                XMLoadFloat4(&light.position), XMMatrixRotationY(angle)));
            const XMVECTOR eye = XMLoadFloat4(&light.position);
            XMStoreFloat4(&light.direction, XMVector3Normalize(XMVectorSubtract(at, eye)));
            XMStoreFloat4x4(&light.view, XMMatrixTranspose(XMMatrixLookAtRH(eye, at, up)));
        }
        Constants shadow = scene;
        shadow.view = scene.lights[0].view;
        shadow.projection = scene.lights[0].projection;
        shadow.sampleShadow = FALSE;
        ctx->UpdateSubresource(frame.lightCB.Get(), 0, nullptr, &shadow, 0, 0);
        ctx->UpdateSubresource(frame.sceneCB.Get(), 0, nullptr, &scene, 0, 0);
    }

    void draw(bool shaded)
    {
        // Execute in the order of the three original command lists, not asset order.
        for (UINT group = 0; group < Groups; ++group) {
            for (UINT i = group; i < DrawCount; i += Groups) {
                const auto &d = Draws[i];
                if (shaded) {
                    // BatchLoop binds two consecutive SRVs starting at the diffuse
                    // index, even where NormalTextureIndex says otherwise.
                    const UINT k = static_cast<UINT>(d.DiffuseTextureIndex);
                    ID3D11ShaderResourceView *material[] = {textures[k].Get(), textures[k + 1].Get()};
                    ctx->PSSetShaderResources(1, 2, material);
                }
                ctx->DrawIndexed(d.IndexCount, d.IndexStart, static_cast<INT>(d.VertexBase));
            }
        }
    }

    void render(UINT number)
    {
        auto &f = ring[number % Ring];
        animate(f);
        ID3D11ShaderResourceView *unbound = nullptr;
        ctx->PSSetShaderResources(0, 1, &unbound);
        ctx->PSSetShader(nullptr, nullptr, 0);
        ctx->VSSetConstantBuffers(0, 1, f.lightCB.GetAddressOf());
        ctx->OMSetRenderTargets(0, nullptr, f.shadow.Get());
        ctx->ClearDepthStencilView(f.shadow.Get(), D3D11_CLEAR_DEPTH, 1.0f, 0);
        draw(false);

        // Rebind buffer zero after each flip; drop the shadow DSV before reading t0.
        ctx->OMSetRenderTargets(1, color.GetAddressOf(), depth.Get());
        const float black[] = {0, 0, 0, 1};
        ctx->ClearRenderTargetView(color.Get(), black);
        ctx->ClearDepthStencilView(depth.Get(), D3D11_CLEAR_DEPTH, 1.0f, 0);
        ctx->VSSetConstantBuffers(0, 1, f.sceneCB.GetAddressOf());
        ctx->PSSetConstantBuffers(0, 1, f.sceneCB.GetAddressOf());
        ctx->PSSetShader(ps.Get(), nullptr, 0);
        ctx->PSSetShaderResources(0, 1, f.shadowView.GetAddressOf());
        draw(true);

        HRESULT hr = swap->Present(1, 0);
        if (hr == DXGI_STATUS_OCCLUDED) throw Occluded;
        if (hr != S_OK) throw PresentError;
    }
};

void pump(HWND window)
{
    MSG msg;
    while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) {
        if (msg.message == WM_QUIT) throw Closed;
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if (!IsWindow(window)) throw Closed;
    if (IsIconic(window) || !IsWindowVisible(window)) throw Occluded;
}

void play(HWND window)
{
    City city;
    city.open(window);
    const auto dir = assetDirectory();
    city.loadAssets(dir);
    city.pipeline(dir);
    city.initLights();
    ShowWindow(window, SW_SHOWNORMAL);
    UpdateWindow(window);
    for (UINT frame = 0; frame < Frames; ++frame) {
        pump(window);
        city.render(frame);
    }

    // Drain once, without readback or a CPU fence in the frame loop.
    city.ctx->End(city.complete.Get());
    city.ctx->Flush();
    for (;;) {
        pump(window);
        BOOL done = FALSE;
        HRESULT hr = city.ctx->GetData(city.complete.Get(), &done, sizeof(done),
                                       D3D11_ASYNC_GETDATA_DONOTFLUSH);
        if (hr == S_OK && done) break;
        if (hr != S_FALSE) throw DrainError;
        MsgWaitForMultipleObjectsEx(0, nullptr, 2, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
    if (city.device->GetDeviceRemovedReason() != S_OK) throw Removed;
    city.ctx->ClearState();
}

LRESULT CALLBACK windowProc(HWND hwnd, UINT message, WPARAM wp, LPARAM lp)
{
    if (message == WM_DESTROY) {
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(hwnd, message, wp, lp);
}

void CALLBACK deadline(void *, BOOLEAN)
{
    TerminateProcess(GetCurrentProcess(), 124);
}
} // namespace

int WINAPI WinMain(HINSTANCE instance, HINSTANCE, LPSTR, int)
{
    HANDLE timer = nullptr;
    if (!CreateTimerQueueTimer(&timer, nullptr, deadline, nullptr, 60000, 0, WT_EXECUTEONLYONCE))
        return TimerError;
    int status = 0;
    HWND window = nullptr;
    try {
        WNDCLASSW wc = {};
        wc.hInstance = instance;
        wc.lpfnWndProc = windowProc;
        wc.lpszClassName = L"City11SquidRoom";
        wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        const DWORD style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        RECT rect = {0, 0, LONG(Width), LONG(Height)};
        if (!RegisterClassW(&wc) || !AdjustWindowRect(&rect, style, FALSE)) throw WindowError;
        window = CreateWindowExW(0, wc.lpszClassName, L"D3D11 SquidRoom - City11",
                                 style, CW_USEDEFAULT, CW_USEDEFAULT, rect.right - rect.left,
                                 rect.bottom - rect.top, nullptr, nullptr, instance, nullptr);
        if (!window) throw WindowError;
        play(window);
    } catch (Failure code) {
        status = code;
    } catch (...) {
        status = Unexpected;
    }
    if (window && IsWindow(window)) DestroyWindow(window);
    DeleteTimerQueueTimer(nullptr, timer, INVALID_HANDLE_VALUE);
    return status;
}
