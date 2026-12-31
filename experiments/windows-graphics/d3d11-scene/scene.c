#define WIN32_LEAN_AND_MEAN
#define COBJMACROS
#define _WIN32_WINNT 0x0a00
#include <windows.h>
#include <shellapi.h>
#include <initguid.h>
#include <d3d11.h>
#include <d3dcompiler.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <stddef.h>

#if defined(__aarch64__)
#define ARCH "arm64"
#elif defined(__x86_64__)
#define ARCH "x86_64"
#else
#error Unsupported target
#endif

enum { WIDTH = 960, HEIGHT = 540, PERIOD = 960, MAX_FRAMES = 100000 };
static_assert(offsetof(ID3D11DeviceContextVtbl, Draw) == 0x68);
static_assert(offsetof(IDXGISwapChainVtbl, Present) == 0x40);
static const unsigned char shader[] = {
#embed "scene.hlsl"
};
static const wchar_t title[] = L"Coast / D3D11";
static unsigned frames = 600, sync_interval = 1, sample_every, offscreen;
static enum { AUTO, HARDWARE, WARP } driver;
static const char *requests[] = {"auto", "hardware", "warp"};
static HWND window;
static IDXGISwapChain *chain;
static ID3D11Device *device;
static ID3D11DeviceContext *ctx;
static ID3D11Texture2D *back, *staging;
static ID3D11RenderTargetView *target;
static ID3D11VertexShader *vs;
static ID3D11PixelShader *ps;
static ID3D11Buffer *constants;

// Use the system UCRT directly; no MinGW startup library or user DLLs.
static int io_error;
__attribute__((format(printf, 1, 2)))
static void out(const char *format, ...) {
    va_list args;
    va_start(args, format);
    if (__stdio_common_vfprintf(0, stdout, format, NULL, args) < 0) io_error = 1;
    va_end(args);
}

