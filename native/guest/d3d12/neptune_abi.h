/* Shared x64 C implementation preamble, not a public application header. */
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
#include "neptune_software.h"

#if !defined(__x86_64__) || !defined(CW_NPT_CLOSE_PORT) || CW_NPT_START_GATE != 1
#error The Neptune client requires the paired x64 Neptune start gate
#endif

static_assert(sizeof(void *) == 8);
static_assert(offsetof(ID3D12CommandQueueVtbl, ExecuteCommandLists) == 10 * 8);
static_assert(offsetof(ID3D12GraphicsCommandListVtbl, ClearRenderTargetView) == 48 * 8);
static_assert(offsetof(ID3D12GraphicsCommandListVtbl, CopyTextureRegion) == 16 * 8);
static_assert(offsetof(ID3D12GraphicsCommandListVtbl, ResourceBarrier) == 26 * 8);
