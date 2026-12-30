#define CLIENT_BYTES 1004032
#define CLIENT_SHA "97f779c3e04bd372ab81d0c6984a9dd6c64353fb8bf4f1b03d0c61d3c81c5940"
#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0a00
#define COBJMACROS
#define WIDL_C_INLINE_WRAPPERS
#include <windows.h>
#include <initguid.h>
#include <dxgi1_4.h>
#include <d3d12.h>
#include <stdio.h>
#include <stddef.h>
#include "software.h"

#if !defined(__x86_64__) || !defined(CW_NPT_CLOSE_PORT) || CW_NPT_START_GATE != 1
#error CWSCENE requires the paired x64 Neptune start gate
#endif

static_assert(sizeof(void *) == 8);
static_assert(offsetof(ID3D12CommandQueueVtbl, ExecuteCommandLists) == 10 * 8);
static_assert(offsetof(ID3D12GraphicsCommandListVtbl, ClearRenderTargetView) == 48 * 8);
static_assert(offsetof(ID3D12GraphicsCommandListVtbl, CopyTextureRegion) == 16 * 8);
static_assert(offsetof(ID3D12GraphicsCommandListVtbl, ResourceBarrier) == 26 * 8);

static int io_error;
__attribute__((format(printf, 1, 2)))
void report(const char *fmt, ...) {
    va_list args;
    va_start(args, fmt);
    if (__stdio_common_vfprintf(0, stdout, fmt, NULL, args) < 0 || fflush(stdout))
        io_error = 1;
    va_end(args);
}

static const char *stage = "start";
static void begin(const char *name) {
    stage = name;
    report("stage=%s\n", name);
}

static int failure(int code, HRESULT hr) {
    report("error=%s hr=0x%08lx code=%d\n", stage, (unsigned long)hr, code);
    return code;
}

static int win_error(int code) {
    DWORD err = GetLastError();
    report("error=%s win32=%lu code=%d\n", stage, err, code);
    return code;
}

#define DROP(p) do { if (p) { IUnknown_Release((IUnknown *)(p)); (p) = NULL; } } while (0)
#define TRY(num, name, call) do { begin(name); HRESULT hr_ = (call); \
    if (FAILED(hr_)) return failure(num, hr_); } while (0)
#define CREATE(num, obj, name, call) do { TRY(num, name, call); \
    if (!(obj)) return failure(num, E_POINTER); } while (0)

typedef HRESULT (WINAPI *FactoryFn)(REFIID, void **);
typedef struct {
    IDXGIAdapter1 *adapter;
    LUID id;
    unsigned index;
} Candidate;
static Candidate candidates[64];
static unsigned count;
static IDXGIFactory1 *factory;

static int equal_id(LUID a, LUID b) {
    return a.HighPart == b.HighPart && a.LowPart == b.LowPart;
}

static int warp_identity(LUID *id) {
    IDXGIFactory4 *f4 = NULL;
    IDXGIAdapter1 *warp = NULL;
    DXGI_ADAPTER_DESC1 desc = {0};
    begin("QueryInterface.IDXGIFactory4");
    HRESULT hr = IDXGIFactory1_QueryInterface(factory, &IID_IDXGIFactory4, (void **)&f4);
    if (SUCCEEDED(hr) && f4) {
        begin("EnumWarpAdapter.identity_only");
        hr = IDXGIFactory4_EnumWarpAdapter(f4, &IID_IDXGIAdapter1, (void **)&warp);
        if (SUCCEEDED(hr) && warp) {
            begin("GetDesc1.warp");
            hr = IDXGIAdapter1_GetDesc1(warp, &desc);
        }
    }
    // DXVK 2.6 aliases this call to adapter 0. Do not reject that hardware by LUID.
    int sw = (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE) || software_hint("", desc.VendorId, desc.DeviceId);
    int valid = SUCCEEDED(hr) && warp && sw && (desc.AdapterLuid.HighPart || desc.AdapterLuid.LowPart);
    *id = desc.AdapterLuid;
    report("warp_identity=%d hr=0x%08lx luid=%08lx%08lx unconfirmed_alias=%d warp_device_requested=0\n",
           valid, (unsigned long)hr, (unsigned long)id->HighPart, id->LowPart, SUCCEEDED(hr) && warp && !sw);
    DROP(warp);
    DROP(f4);
    return valid;
}

