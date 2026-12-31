#pragma once
#include <windows.h>
#include <unknwn.h>

// Private ABI between the two kit-built DLLs, never a window discovery API.
// Only a committed root owns a binding. An unattached chain cannot present.
inline constexpr GUID CW_IID_CompositionLink = {
    0x11893274, 0xbf88, 0x4128, {0x91, 0xcf, 0x9c, 0xc5, 0x2c, 0xbd, 0xde, 0x11}
};

struct ICwCompositionLink : IUnknown {
    virtual HRESULT STDMETHODCALLTYPE Bind(HWND target) = 0;
    virtual void STDMETHODCALLTYPE Unbind(HWND target) = 0;
};
