#pragma once

#include "composition.h"
#include "../util/log/log.h"
#include <dxgi1_6.h>
#include <atomic>
#include <new>

namespace dxvk {

// One opaque, untransformed visual mapped to the application's own HWND.
// DXGI is called before DirectComposition knows the target. Keep this COM
// identity stable and defer the real Vulkan surface until the first commit.
class CwSwapChain final : public IDXGISwapChain4, public ICwCompositionLink {
    IDXGIFactory2* const factory;
    IUnknown* const queue;
    const DXGI_SWAP_CHAIN_DESC1 desc;
    std::atomic<ULONG> refs{1};
    std::atomic_flag binding = ATOMIC_FLAG_INIT;
    std::atomic<IDXGISwapChain4*> active{nullptr};
    IDXGISwapChain4* chain = nullptr;
    HWND window = nullptr;

    CwSwapChain(IDXGIFactory2* f, IUnknown* q, const DXGI_SWAP_CHAIN_DESC1& d)
    : factory(f), queue(q), desc(d) {
        factory->AddRef();
        queue->AddRef();
    }

    ~CwSwapChain() {
        if (chain)
            chain->Release();
        queue->Release();
        factory->Release();
    }

    IDXGISwapChain4* attached() const {
        return active.load(std::memory_order_acquire);
    }

public:
    static HRESULT Create(IDXGIFactory2* factory, IUnknown* device,
                          const DXGI_SWAP_CHAIN_DESC1* desc, IDXGIOutput* restrictTo,
                          IDXGISwapChain1** result) {
        if (!result)
            return E_POINTER;
        *result = nullptr;
        if (!factory || !device || !desc || !desc->Width || !desc->Height ||
            desc->BufferCount < 2 || desc->BufferCount > DXGI_MAX_SWAP_CHAIN_BUFFERS)
            return DXGI_ERROR_INVALID_CALL;
        if (restrictTo || desc->Stereo || desc->SampleDesc.Count != 1 ||
            desc->SampleDesc.Quality != 0 || desc->Scaling != DXGI_SCALING_STRETCH ||
            desc->AlphaMode != DXGI_ALPHA_MODE_IGNORE ||
            (desc->SwapEffect != DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL &&
             desc->SwapEffect != DXGI_SWAP_EFFECT_FLIP_DISCARD))
            return DXGI_ERROR_UNSUPPORTED;

        // IID_ID3D12CommandQueue. Do not bring D3D12 import dependencies into DXGI.
        constexpr GUID commandQueue = {0x0ec870a6, 0x5d7e, 0x4c22,
            {0x8c, 0xfc, 0x5b, 0xaa, 0xe0, 0x76, 0x16, 0xed}};
        IUnknown* queue = nullptr;
        HRESULT hr = device->QueryInterface(commandQueue, reinterpret_cast<void**>(&queue));
        if (FAILED(hr))
            return DXGI_ERROR_UNSUPPORTED;
        *result = new (std::nothrow) CwSwapChain(factory, queue, *desc);
        queue->Release();
        return *result ? S_OK : E_OUTOFMEMORY;
    }

    ULONG STDMETHODCALLTYPE AddRef() override {
        return refs.fetch_add(1, std::memory_order_relaxed) + 1;
    }

