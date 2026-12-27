#version 450
layout(location = 0) out vec4 color;
layout(push_constant) uniform FramePattern {
    uint frame;
} pattern;
void main() {
#ifdef G2_BENCH
    // Keep the window steady. Frame parity and input are independent.
#if G2_FULL_HD
    const ivec2 size = ivec2(1920, 1080);
#else
    const ivec2 size = ivec2(1280, 720);
#endif
    ivec2 p = ivec2(gl_FragCoord.xy);
    color = vec4(0.04 + 0.18 * gl_FragCoord.x / float(size.x), 0.12, 0.24, 1.0);
    if ((p.x == 0 || p.x == size.x - 1) && (p.y == 0 || p.y == size.y - 1)) {
        bool red = ((p.x == 0) != (p.y == 0)) != ((pattern.frame & 1u) != 0u);
        color = red ? vec4(1, 0, 0, 1) : vec4(0, 1, 0, 1);
    }
    if (all(lessThan(abs(p - size / 2), ivec2(8)))) {
        color = vec4((pattern.frame & 2u) != 0u ? 1.0 : 0.0,
                     (pattern.frame & 4u) != 0u ? 1.0 : 0.0, 0.0, 1.0);
    }
#else
    bool red = ((gl_FragCoord.x < 16.0) != (gl_FragCoord.y < 16.0)) != ((pattern.frame & 1u) != 0u);
    color = red ? vec4(1, 0, 0, 1) : vec4(0, 1, 0, 1);
    if ((pattern.frame & 0x80000000u) != 0u) {
        uvec2 point = uvec2((pattern.frame >> 1u) & 31u, (pattern.frame >> 6u) & 31u);
        vec2 delta = abs(gl_FragCoord.xy - vec2(point) - vec2(0.5));
        if (max(delta.x, delta.y) <= 2.0) color = vec4(0, 0.25, 1, 1);
    }
#endif
}
