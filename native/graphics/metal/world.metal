#include <metal_stdlib>
using namespace metal;

struct CWWorldVertex {
    packed_float3 position;
    packed_float2 uv;
};
struct CWWorldCamera {
    float4 right, up, depth, forward;
};
static_assert(sizeof(CWWorldVertex) == 20, "xyzuv ABI");
static_assert(sizeof(CWWorldCamera) == 64, "camera ABI");

struct CWWorldVarying {
    float4 position [[position]];
    float2 uv;
};

vertex CWWorldVarying cw_world_vertex(uint index [[vertex_id]],
                                      const device CWWorldVertex *vertices [[buffer(0)]],
                                      constant CWWorldCamera &camera [[buffer(1)]]) {
    const float4 p = float4(float3(vertices[index].position), 1.0f);
    // Metal and D3D both use the [0,w] depth convention and a top-left viewport.
    return {float4(dot(camera.right, p), dot(camera.up, p),
                   dot(camera.depth, p), dot(camera.forward, p)),
            float2(vertices[index].uv)};
}

struct CWWorldMaterial {
    texture2d<float> albedo [[id(0)]];
};

static inline float4 cw_world_sample(texture2d<float> albedo, float2 uv) {
    constexpr sampler pointRepeat(coord::normalized, address::repeat, filter::nearest);
    return albedo.sample(pointRepeat, uv, level(0.0f));
}

fragment float4 cw_world_fragment(CWWorldVarying in [[stage_in]],
                                  constant CWWorldMaterial &material [[buffer(0)]]) {
    return cw_world_sample(material.albedo, in.uv);
}

// Direct path for devices without the indirect/argument-buffer pipeline.
fragment float4 cw_world_texture(CWWorldVarying in [[stage_in]],
                                 texture2d<float> albedo [[texture(0)]]) {
    return cw_world_sample(albedo, in.uv);
}
