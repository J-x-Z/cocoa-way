#ifndef CW_GUEST_D3D12_FACTORY_H
#define CW_GUEST_D3D12_FACTORY_H

#include <windows.h>
#include <d3d12.h>
#include <dxgi1_4.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Link with the guest window.c. No DXGI exports or driver registration.
 * Pass a real DXGI factory and the caller's already authorized, unused CW12X
 * DIRECT queue. The first CWN1 receipt opens its host pipe; call only when
 * ready to create the chain. Enumeration returns unwrapped system adapters.
 * Neither this function nor the receipt grants access to a device.
 *
 * One windowed chain per grant. Use CreateSwapChain or CreateSwapChainForHwnd
 * with that queue, two RGBA8 UNORM render targets, FLIP_DISCARD, single
 * sample and no flags. Each zero dimension uses the HWND client extent.
 * A mismatch with the HELLO extent does not consume the factory binding.
 * Create, present, drain and drop the last chain reference on this thread.
 * With a host rebind grant, ResizeBuffers/1 can recreate the same extent
 * after releasing application references. No grant: DXGI_ERROR_UNSUPPORTED.
 * Fullscreen, software adapters and other output paths are unsupported.
 * On failure after entering CWN1, retire the context, do not switch backends.
 */
HRESULT WINAPI CWCreateNeptuneFactory(IDXGIFactory1 *system_factory,
        ID3D12CommandQueue *approved_queue, IDXGIFactory2 **out);

/* Call on the factory's public IDXGISwapChain3 after the application queue
 * fence, before final Release. Failure means no confirmed drain. A successful
 * Present or a fence alone is not a display receipt. */
HRESULT WINAPI CWCloseNeptuneFactorySwapChain(IDXGISwapChain3 *chain);

#ifdef __cplusplus
}
#endif
#endif
