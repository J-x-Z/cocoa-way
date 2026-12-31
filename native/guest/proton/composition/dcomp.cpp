// App-local, single-root DirectComposition for the paired DXGI implementation.
// This is a binding transaction, not a compositor or a presentation fence.
#include "composition.h"
// Declare the export before MinGW's undecorated STDAPI declaration.
struct IDXGIDevice;
extern "C" __declspec(dllexport) HRESULT WINAPI DCompositionCreateDevice(
        IDXGIDevice *, REFIID, void **);
#include <dcomp.h>
#include <new>

namespace {

// MinGW's dcomp.h declares these interfaces but not their UUID specializations.
constexpr GUID visual_iid = {0x4d93059d, 0x097b, 0x4651, {0x9a, 0x60, 0xf0, 0xf2, 0x51, 0x16, 0xe2, 0xf3}};
constexpr GUID target_iid = {0xeacdd04c, 0x117e, 0x4e17, {0x88, 0xf4, 0xd1, 0xb1, 0x2b, 0x0e, 0x3d, 0x89}};
constexpr GUID device_iid = {0xc37ea93a, 0xe7aa, 0x450d, {0xb1, 0x6f, 0x97, 0x46, 0xcb, 0x04, 0x07, 0xf3}};

// Placement construction avoids linking the throwing C++ allocator and EH
// machinery into this otherwise Win32-only DLL. All constructors are local.
template<class T, class... Args>
T *make_object(Args... args) noexcept {
    void *storage = HeapAlloc(GetProcessHeap(), 0, sizeof(T));
    return storage ? ::new (storage) T(args...) : nullptr;
}

template<class T>
void dispose(T *object) noexcept {
    object->~T();
    HeapFree(GetProcessHeap(), 0, object);
}

// Protect only local graph edges and reference counts. Never call out to
// DXGI (including QI/AddRef/Release), User32, or destructors under this lock.
SRWLOCK graph = SRWLOCK_INIT;
struct Lock {
    Lock() { AcquireSRWLockExclusive(&graph); }
    ~Lock() { ReleaseSRWLockExclusive(&graph); }
    Lock(const Lock &) = delete;
    Lock &operator=(const Lock &) = delete;
};

template<class Interface, class Impl, const GUID &iid>
struct Object : Interface {
    ULONG refs = 1;

    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID id, void **out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (id != __uuidof(IUnknown) && id != iid) return E_NOINTERFACE;
        *out = static_cast<Interface *>(this);
        AddRef();
        return S_OK;
    }
    ULONG STDMETHODCALLTYPE AddRef() override {
        Lock lock;
        return ++refs;
    }
    ULONG STDMETHODCALLTYPE Release() override {
        auto *self = static_cast<Impl *>(this);
        ULONG left;
        {
            Lock lock;
            left = --refs;
            if (!left) self->detach_locked();
        }
        if (!left) {
            self->retire();
            dispose(self);
        }
        return left;
    }
    void detach_locked() {}
    void retire() {}
};

// A local reference to this immutable pair can be taken under graph without
// invoking external COM code. Identity, not a possibly new tear-off, is stable.
struct Content {
    LONG refs = 1;
    ICwCompositionLink *link = nullptr;
    IUnknown *identity = nullptr;

    static HRESULT acquire(IUnknown *source, Content **out) {
        *out = nullptr;
        if (!source) return S_OK;
        Content *item = make_object<Content>();
        if (!item) return E_OUTOFMEMORY;
        HRESULT hr = source->QueryInterface(CW_IID_CompositionLink,
                reinterpret_cast<void **>(&item->link));
        if (SUCCEEDED(hr) && item->link)
            hr = item->link->QueryInterface(IID_PPV_ARGS(&item->identity));
        if (FAILED(hr) || !item->link || !item->identity) {
            item->release();
            return FAILED(hr) ? hr : E_NOINTERFACE;
        }
        *out = item;
        return S_OK;
    }
    void release() {
        if (InterlockedDecrement(&refs)) return;
        if (link) link->Release();
        if (identity) identity->Release();
        dispose(this);
    }
    static bool same(Content *a, Content *b) {
        return a == b || (a && b && a->identity == b->identity);
    }
};

struct Visual;
struct Target;
Target *targets = nullptr; // Weak, including targets still completing Unbind.

DWORD local_thread(HWND hwnd) {
    DWORD pid = 0;
    DWORD tid = hwnd ? GetWindowThreadProcessId(hwnd, &pid) : 0;
    return pid == GetCurrentProcessId() ? tid : 0;
}

template<class T>
HRESULT unsupported(T **out) {
    if (!out) return E_POINTER;
    *out = nullptr;
    return E_NOTIMPL;
}

struct Device final : Object<IDCompositionDevice, Device, device_iid> {
    Visual *visuals = nullptr; // Weak. Both child types retain the device.
    HRESULT STDMETHODCALLTYPE Commit() override;
    HRESULT STDMETHODCALLTYPE CreateTargetForHwnd(HWND, BOOL, IDCompositionTarget **) override;
    HRESULT STDMETHODCALLTYPE CreateVisual(IDCompositionVisual **) override;