static int enumerate(void) {
    begin("LoadLibrary.dxgi");
    HMODULE dxgi = LoadLibraryExW(L"dxgi.dll", NULL, LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!dxgi) return win_error(10);
    begin("GetProcAddress.CreateDXGIFactory1");
    FactoryFn make = (FactoryFn)GetProcAddress(dxgi, "CreateDXGIFactory1");
    if (!make) return win_error(11);
    CREATE(12, factory, "CreateDXGIFactory1", make(&IID_IDXGIFactory1, (void **)&factory));
    LUID warp_id;
    int have_warp = warp_identity(&warp_id);
    unsigned bad_desc = 0;
    for (unsigned i = 0; ; ++i) {
        IDXGIAdapter1 *a = NULL;
        begin("EnumAdapters1");
        report("index=%u\n", i);
        HRESULT hr = IDXGIFactory1_EnumAdapters1(factory, i, &a);
        if (hr == DXGI_ERROR_NOT_FOUND) {
            report("enumerated=%u eligible=%u desc_failed=%u\n", i, count, bad_desc);
            if (!i) return failure(14, hr);
            if (!count && bad_desc) { begin("GetDesc1"); return failure(15, E_FAIL); }
            if (!count) { begin("software_only"); return failure(16, DXGI_ERROR_UNSUPPORTED); }
            return 0;
        }
        if (FAILED(hr) || !a) return failure(13, FAILED(hr) ? hr : E_POINTER);
        if (i >= ARRAYSIZE(candidates)) {
            DROP(a);
            return failure(13, E_BOUNDS);
        }
        DXGI_ADAPTER_DESC1 desc = {0};
        begin("GetDesc1");
        hr = IDXGIAdapter1_GetDesc1(a, &desc);
        if (FAILED(hr)) {
            report("adapter=%u desc_hr=0x%08lx excluded=1\n", i, (unsigned long)hr);
            bad_desc++;
            DROP(a);
            continue;
        }
        char name[512];
        desc.Description[ARRAYSIZE(desc.Description) - 1] = 0;
        if (!WideCharToMultiByte(CP_UTF8, 0, desc.Description, -1, name, sizeof(name), NULL, NULL)) {
            int rc = win_error(15);
            DROP(a);
            return rc;
        }
        for (char *p = name; *p; ++p)
            if ((unsigned char)*p < 32 || *p == '"') *p = '?';
        int sw = !!(desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE);
        int hint = software_hint(name, desc.VendorId, desc.DeviceId);
        int warp = have_warp && equal_id(desc.AdapterLuid, warp_id);
        report("adapter=%u name=\"%s\" vendor=%04x device=%04x luid=%08lx%08lx flags=0x%x "
               "dedicated=%llu software=%d software_hint=%d warp_match=%d excluded=%d\n", i, name,
               desc.VendorId, desc.DeviceId, (unsigned long)desc.AdapterLuid.HighPart,
               desc.AdapterLuid.LowPart, desc.Flags, (unsigned long long)desc.DedicatedVideoMemory,
               sw, hint, warp, sw || hint || warp);
        if (sw || hint || warp) DROP(a);
        else candidates[count++] = (Candidate){a, desc.AdapterLuid, i};
    }
}

#include <bcrypt.h>

#define CLIENT L"CW12X.DLL"

typedef HRESULT (WINAPI *NptFn)(const LUID *, D3D_FEATURE_LEVEL, REFIID, void **, LUID *);
static_assert(sizeof(D3D12_FEATURE_DATA_D3D12_OPTIONS) == 60);
static_assert(sizeof(D3D12_FEATURE_DATA_FEATURE_LEVELS) == 24);
static_assert(offsetof(ID3D12DeviceVtbl, GetAdapterLuid) == 43 * 8);

