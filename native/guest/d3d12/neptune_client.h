#ifndef CW_GUEST_NEPTUNE_CLIENT_H
#define CW_GUEST_NEPTUNE_CLIENT_H

#include "factory.h"
#include "window.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Borrowed until CWReleaseNeptuneClient. Use this exact queue and factory
 * for the single windowed chain described in factory.h. */
typedef struct CWNeptuneClient {
    ID3D12Device *device;
    ID3D12CommandQueue *queue;
    IDXGIFactory2 *factory;
} CWNeptuneClient;

/* Link CocoaWay::NeptuneClient directly to an x64 LLVM-MinGW EXE with
 * CW_NPT_CLOSE_PORT and CW_NPT_START_GATE enabled. Do not implement or call
 * the renderer callback yourself. No driver registration or system fallback.
 *
 * Explicit startup only, once per process, outside DllMain. This restricts
 * the process default DLL search to System32 and loads the pinned CW12X.DLL
 * beside the EXE. Host approval is still required (20 s READY budget).
 * S_OK returns a borrowed client on the calling thread, not a bound window.
 * Create the chain before submitting any work. On failure retire the process. */
HRESULT WINAPI CWOpenNeptuneClient(const CWNeptuneClient **out);

/* Same thread. Also call on exit before chain creation to cancel the port.
 * With a chain, observe CWNeptuneCloseEvent, finish the application fence,
 * confirm CWCloseNeptuneFactorySwapChain, then release the chain and all
 * application resources first. On ambiguous drain retire the process instead.
 * Releasing these references is NOT a drain, ACK or permission to reopen. */
HRESULT WINAPI CWReleaseNeptuneClient(const CWNeptuneClient *client);

#ifdef __cplusplus
}
#endif
#endif