    HRESULT STDMETHODCALLTYPE WaitForCommitCompletion() override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE GetFrameStatistics(DCOMPOSITION_FRAME_STATISTICS *) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE CreateSurface(UINT, UINT, DXGI_FORMAT, DXGI_ALPHA_MODE,
            IDCompositionSurface **out) override { return unsupported(out); }
    HRESULT STDMETHODCALLTYPE CreateVirtualSurface(UINT, UINT, DXGI_FORMAT, DXGI_ALPHA_MODE,
            IDCompositionVirtualSurface **out) override { return unsupported(out); }
    HRESULT STDMETHODCALLTYPE CreateSurfaceFromHandle(HANDLE, IUnknown **out) override { return unsupported(out); }
    HRESULT STDMETHODCALLTYPE CreateSurfaceFromHwnd(HWND, IUnknown **out) override { return unsupported(out); }
    HRESULT STDMETHODCALLTYPE CreateTransformGroup(IDCompositionTransform **, UINT,
            IDCompositionTransform **out) override { return unsupported(out); }
    HRESULT STDMETHODCALLTYPE CreateTransform3DGroup(IDCompositionTransform3D **, UINT,
            IDCompositionTransform3D **out) override { return unsupported(out); }
#define CW_UNSUPPORTED_CREATE(type) \
    HRESULT STDMETHODCALLTYPE Create##type(IDComposition##type **out) override { return unsupported(out); }
    CW_UNSUPPORTED_CREATE(TranslateTransform)
    CW_UNSUPPORTED_CREATE(ScaleTransform)
    CW_UNSUPPORTED_CREATE(RotateTransform)
    CW_UNSUPPORTED_CREATE(SkewTransform)
    CW_UNSUPPORTED_CREATE(MatrixTransform)
    CW_UNSUPPORTED_CREATE(TranslateTransform3D)
    CW_UNSUPPORTED_CREATE(ScaleTransform3D)
    CW_UNSUPPORTED_CREATE(RotateTransform3D)
    CW_UNSUPPORTED_CREATE(MatrixTransform3D)
    CW_UNSUPPORTED_CREATE(EffectGroup)
    CW_UNSUPPORTED_CREATE(RectangleClip)
    CW_UNSUPPORTED_CREATE(Animation)
#undef CW_UNSUPPORTED_CREATE
    HRESULT STDMETHODCALLTYPE CheckDeviceState(BOOL *valid) override {
        if (!valid) return E_POINTER;
        *valid = FALSE;
        return E_NOTIMPL;
    }
};

struct Visual final : Object<IDCompositionVisual, Visual, visual_iid> {
    Device *owner;
    Visual *next = nullptr;
    Content *content = nullptr;

    explicit Visual(Device *device) : owner(device) { owner->AddRef(); }
    void detach_locked() {
        Visual **it = &owner->visuals;
        while (*it != this) it = &(*it)->next;
        *it = next;
    }
    void retire() {
        if (content) content->release();
        owner->Release();
    }
    HRESULT STDMETHODCALLTYPE SetContent(IUnknown *source) override {
        AddRef(); // QueryInterface and outgoing Release can reenter this DLL.
        Content *replacement;
        HRESULT hr = Content::acquire(source, &replacement);
        if (SUCCEEDED(hr)) {
            Content *previous;
            {
                Lock lock;
                previous = content;
                content = replacement;
            }
            if (previous) previous->release();
        }
        Release();
        return hr;
    }

#define CW_UNSUPPORTED(method, ...) \
    HRESULT STDMETHODCALLTYPE method(__VA_ARGS__) override { return E_NOTIMPL; }
    CW_UNSUPPORTED(SetOffsetX, float)
    CW_UNSUPPORTED(SetOffsetX, IDCompositionAnimation *)
    CW_UNSUPPORTED(SetOffsetY, float)
    CW_UNSUPPORTED(SetOffsetY, IDCompositionAnimation *)
    CW_UNSUPPORTED(SetTransform, const D2D_MATRIX_3X2_F &)
    CW_UNSUPPORTED(SetTransform, IDCompositionTransform *)
    CW_UNSUPPORTED(SetTransformParent, IDCompositionVisual *)
    CW_UNSUPPORTED(SetEffect, IDCompositionEffect *)
    CW_UNSUPPORTED(SetBitmapInterpolationMode, DCOMPOSITION_BITMAP_INTERPOLATION_MODE)
    CW_UNSUPPORTED(SetBorderMode, DCOMPOSITION_BORDER_MODE)
    CW_UNSUPPORTED(SetClip, const D2D_RECT_F &)
    CW_UNSUPPORTED(SetClip, IDCompositionClip *)
    CW_UNSUPPORTED(AddVisual, IDCompositionVisual *, BOOL, IDCompositionVisual *)
    CW_UNSUPPORTED(RemoveVisual, IDCompositionVisual *)
    HRESULT STDMETHODCALLTYPE RemoveAllVisuals() override { return E_NOTIMPL; }
    CW_UNSUPPORTED(SetCompositeMode, DCOMPOSITION_COMPOSITE_MODE)
#undef CW_UNSUPPORTED
};