static int load_client(NptFn *fn) {
    static WCHAR path[1024], loaded[1024];
    begin("ClientPath");
    DWORD n = GetModuleFileNameW(NULL, path, ARRAYSIZE(path));
    if (!n || n >= ARRAYSIZE(path)) return win_error(51);
    while (n && path[n - 1] != L'\\') --n;
    if (!n || n + ARRAYSIZE(CLIENT) > ARRAYSIZE(path) || GetModuleHandleW(CLIENT))
        return failure(51, E_UNEXPECTED);
    memcpy(path + n, CLIENT, sizeof CLIENT);
    begin("ClientPin");
    HANDLE file = CreateFileW(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING,
                              FILE_FLAG_OPEN_REPARSE_POINT, NULL);
    if (file == INVALID_HANDLE_VALUE) return win_error(52);
    static BYTE bytes[CLIENT_BYTES];
    BYTE hash[32];
    BY_HANDLE_FILE_INFORMATION info;
    DWORD got = 0;
    const char hex[] = "0123456789abcdef";
    int ok = GetFileInformationByHandle(file, &info) && !info.nFileSizeHigh &&
             info.nFileSizeLow == CLIENT_BYTES &&
             !(info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY)) &&
             ReadFile(file, bytes, CLIENT_BYTES, &got, NULL) && got == CLIENT_BYTES &&
             !BCryptHash(BCRYPT_SHA256_ALG_HANDLE, NULL, 0, bytes, CLIENT_BYTES, hash, sizeof hash);
    for (size_t i = 0; ok && i < sizeof hash; ++i)
        ok = CLIENT_SHA[2*i] == hex[hash[i] >> 4] && CLIENT_SHA[2*i+1] == hex[hash[i] & 15];
    if (!ok) {
        CloseHandle(file);
        return failure(53, E_FAIL);
    }
    report("client_sha256=%s bytes=%u\n", CLIENT_SHA, (unsigned)CLIENT_BYTES);
    begin("LoadLibraryEx.client");
    HMODULE dll = LoadLibraryExW(path, NULL, LOAD_LIBRARY_SEARCH_SYSTEM32);
    DWORD err = GetLastError();
    CloseHandle(file);
    if (!dll) { SetLastError(err); return win_error(54); }
    n = GetModuleFileNameW(dll, loaded, ARRAYSIZE(loaded));
    if (!n || n >= ARRAYSIZE(loaded) || CompareStringOrdinal(path, -1, loaded, -1, TRUE) != CSTR_EQUAL)
        return failure(55, E_UNEXPECTED);
    begin("GetProcAddress.CWCreateNptDevice");
    *fn = (NptFn)GetProcAddress(dll, "CWCreateNptDevice");
    if (!*fn) return win_error(56);
    return 0;
}

static int open_client(ID3D12Device **out) {
    int rc = enumerate();
    if (rc) return rc;
    begin("CheckVirtIO");
    if (count != 1) return failure(57, DXGI_ERROR_UNSUPPORTED);
    Candidate c = candidates[0];
    DXGI_ADAPTER_DESC1 desc = {0};
    TRY(57, "CheckVirtIO.desc", IDXGIAdapter1_GetDesc1(c.adapter, &desc));
    if (desc.VendorId != 0x1af4 || desc.DeviceId != 0x1050 ||
        (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE) || !equal_id(c.id, desc.AdapterLuid) ||
        (!c.id.HighPart && !c.id.LowPart)) return failure(57, DXGI_ERROR_UNSUPPORTED);
    NptFn create = NULL;
    rc = load_client(&create);
    if (rc) return rc;
    begin("CWCreateNptDevice");
    LUID transport = {0};
    ID3D12Device *d = NULL;
    HRESULT hr = create(&c.id, D3D_FEATURE_LEVEL_11_0, &IID_ID3D12Device, (void **)&d, &transport);
    report("client_create=%u hr=0x%08lx device=%d transport_luid=%08lx%08lx transport_match=%d\n",
           c.index, (unsigned long)hr, d != NULL, (unsigned long)transport.HighPart, transport.LowPart,
           equal_id(transport, c.id));
    if (hr != S_OK || !d) return failure(58, hr == S_OK ? E_POINTER : hr);
    if (!equal_id(transport, c.id)) { DROP(d); return failure(59, E_UNEXPECTED); }
    *out = d;
    return 0;
}
