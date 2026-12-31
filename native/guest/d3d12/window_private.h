#ifndef CW_GUEST_WINDOW_PRIVATE_H
#define CW_GUEST_WINDOW_PRIVATE_H

#include "window.h"
#include "wire.h"

static inline int cw_supports_offer(const struct cwn_packet *p)
{
#ifndef CW_NPT_CLOSE_PORT
    if (p->index & CWN_HELLO_CLOSE_EVENT) return 0;
#endif
    return cwn_valid_offer(p);
}

/* Resolve only the omitted axes. A client extent never grants a new size. */
static inline int cw_resolve_extent(HWND hwnd, UINT *width, UINT *height)
{
    if (*width && *height) return 1;
    RECT area;
    if (!GetClientRect(hwnd,&area)) return 0;
    if (!*width) *width=(UINT)(area.right-area.left);
    if (!*height) *height=(UINT)(area.bottom-area.top);
    return 1;
}

/* The factory supplies its pinned HELLO; direct creation reads its own.
 * Both paths recheck the entire offer immediately before the first BIND. */
HRESULT cw_create_window_for_grant(ID3D12CommandQueue *queue, HWND hwnd,
        const DXGI_SWAP_CHAIN_DESC1 *desc, const struct cwn_packet *expected,
        IDXGISwapChain1 **out);

#endif
