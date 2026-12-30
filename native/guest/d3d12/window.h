#ifndef CW_NEPTUNE_WINDOW_H
#define CW_NEPTUNE_WINDOW_H

#include <windows.h>
#include <d3d12.h>
#include <dxgi1_4.h>

#ifdef __cplusplus
extern "C" {
#endif

/* App-local only. Use the DIRECT queue from CWCreateNptDevice. The HWND
 * belongs to the caller; scanout belongs to the authorized host, not DWM.
 * Each zero dimension resolves from the client area. Creation and any
 * buffer rebuild must match the single extent authorized by HELLO.
 * Submit and present in order on the creating thread. Return each buffer to
 * PRESENT before Present; the application's normal queue fence follows it. */
HRESULT WINAPI CWCreateNeptuneSwapChainForHwnd(ID3D12CommandQueue *queue, HWND hwnd,
        const DXGI_SWAP_CHAIN_DESC1 *desc, IDXGISwapChain1 **out);

/* Direct or factory chain. NULL unless the host offered close notification.
 * Borrowed, wait-only, manual-reset handle, unchanged across ResizeBuffers.
 * Stop waiting before CWCloseNeptuneSwapChain or Release. Include it
 * in the application's message wait even when not presenting. On signal,
 * request normal exit on your own UI thread. A broken link wakes you too;
 * only the terminal close result confirms a clean shutdown. */
HANDLE WINAPI CWNeptuneCloseEvent(IDXGISwapChain3 *chain);

/* Terminal close with observable result. Call before final Release on the
 * creating thread. Failure requires retiring the context, never slot reuse. */
HRESULT WINAPI CWCloseNeptuneSwapChain(IDXGISwapChain3 *chain);

#ifdef __cplusplus
}
#endif
#endif