    ULONG STDMETHODCALLTYPE Release() override {
        ULONG n = refs.fetch_sub(1, std::memory_order_acq_rel) - 1;
        if (!n)
            delete this;
        return n;
    }

    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID id, void** out) override {
        if (!out)
            return E_POINTER;
        *out = nullptr;
        if (id == CW_IID_CompositionLink)
            *out = static_cast<ICwCompositionLink*>(this);
        else if (id == __uuidof(IUnknown) || id == __uuidof(IDXGIObject) ||
                 id == __uuidof(IDXGIDeviceSubObject) || id == __uuidof(IDXGISwapChain) ||
                 id == __uuidof(IDXGISwapChain1) || id == __uuidof(IDXGISwapChain2) ||
                 id == __uuidof(IDXGISwapChain3) || id == __uuidof(IDXGISwapChain4))
            *out = static_cast<IDXGISwapChain4*>(this);
        else
            return E_NOINTERFACE;
        AddRef();
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE Bind(HWND target) override {
        DWORD pid = 0;
        if (!target || !GetWindowThreadProcessId(target, &pid) || pid != GetCurrentProcessId())
            return E_INVALIDARG;

        // Never wait for reentrant COM/window callbacks. The owner serializes
        // commits; a second target can't take a chain that is already attached.
        if (binding.test_and_set(std::memory_order_acquire))
            return DXGI_ERROR_INVALID_CALL;
        struct Clear {
            std::atomic_flag& flag;
            ~Clear() { flag.clear(std::memory_order_release); }
        } clear{binding};
        if (attached() || (window && window != target))
            return DXGI_ERROR_INVALID_CALL;
        if (!chain) {
            IDXGISwapChain1* base = nullptr;
            HRESULT hr = factory->CreateSwapChainForHwnd(queue, target, &desc, nullptr, nullptr, &base);
            if (FAILED(hr))
                return hr;
            hr = base->QueryInterface(IID_PPV_ARGS(&chain));
            base->Release();
            if (FAILED(hr))
                return hr;
            window = target;
        }
        active.store(chain, std::memory_order_release);
        Logger::info("CW: Composition window bound");
        return S_OK;
    }

    void STDMETHODCALLTYPE Unbind(HWND target) override {
        // Native references are held until the last proxy release. Readers
        // already inside a DXGI method can finish after detach.
        if (attached() && target == window)
            active.store(nullptr, std::memory_order_release);
    }

    HRESULT STDMETHODCALLTYPE GetDesc1(DXGI_SWAP_CHAIN_DESC1* out) override {
        if (!out)
            return E_POINTER;
        if (auto* p = attached())
            return p->GetDesc1(out);
        *out = desc;
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE GetParent(REFIID id, void** out) override {
        return factory->QueryInterface(id, out);
    }

    HRESULT STDMETHODCALLTYPE GetDevice(REFIID id, void** out) override {
        if (auto* p = attached())
            return p->GetDevice(id, out);
        return queue->QueryInterface(id, out);
    }

    UINT STDMETHODCALLTYPE GetCurrentBackBufferIndex() override {
        auto* p = attached();
        return p ? p->GetCurrentBackBufferIndex() : 0;
    }

    HANDLE STDMETHODCALLTYPE GetFrameLatencyWaitableObject() override {
        auto* p = attached();
        return p ? p->GetFrameLatencyWaitableObject() : nullptr;
    }

    BOOL STDMETHODCALLTYPE IsTemporaryMonoSupported() override { return FALSE; }

    // This remains a composition object to its caller. In particular it
    // cannot acquire exclusive fullscreen or expose the backing HWND.
    HRESULT STDMETHODCALLTYPE GetHwnd(HWND* out) override {
        if (out) *out = nullptr;
        return DXGI_ERROR_INVALID_CALL;
    }

    HRESULT STDMETHODCALLTYPE GetCoreWindow(REFIID, void** out) override {
        if (out) *out = nullptr;
        return DXGI_ERROR_INVALID_CALL;
    }

    HRESULT STDMETHODCALLTYPE GetContainingOutput(IDXGIOutput** out) override {
        if (out) *out = nullptr;
        return DXGI_ERROR_INVALID_CALL;
    }

    HRESULT STDMETHODCALLTYPE SetFullscreenState(BOOL, IDXGIOutput*) override {
        return DXGI_ERROR_INVALID_CALL;
    }

    HRESULT STDMETHODCALLTYPE ResizeTarget(const DXGI_MODE_DESC*) override {
        return DXGI_ERROR_INVALID_CALL;
    }

#define CW_FORWARD(method, signature, arguments) \
    HRESULT STDMETHODCALLTYPE method signature override { \
        auto* p = attached(); \
        return p ? p->method arguments : DXGI_ERROR_INVALID_CALL; \
    }

    CW_FORWARD(GetPrivateData, (REFGUID id, UINT* n, void* data), (id, n, data))
    CW_FORWARD(SetPrivateData, (REFGUID id, UINT n, const void* data), (id, n, data))
    CW_FORWARD(SetPrivateDataInterface, (REFGUID id, const IUnknown* data), (id, data))
    CW_FORWARD(GetBuffer, (UINT i, REFIID id, void** out), (i, id, out))
    CW_FORWARD(GetDesc, (DXGI_SWAP_CHAIN_DESC* d), (d))
    CW_FORWARD(GetFullscreenState, (BOOL* fs, IDXGIOutput** out), (fs, out))
    CW_FORWARD(GetFullscreenDesc, (DXGI_SWAP_CHAIN_FULLSCREEN_DESC* d), (d))
    CW_FORWARD(GetBackgroundColor, (DXGI_RGBA* rgba), (rgba))
    CW_FORWARD(GetRotation, (DXGI_MODE_ROTATION* r), (r))
    CW_FORWARD(GetRestrictToOutput, (IDXGIOutput** out), (out))
    CW_FORWARD(GetFrameStatistics, (DXGI_FRAME_STATISTICS* stats), (stats))
    CW_FORWARD(GetLastPresentCount, (UINT* n), (n))
    CW_FORWARD(Present, (UINT sync, UINT flags), (sync, flags))
    CW_FORWARD(Present1, (UINT sync, UINT flags, const DXGI_PRESENT_PARAMETERS* params),
               (sync, flags, params))
    CW_FORWARD(ResizeBuffers, (UINT n, UINT w, UINT h, DXGI_FORMAT fmt, UINT flags),
               (n, w, h, fmt, flags))
    CW_FORWARD(ResizeBuffers1, (UINT n, UINT w, UINT h, DXGI_FORMAT fmt, UINT flags,
               const UINT* nodes, IUnknown* const* queues), (n, w, h, fmt, flags, nodes, queues))
    CW_FORWARD(SetBackgroundColor, (const DXGI_RGBA* rgba), (rgba))
    CW_FORWARD(SetRotation, (DXGI_MODE_ROTATION r), (r))
    CW_FORWARD(GetMatrixTransform, (DXGI_MATRIX_3X2_F* m), (m))
    CW_FORWARD(SetMatrixTransform, (const DXGI_MATRIX_3X2_F* m), (m))
    CW_FORWARD(GetMaximumFrameLatency, (UINT* n), (n))
    CW_FORWARD(SetMaximumFrameLatency, (UINT n), (n))
    CW_FORWARD(GetSourceSize, (UINT* w, UINT* h), (w, h))
    CW_FORWARD(SetSourceSize, (UINT w, UINT h), (w, h))
    CW_FORWARD(CheckColorSpaceSupport, (DXGI_COLOR_SPACE_TYPE c, UINT* support), (c, support))
    CW_FORWARD(SetColorSpace1, (DXGI_COLOR_SPACE_TYPE c), (c))
    CW_FORWARD(SetHDRMetaData, (DXGI_HDR_METADATA_TYPE t, UINT n, void* data), (t, n, data))
#undef CW_FORWARD
};

} // namespace dxvk