struct Target final : Object<IDCompositionTarget, Target, target_iid> {
    Device *owner;
    HWND hwnd;
    DWORD thread;
    Target *next = nullptr;
    Visual *root = nullptr;
    Content *active = nullptr;
    Content *pending = nullptr; // Reserved snapshot during the unlocked call.
    bool committing = false;

    Target(Device *device, HWND window, DWORD tid) : owner(device), hwnd(window), thread(tid) {}
    void retire() {
        // refs == 0 prevents a concurrent Commit from acquiring the weak entry.
        if (active) active->link->Unbind(hwnd);
        {
            Lock lock;
            Target **it = &targets;
            while (*it != this) it = &(*it)->next;
            *it = next;
        }
        if (active) active->release();
        if (root) root->Release();
        owner->Release();
    }
    HRESULT STDMETHODCALLTYPE SetRoot(IDCompositionVisual *value) override {
        Visual *previous;
        {
            Lock lock;
            Visual *visual = nullptr;
            if (value) {
                visual = owner->visuals;
                while (visual && static_cast<IDCompositionVisual *>(visual) != value)
                    visual = visual->next;
                if (!visual) return E_INVALIDARG;
                ++visual->refs;
            }
            previous = root;
            root = visual;
        }
        if (previous) previous->Release();
        return S_OK;
    }
};

HRESULT Device::CreateTargetForHwnd(HWND hwnd, BOOL topmost, IDCompositionTarget **out) {
    if (!out) return E_POINTER;
    *out = nullptr;
    if (!topmost) return E_NOTIMPL;
    DWORD thread = local_thread(hwnd);
    if (!thread) return E_INVALIDARG;
    auto *target = make_object<Target>(this, hwnd, thread);
    if (!target) return E_OUTOFMEMORY;
    {
        Lock lock;
        Target *other = targets;
        while (other && other->owner != this && other->hwnd != hwnd) other = other->next;
        if (!other) {
            ++refs;
            target->next = targets;
            targets = target;
            *out = target;
            return S_OK;
        }
    }
    dispose(target);
    return HRESULT_FROM_WIN32(ERROR_ALREADY_EXISTS);
}

HRESULT Device::CreateVisual(IDCompositionVisual **out) {
    if (!out) return E_POINTER;
    *out = nullptr;
    auto *visual = make_object<Visual>(this);
    if (!visual) return E_OUTOFMEMORY;
    Lock lock;
    visual->next = visuals;
    visuals = visual;
    *out = visual;
    return S_OK;
}

HRESULT Device::Commit() {
    Target *target;
    Content *next;
    Content *old;
    {
        Lock lock;
        target = targets;
        while (target && target->owner != this) target = target->next;
        if (!target) return E_UNEXPECTED;
        if (!target->refs || target->committing) return HRESULT_FROM_WIN32(ERROR_BUSY);
        next = target->root ? target->root->content : nullptr;
        old = target->active;
        if (next) {
            for (Target *t = targets; t; t = t->next) {
                if (t != target && (Content::same(next, t->active) || Content::same(next, t->pending)))
                    return HRESULT_FROM_WIN32(ERROR_BUSY);
            }
            InterlockedIncrement(&next->refs);
        }
        ++target->refs;
        target->committing = true;
        target->pending = next;
    }

    // The root and visual may be edited concurrently for the *next* Commit.
    // Never exchange the active link on a failed Bind or unbind a tear-off
    // different from the one which actually acquired the HWND.
    HRESULT hr = S_OK;
    const bool change = !Content::same(old, next);
    if (next && local_thread(target->hwnd) != target->thread) {
        hr = E_HANDLE;
    } else if (change && next) {
        hr = next->link->Bind(target->hwnd);
        if (hr != S_OK && SUCCEEDED(hr)) hr = E_UNEXPECTED;
        if (hr == S_OK && local_thread(target->hwnd) != target->thread) {
            // Bind succeeded, but the application destroyed its HWND inside
            // the call. Balance only that successful acquisition.
            next->link->Unbind(target->hwnd);
            hr = E_HANDLE;
        }
    }
    const bool replace = change && SUCCEEDED(hr);
    if (replace && old) old->link->Unbind(target->hwnd);
    {
        Lock lock;
        if (replace) target->active = next;
        target->pending = nullptr;
        target->committing = false;
    }
    Content *discard = replace ? old : next;
    if (discard) discard->release();
    target->Release();
    return hr;
}

} // namespace

extern "C" __declspec(dllexport) HRESULT WINAPI DCompositionCreateDevice(
        IDXGIDevice *rendering_device, REFIID iid, void **out) {
    if (!out) return E_POINTER;
    *out = nullptr;
    if (rendering_device) return E_INVALIDARG;
    if (iid != device_iid && iid != __uuidof(IUnknown)) return E_NOINTERFACE;
    auto *device = make_object<Device>();
    if (!device) return E_OUTOFMEMORY;
    *out = static_cast<IDCompositionDevice *>(device);
    return S_OK;
}