#define DROP(p) do { if (p) { IUnknown_Release((IUnknown *)(p)); (p) = NULL; } } while (0)
#define CHECK(call) do { HRESULT status = (call); if (FAILED(status)) { \
    out("error=%s hr=0x%08lx\n", #call, (unsigned long)status); return 0; } } while (0)

static int number(const wchar_t *s, unsigned *dst) {
    unsigned n = 0;
    if (!*s) return 0;
    for (; *s; ++s) {
        if (*s < L'0' || *s > L'9') return 0;
        n = n * 10 + (*s - L'0');
        if (n > MAX_FRAMES) return 0;
    }
    *dst = n;
    return 1;
}

static int options(int argc, wchar_t **argv) {
    for (int i = 1; i < argc; i += 2) {
        if (i + 1 == argc) return 0;
        const wchar_t *key = argv[i], *v = argv[i + 1];
        if (!wcscmp(key, L"--frames")) {
            if (!number(v, &frames) || !frames) return 0;
        } else if (!wcscmp(key, L"--sync")) {
            if (!number(v, &sync_interval) || sync_interval > 1) return 0;
        } else if (!wcscmp(key, L"--sample-every")) {
            if (!number(v, &sample_every)) return 0;
        } else if (!wcscmp(key, L"--offscreen")) {
            if (!number(v, &offscreen) || offscreen > 1) return 0;
        } else if (!wcscmp(key, L"--driver")) {
            if (!wcscmp(v, L"hardware")) driver = HARDWARE;
            else if (!wcscmp(v, L"warp")) driver = WARP;
            else if (!wcscmp(v, L"auto")) driver = AUTO;
            else return 0;
        } else return 0;
    }
    return !offscreen || (sample_every && !sync_interval);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM key, LPARAM data) {
    if (msg == WM_CLOSE || (msg == WM_KEYDOWN && key == VK_ESCAPE)) {
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(hwnd, msg, key, data);
}

static int make_window(void) {
    HINSTANCE instance = GetModuleHandleW(NULL);
    WNDCLASSW wc = {.lpfnWndProc = proc, .hInstance = instance, .lpszClassName = title,
                    .hCursor = LoadCursorW(NULL, MAKEINTRESOURCEW(32512))};
    DWORD style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    RECT r = {0, 0, WIDTH, HEIGHT};
    SetProcessDPIAware();
    if (!RegisterClassW(&wc) || !AdjustWindowRect(&r, style, FALSE)) return 0;
    window = CreateWindowExW(WS_EX_NOACTIVATE, title, title, style, CW_USEDEFAULT, CW_USEDEFAULT,
                            r.right - r.left, r.bottom - r.top, NULL, NULL, instance, NULL);
    return window != NULL;
}

static HRESULT adapter_info(DXGI_ADAPTER_DESC1 *desc, LARGE_INTEGER *version, HRESULT *version_hr) {
    IDXGIDevice *dx = NULL;
    IDXGIAdapter *base = NULL;
    IDXGIAdapter1 *adapter = NULL;
    HRESULT hr = ID3D11Device_QueryInterface(device, &IID_IDXGIDevice, (void **)&dx);
    if (SUCCEEDED(hr)) hr = IDXGIDevice_GetAdapter(dx, &base);
    if (SUCCEEDED(hr)) hr = IDXGIAdapter_QueryInterface(base, &IID_IDXGIAdapter1, (void **)&adapter);
    if (SUCCEEDED(hr)) hr = IDXGIAdapter1_GetDesc1(adapter, desc);
    if (SUCCEEDED(hr)) *version_hr = IDXGIAdapter1_CheckInterfaceSupport(adapter, &IID_IDXGIDevice, version);
    DROP(adapter);
    DROP(base);
    DROP(dx);
    return hr;
}

static int create_device(void) {
    DXGI_SWAP_CHAIN_DESC sc = {
        .BufferDesc = {.Width = WIDTH, .Height = HEIGHT, .Format = DXGI_FORMAT_R8G8B8A8_UNORM},
        .SampleDesc.Count = 1, .BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT,
        .BufferCount = 2, .OutputWindow = window, .Windowed = TRUE,
        .SwapEffect = DXGI_SWAP_EFFECT_DISCARD
    };
    D3D_FEATURE_LEVEL levels[] = {D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0};
    D3D_FEATURE_LEVEL level;
    int warp = driver == WARP, fallback = 0;
    for (;;) {
        D3D_DRIVER_TYPE type = warp ? D3D_DRIVER_TYPE_WARP : D3D_DRIVER_TYPE_HARDWARE;
        HRESULT hr = offscreen
            ? D3D11CreateDevice(NULL, type, NULL, 0, levels, ARRAYSIZE(levels),
                D3D11_SDK_VERSION, &device, &level, &ctx)
            : D3D11CreateDeviceAndSwapChain(NULL, type, NULL, 0, levels, ARRAYSIZE(levels),
                D3D11_SDK_VERSION, &sc, &chain, &device, &level, &ctx);
        out("create=%s hr=0x%08lx\n", warp ? "warp" : "hardware", (unsigned long)hr);
        if (SUCCEEDED(hr)) break;
        if (warp || driver != AUTO) return 0;
        DROP(chain);
        DROP(ctx);
        DROP(device);
        warp = fallback = 1;
    }

    DXGI_ADAPTER_DESC1 d;
    LARGE_INTEGER version = {0};
    HRESULT vhr = E_FAIL;
    CHECK(adapter_info(&d, &version, &vhr));
    char name[512] = {0};
    WideCharToMultiByte(CP_UTF8, 0, d.Description, -1, name, sizeof(name), NULL, NULL);
    int flag = !!(d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE);
    const wchar_t *hints[] = {L"llvmpipe", L"lavapipe", L"softpipe", L"SwiftShader",
                              L"Basic Render", L"Basic Display", L"Software Rasterizer", L"WARP"};
    int hint = d.VendorId == 0x1414 && d.DeviceId == 0x8c;
    for (unsigned i = 0; i < ARRAYSIZE(hints); ++i)
        if (FindStringOrdinal(FIND_FROMSTART, d.Description, -1, hints[i], -1, TRUE) >= 0) hint = 1;
    out("adapter=\"%s\" vendor=%04x device=%04x luid=%08lx%08lx flags=0x%x feature_level=0x%x\n",
        name, d.VendorId, d.DeviceId, (unsigned long)d.AdapterLuid.HighPart, d.AdapterLuid.LowPart,
        d.Flags, (unsigned)level);
    out("driver=%s warp_fallback=%d dxgi_software=%d software_hint=%d software=%s ",
        warp ? "warp" : "hardware", fallback, flag, hint,
        warp || flag ? "yes" : hint ? "suspected" : "not_reported");
    if (vhr == S_OK && version.QuadPart)
        out("dxgi_driver_version=%lu.%lu.%lu.%lu\n", (unsigned long)version.HighPart >> 16,
            version.HighPart & 65535UL, version.LowPart >> 16, version.LowPart & 65535UL);
    else out("dxgi_driver_version=unknown version_hr=0x%08lx\n", (unsigned long)vhr);
    if (driver == HARDWARE && (flag || hint)) {
        out("error=software_adapter_rejected\n");
        return 0;
    }
    return 1;
}

static HRESULT make_shader(int vertex) {
    ID3DBlob *code = NULL, *errors = NULL;
    const char *profile = vertex ? "vs_4_0" : "ps_4_0";
    LARGE_INTEGER before, after, frequency;
    if (!QueryPerformanceFrequency(&frequency) || !QueryPerformanceCounter(&before)) return E_FAIL;
    HRESULT hr = D3DCompile(shader, sizeof(shader), "scene.hlsl", NULL, NULL,
        vertex ? "vs_main" : "ps_main", profile,
        D3DCOMPILE_ENABLE_STRICTNESS | D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &code, &errors);
    if (QueryPerformanceCounter(&after))
        out("compile=%s hr=0x%08lx us=%.3f\n", profile, (unsigned long)hr,
            (after.QuadPart - before.QuadPart) * 1e6 / frequency.QuadPart);
    if (errors) out("compiler=%s %.*s\n", profile, (int)ID3D10Blob_GetBufferSize(errors),
                    (const char *)ID3D10Blob_GetBufferPointer(errors));
    if (SUCCEEDED(hr)) {
        void *bytes = ID3D10Blob_GetBufferPointer(code);
        SIZE_T size = ID3D10Blob_GetBufferSize(code);
        hr = vertex ? ID3D11Device_CreateVertexShader(device, bytes, size, NULL, &vs)
                    : ID3D11Device_CreatePixelShader(device, bytes, size, NULL, &ps);
        out("shader=%s bytecode=%zu create_hr=0x%08lx\n", profile, size, (unsigned long)hr);
    }
    DROP(errors);
    DROP(code);
    return hr;
}

static int pipeline(void) {
    CHECK(make_shader(1));
    CHECK(make_shader(0));
    D3D11_TEXTURE2D_DESC d = {
        .Width = WIDTH, .Height = HEIGHT, .MipLevels = 1, .ArraySize = 1,
        .Format = DXGI_FORMAT_R8G8B8A8_UNORM, .SampleDesc.Count = 1,
        .Usage = D3D11_USAGE_DEFAULT, .BindFlags = D3D11_BIND_RENDER_TARGET
    };
    if (offscreen) CHECK(ID3D11Device_CreateTexture2D(device, &d, NULL, &back));
    else CHECK(IDXGISwapChain_GetBuffer(chain, 0, &IID_ID3D11Texture2D, (void **)&back));
    ID3D11Texture2D_GetDesc(back, &d);
    if (d.Width != WIDTH || d.Height != HEIGHT || d.Format != DXGI_FORMAT_R8G8B8A8_UNORM ||
        d.SampleDesc.Count != 1) {
        out("error=unexpected_backbuffer\n");
        return 0;
    }
    CHECK(ID3D11Device_CreateRenderTargetView(device, (ID3D11Resource *)back, NULL, &target));
    if (sample_every) {
        d.Usage = D3D11_USAGE_STAGING;
        d.BindFlags = d.MiscFlags = 0;
        d.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
        CHECK(ID3D11Device_CreateTexture2D(device, &d, NULL, &staging));
    }
    D3D11_BUFFER_DESC cb = {.ByteWidth = 16, .Usage = D3D11_USAGE_DEFAULT,
                             .BindFlags = D3D11_BIND_CONSTANT_BUFFER};
    CHECK(ID3D11Device_CreateBuffer(device, &cb, NULL, &constants));
    D3D11_VIEWPORT vp = {0, 0, WIDTH, HEIGHT, 0, 1};
    ID3D11DeviceContext_RSSetViewports(ctx, 1, &vp);
    ID3D11DeviceContext_IASetPrimitiveTopology(ctx, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    ID3D11DeviceContext_VSSetShader(ctx, vs, NULL, 0);
    ID3D11DeviceContext_PSSetShader(ctx, ps, NULL, 0);
    ID3D11DeviceContext_PSSetConstantBuffers(ctx, 0, 1, &constants);
    return 1;
}

typedef struct {
    LONGLONG frame, draw, readback, present;
    HRESULT hr;
    uint64_t hash;
    unsigned different;
    int sampled;
} Row;

// Read the actual RGBA8 target before discard. Never hash row padding.
static int sample(Row *r) {
    D3D11_MAPPED_SUBRESOURCE m;
    ID3D11DeviceContext_CopyResource(ctx, (ID3D11Resource *)staging, (ID3D11Resource *)back);
    CHECK(ID3D11DeviceContext_Map(ctx, (ID3D11Resource *)staging, 0, D3D11_MAP_READ, 0, &m));
    uint64_t hash = UINT64_C(14695981039346656037);
    const BYTE *base = m.pData;
    for (unsigned y = 0; y < HEIGHT; ++y) {
        const BYTE *line = base + (size_t)y * m.RowPitch;
        for (unsigned x = 0; x < WIDTH * 4; x += 4) {
            r->different += __builtin_memcmp(line + x, base, 4) != 0;
            for (unsigned k = 0; k < 4; ++k)
                hash = (hash ^ line[x + k]) * UINT64_C(1099511628211);
        }
    }
    ID3D11DeviceContext_Unmap(ctx, (ID3D11Resource *)staging, 0);
    r->hash = hash;
    r->sampled = 1;
    return 1;
}

static LONGLONG now(void) {
    LARGE_INTEGER t;
    QueryPerformanceCounter(&t);
    return t.QuadPart;
}

static int order(const void *a, const void *b) {
    LONGLONG x = ((const Row *)a)->frame, y = ((const Row *)b)->frame;
    return (x > y) - (x < y);
}

static int run(void) {
    LARGE_INTEGER freq;
    if (!QueryPerformanceFrequency(&freq)) return 1;
    Row *rows = HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, frames * sizeof(Row));
    if (!rows) return 1;
    if (window) {
        ShowWindow(window, SW_SHOWNOACTIVATE);
        UpdateWindow(window);
    }
    out("qpc_hz=%lld readback_bytes_per_sample=%u\n", freq.QuadPart, WIDTH * HEIGHT * 4);
    fflush(stdout);
    unsigned count = 0, ok = 0, sampled = 0;
    int result = 0;
    const char *reason = "complete";
    LONGLONG start = now(), prev = start;
    while (count < frames) {
        MSG msg;
        while (PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE)) {
            if (msg.message == WM_QUIT) {
                result = 3;
                reason = "user_close";
                goto report;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Row *r = &rows[count];
        float cb[4] = {1.0f / WIDTH, 1.0f / HEIGHT, (float)(count % PERIOD) / PERIOD,
                       (float)WIDTH / HEIGHT};
        const float clear[4] = {0, 0, 0, 1};
        LONGLONG t0 = now();
        ID3D11DeviceContext_UpdateSubresource(ctx, (ID3D11Resource *)constants, 0, NULL, cb, 0, 0);
        ID3D11DeviceContext_OMSetRenderTargets(ctx, 1, &target, NULL);
        ID3D11DeviceContext_ClearRenderTargetView(ctx, target, clear);
        ID3D11DeviceContext_Draw(ctx, 3, 0);
        ID3D11DeviceContext_OMSetRenderTargets(ctx, 0, NULL, NULL);
        LONGLONG t1 = now(), t2 = t1;
        if (sample_every && (count % sample_every == 0 || count + 1 == frames)) {
            if (!sample(r)) {
                result = 1;
                reason = "readback_failed";
                break;
            }
            ++sampled;
            t2 = now();
        }
        if (!offscreen) r->hr = IDXGISwapChain_Present(chain, sync_interval, 0);
        LONGLONG end = now();
        r->frame = end - prev;
        r->draw = t1 - t0;
        r->readback = t2 - t1;
        r->present = offscreen ? 0 : end - t2;
        prev = end;
        ++count;
        if (r->hr != S_OK) {
            reason = r->hr == DXGI_STATUS_OCCLUDED ? "occluded" : "present_not_ok";
            result = 1;
            break;
        }
        if (!offscreen) ++ok;
        if (r->sampled && !r->different) {
            result = 1;
            reason = "uniform_pixels";
            break;
        }
    }
report:
    // Defer formatting and output until the last Present, even when redirected.
    if (window) ShowWindow(window, SW_HIDE);
    if (offscreen) {
        // Readback is a synchronization point. Never publish FPS or a fake Present.
        for (unsigned i = 0; i < count; ++i)
            if (rows[i].sampled)
                out("pixel=%u hash=%016llx nonuniform=%u\n", i,
                    (unsigned long long)rows[i].hash, rows[i].different);
        out("reason=%s draws=%u samples=%u readback_bytes=%llu present_calls=0\n",
            reason, count, sampled, 4ULL * WIDTH * HEIGHT * sampled);
        HeapFree(GetProcessHeap(), 0, rows);
        return result;
    }
    const double us = 1000000.0 / freq.QuadPart;
    out("frame,frame_us,draw_us,readback_us,present_us,present_hr,rgba8_fnv1a64,different_from_first_pixel\n");
    for (unsigned i = 0; i < count; ++i) {
        Row *r = rows + i;
        out("%u,%.3f,%.3f,%.3f,%.3f,0x%08lx,", i, r->frame * us, r->draw * us,
            r->readback * us, r->present * us, (unsigned long)r->hr);
        if (r->sampled) out("%016llx,%u\n", (unsigned long long)r->hash, r->different);
        else out(",\n");
    }
    out("reason=%s attempted_present=%u present_ok=%u samples=%u readback_bytes=%llu elapsed_us=%.3f\n",
        reason, count, ok, sampled, 4ULL * WIDTH * HEIGHT * sampled, (prev - start) * us);
    if (result == 0) {
        qsort(rows, ok, sizeof(*rows), order);
        out("frame_us_p50=%.3f p95=%.3f p99=%.3f mode=%s\n",
            rows[(ok * 50 - 1) / 100].frame * us, rows[(ok * 95 - 1) / 100].frame * us,
            rows[(ok * 99 - 1) / 100].frame * us, sample_every ? "validation" : "performance");
    }
    HeapFree(GetProcessHeap(), 0, rows);
    return result;
}

static int scene(void) {
    int argc = 0;
    wchar_t **argv = CommandLineToArgvW(GetCommandLineW(), &argc);
    int valid = argv && options(argc, argv);
    if (argv) LocalFree(argv);
    if (!valid) {
        out("usage: d3d11-scene [--frames 1..100000] [--sync 0|1] [--sample-every 0..100000] "
            "[--driver auto|hardware|warp] [--offscreen 0|1 (requires sync=0 and sampling)]\n");
        return 2;
    }
    out("scene=coast-v1 arch=%s size=%dx%d period=%d frames=%u sync=%u sample_every=%u request=%s\n",
        ARCH, WIDTH, HEIGHT, PERIOD, frames, sync_interval, sample_every, requests[driver]);
    typedef BOOL (WINAPI *Wow64Fn)(HANDLE, USHORT *, USHORT *);
    Wow64Fn query = (Wow64Fn)GetProcAddress(GetModuleHandleW(L"kernel32.dll"), "IsWow64Process2");
    USHORT process, native;
    if (query && query(GetCurrentProcess(), &process, &native))
        out("wow64_process_machine=0x%04x native_machine=0x%04x\n", process, native);
    else out("wow64_process_machine=unknown native_machine=unknown\n");
    out("target=%s\n", offscreen ? "offscreen" : "swapchain");
    if (!offscreen && !make_window()) {
        out("error=window win32=%lu\n", GetLastError());
        return 1;
    }
    if (!create_device() || !pipeline()) return 1;
    return run();
}

void mainCRTStartup(void) {
    int code = scene();
    if (code == 1 && device)
        out("device_removed_reason=0x%08lx\n", (unsigned long)ID3D11Device_GetDeviceRemovedReason(device));
    if (ctx) ID3D11DeviceContext_ClearState(ctx);
    DROP(constants);
    DROP(ps);
    DROP(vs);
    DROP(staging);
    DROP(target);
    DROP(back);
    DROP(chain);
    DROP(ctx);
    DROP(device);
    if (window) DestroyWindow(window);
    if (io_error || fflush(stdout)) code = 1;
    out("exit=%d\n", code);
    if (io_error || fflush(stdout)) code = 1;
    ExitProcess(code);
}
