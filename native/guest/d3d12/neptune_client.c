#include "neptune_abi.h"
#include "neptune_client.h"

/* The shared handshake uses scene stage numbers internally. Library callers
 * receive the underlying HRESULT without any output to their console. */
#define report(...) ((void)0)
#define begin(name) ((void)0)
static HRESULT error_hr;
static int failure(int code, HRESULT hr)
{
    error_hr = FAILED(hr) ? hr : E_UNEXPECTED;
    return code;
}

static int win_error(int code)
{
    DWORD err = GetLastError();
    return failure(code, HRESULT_FROM_WIN32(err));
}

#include "neptune_bootstrap.inc"

static CWNeptuneClient app;
static LONG started;
static LONG owner;

static int open_direct(void)
{
#include "neptune_direct.inc"
    return 0;
}

static void discard(void)
{
    cwn_close_abort();
    DROP(app.factory);
    DROP(app.queue);
    DROP(app.device);
}

HRESULT WINAPI CWOpenNeptuneClient(const CWNeptuneClient **out)
{
    if (!out) return E_POINTER;
    *out = NULL;
    if (InterlockedCompareExchange(&started, 1, 0)) return DXGI_ERROR_INVALID_CALL;
    /* CW12X resolves this name on the main EXE. A copy in a plugin would
     * prepare a different CWNC port than the one used by the swapchain. */
    typedef HRESULT (WINAPI *ReadyFn)(uint32_t);
    HMODULE exe = GetModuleHandleW(NULL);
    if (!exe || (ReadyFn)GetProcAddress(exe, "CWNeptuneContextReadyV1") != CWNeptuneContextReadyV1)
        return E_UNEXPECTED;
    if (!SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)) {
        win_error(51);
        return error_hr;
    }
    HRESULT hr = open_direct() ? error_hr :
        CWCreateNeptuneFactory(factory, app.queue, &app.factory);
    /* The wrapped factory owns its own system reference after success. */
    for (unsigned i = 0; i < count; ++i) DROP(candidates[i].adapter);
    DROP(factory);
    if (hr != S_OK || !app.factory) {
        discard();
        return FAILED(hr) ? hr : E_UNEXPECTED;
    }
    InterlockedExchange(&owner, (LONG)GetCurrentThreadId());
    *out = &app;
    return S_OK;
}

HRESULT WINAPI CWReleaseNeptuneClient(const CWNeptuneClient *client)
{
    if (client != &app) return E_INVALIDARG;
    LONG thread = (LONG)GetCurrentThreadId();
    LONG active = InterlockedCompareExchange(&owner, 0, thread);
    if (!active) return E_INVALIDARG;
    if (active != thread) return RPC_E_WRONG_THREAD;
    discard();
    return S_OK;
}
