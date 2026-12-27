#version 450

layout(location = 0) in vec3 point;
layout(location = 1) in uint frame;
layout(push_constant) uniform Object { uint id; } draw;
layout(location = 0) out vec3 position;
layout(location = 1) flat out vec3 pigment;
layout(location = 2) flat out uint tag;

// One turn is 64 integer ticks. Use the same Q10 quarter wave on every GPU.
float wave(uint tick) {
    const int q[17] = int[17](0, 100, 200, 297, 392, 483, 569, 650, 724,
                              792, 851, 903, 946, 980, 1004, 1019, 1024);
    uint i = tick & 31u;
    return float(q[min(i, 32u - i)]) * ((tick & 32u) == 0u ? 1.0 : -1.0) / 1024.0;
}

mat2 turn(uint tick) {
    float s = wave(tick), c = wave(tick + 16u);
    return mat2(c, s, -s, c);
}

void main() {
    uint t = frame & 63u;
    vec3 p = point;
    if (draw.id == 0u) {
        p.yz = turn(5u) * p.yz;
        p.xz = turn(t) * p.xz;
        position = vec3(0, 0, 6) + 1.18 * p;
        pigment = vec3(0.10, 0.91, 0.82);
        tag = 1u + t;
    } else if (draw.id == 9u) {
        // Last draw covers the center, but is entirely behind the first.
        p.xy = turn(64u - t) * p.xy;
        position = vec3(0, 0, 11.5) + 3.70 * p;
        pigment = vec3(0.97, 0.46, 0.10);
        tag = 65u + t;
    } else {
        uint orbit = t + 8u * (draw.id - 1u);
        float z = 6.5 + 0.85 * wave(orbit);
        vec2 offset = vec2(448, 246) * vec2(wave(orbit + 16u), wave(orbit));
        p.xz = turn(orbit + t) * p.xz;
        p.xy = turn(orbit * 3u) * p.xy;
        position = vec3(offset * (z / 600.0), z) + 0.53 * p;
        pigment = (draw.id & 1u) != 0u ? vec3(0.35, 0.59, 1) : vec3(0.97, 0.29, 0.23);
        tag = 128u + 8u * (t & 7u) + draw.id;
    }
    // Positive camera Z, focal length 600 pixels, near/far planes 1 and 21.
    gl_Position = vec4(position.xy * (vec2(600) / vec2(640, 360)),
                       1.05 * (position.z - 1.0), position.z);
}
