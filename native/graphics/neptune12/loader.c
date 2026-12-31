#include "host.h"
#include <dlfcn.h>

#ifndef CW_MOLTENVK_PATH
#define CW_MOLTENVK_PATH "@rpath/libMoltenVK.dylib"
#endif

/* Keep the module alive past the last device and all deferred vkd3d work. */
PFN_vkGetInstanceProcAddr cwsi_mvk(void) {
    void *lib=dlopen(CW_MOLTENVK_PATH,RTLD_NOW|RTLD_LOCAL);
    return lib?(PFN_vkGetInstanceProcAddr)dlsym(lib,"vkGetInstanceProcAddr"):NULL;
}
