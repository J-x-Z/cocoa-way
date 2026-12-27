/* Only the opt-in archive wraps the first renderer open. No Vulkan calls. */
#include "Shim.h"
#include <CommonCrypto/CommonDigest.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#define PROVIDER G2_VEE_MVK_DIR "/libMoltenVK.dylib"

int g2_vee_renderer_open(G2Renderer **out, uint32_t wire, G2RendererCaps *caps);

static bool pinned_file(void)
{
    int fd = open(PROVIDER, O_RDONLY | O_CLOEXEC | O_NOFOLLOW);
    if (fd < 0) return false;
    struct stat st;
    CC_SHA256_CTX context;
    unsigned char buffer[32768], hash[CC_SHA256_DIGEST_LENGTH];
    char hex[2 * CC_SHA256_DIGEST_LENGTH + 1];
    bool ok = fstat(fd, &st) == 0 && S_ISREG(st.st_mode) && st.st_size == 10974064 &&
              st.st_uid == getuid() && st.st_nlink == 1 && !(st.st_mode & 0022);
    CC_SHA256_Init(&context);
    while (ok) {
        ssize_t n = read(fd, buffer, sizeof(buffer));
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) { ok = n == 0; break; }
        CC_SHA256_Update(&context, buffer, (CC_LONG)n);
    }
    close(fd);
    CC_SHA256_Final(hash, &context);
    for (size_t i = 0; i < sizeof(hash); ++i)
        snprintf(hex + 2 * i, 3, "%02x", hash[i]);
    return ok && !strcmp(hex, G2_VEE_MVK_SHA256);
}

static bool load_provider(void)
{
    /* Keep this reference for the lifetime of the isolated Host. The pinned
     * vkr_library_load() opens the same first soname, not an ICD manifest. */
    static void *provider;
    if (provider) return true;
    const char *search = getenv("DYLD_LIBRARY_PATH");
    if (!search || strcmp(search, G2_VEE_MVK_DIR) || !pinned_file()) return false;
    char path[PATH_MAX];
    if (!realpath(G2_VEE_MVK_DIR "/libvulkan.dylib", path) || strcmp(path, PROVIDER) ||
        !realpath(G2_VEE_MVK_DIR "/libvulkan.1.dylib", path) || strcmp(path, PROVIDER))
        return false;
    void *handle = dlopen("libvulkan.dylib", RTLD_NOW | RTLD_LOCAL);
    if (!handle) return false;
    void *proc = dlsym(handle, "vkGetInstanceProcAddr");
    Dl_info image = {0};
    if (!proc || !dladdr(proc, &image) || !image.dli_fname ||
        !realpath(image.dli_fname, path) || strcmp(path, PROVIDER)) {
        dlclose(handle);
        return false;
    }
    provider = handle;
    fprintf(stderr, "G2_VEE_MVK_LOADED sha256=%s\n", G2_VEE_MVK_SHA256);
    return true;
}

int g2_renderer_open(G2Renderer **out, uint32_t wire, G2RendererCaps *caps)
{
    if (!out || !caps) return EINVAL;
    if (!load_provider()) {
        *out = NULL;
        memset(caps, 0, sizeof(*caps));
        fprintf(stderr, "G2_VEE_MVK_REJECT expected pinned Vee vee7 library and search path\n");
        return ENOTSUP;
    }
    return g2_vee_renderer_open(out, wire, caps);
}
