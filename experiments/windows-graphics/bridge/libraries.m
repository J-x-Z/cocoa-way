// Use the same static archive as the process worker. No window, swapchain,
// Vulkan instance, command buffer, rendering or benchmark.
#include "npt_library.h"
#include "npt_com.h"
#include "vkr_library.h"
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static bool origin(void *handle, const char *sym, const char *expected) {
    Dl_info info = {0};
    void *p = handle ? dlsym(handle, sym) : NULL;
    char path[PATH_MAX];
    return p && dladdr(p, &info) && realpath(info.dli_fname, path)
        && expected && !strcmp(path, expected);
}

static int check_dxmt(void) {
    struct npt_d3d_library lib = {0};
    if (!npt_library_init(&lib))
        return 1;
    int result = 2;
    if (lib.backend == NPT_BACKEND_DXMT && lib.d3d11_module == lib.dxgi_module &&
        lib.pfn_event_create && lib.pfn_event_close && lib.pfn_event_dup_fd &&
        lib.pfn_CreateDXGIFactory1 && lib.pfn_D3D11CreateDevice &&
        origin(lib.d3d11_module, "D3D11CreateDevice", getenv("NPT_D3D11_LIBRARY_PATH")) &&
        origin(lib.dxgi_module, "CreateDXGIFactory1", getenv("NPT_DXGI_LIBRARY_PATH"))) {
        ID3D11Device *device = NULL;
        ID3D11DeviceContext *immediate = NULL;
        D3D_FEATURE_LEVEL requested = D3D_FEATURE_LEVEL_11_0, level = 0;
        HRESULT hr = lib.pfn_D3D11CreateDevice(NULL, D3D_DRIVER_TYPE_HARDWARE,
            0, 0, &requested, 1, 7, &device, &level, &immediate);
        printf("dxmt abi=%u hr=0x%08x level=0x%x device=%d immediate=%d\n",
               DXN_ABI_VERSION, (unsigned)hr, (unsigned)level, !!device, !!immediate);
        result = (hr == 0 && device && immediate && level == requested) ? 0 : 3;
        if (immediate) npt_com_release(immediate);
        if (device) npt_com_release(device);
    }
    npt_library_fini(&lib);
    return result;
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc == 1)
            return check_dxmt();
        struct vulkan_library lib = {0};
        if (argc != 2 || !vkr_library_load(&lib))
            return 4;
        bool ok = origin(lib.handle, "vkGetInstanceProcAddr", argv[1]) &&
                  lib.GetInstanceProcAddr(VK_NULL_HANDLE, "vkCreateInstance");
        vkr_library_unload(&lib);
        if (ok) puts("mvk private=1 instance_proc=1");
        return ok ? 0 : 5;
    }
}
