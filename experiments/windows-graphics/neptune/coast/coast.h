#pragma once
#include <stdio.h>
#include "npt_library.h"
#include "npt_com.h"
#include "npt_context.h"
#include "neptune-protocol/npt_protocol_defs.h"

enum {
    WIDTH = 960, HEIGHT = 540, PERIOD = 960, FRAMES = 121, EVERY = 60,
    SAMPLES = 3, ROW_BYTES = WIDTH * 4, RGBA_BYTES = ROW_BYTES * HEIGHT,
    MAX_PITCH = 8192, MAX_CSO = 65536,
};
_Static_assert(FRAMES == 1 + 2 * EVERY && SAMPLES == 3 && RGBA_BYTES == 2073600,
               "Coast validation samples 0, 60, 120");

struct shader {
    uint32_t size;
    uint8_t data[MAX_CSO];
};

struct inputs {
    struct shader vs, ps;
};

static const D3D_FEATURE_LEVEL levels[] = {
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0,
};
static const D3D11_VIEWPORT viewport = {0, 0, WIDTH, HEIGHT, 0, 1};
static const D3D11_BUFFER_DESC cb_desc = {
    .ByteWidth = 16, .Usage = D3D11_USAGE_DEFAULT, .BindFlags = D3D11_BIND_CONSTANT_BUFFER,
};
static const FLOAT black[4] = {0, 0, 0, 1};

static inline D3D11_TEXTURE2D_DESC texture_desc(bool staging)
{
    return (D3D11_TEXTURE2D_DESC){
        .Width = WIDTH, .Height = HEIGHT, .MipLevels = 1, .ArraySize = 1,
        .Format = DXGI_FORMAT_R8G8B8A8_UNORM, .SampleDesc = {1, 0},
        .Usage = staging ? D3D11_USAGE_STAGING : D3D11_USAGE_DEFAULT,
        .BindFlags = staging ? 0 : D3D11_BIND_RENDER_TARGET,
        .CPUAccessFlags = staging ? D3D11_CPU_ACCESS_READ : 0,
    };
}

struct backend {
    bool (*start)(const struct inputs *in);
    bool (*draw)(const FLOAT cb[4]);
    bool (*read)(uint8_t *rgba);
    bool (*stop)(void);
};

extern const struct backend control, npt2;
bool pack_rows(uint8_t *rgba, const void *src, uint32_t pitch, size_t size);
