#version 450

layout(location = 0) in vec3 position;
layout(location = 1) flat in vec3 pigment;
layout(location = 2) flat in uint tag;
layout(location = 0) out vec4 color;

void main() {
    // Flat facet normals in camera space, including the beveled shoulders.
    vec3 normal = normalize(cross(dFdy(position), dFdx(position)));
    vec3 light = normalize(vec3(0.56, -0.72, -1.0));
    float diffuse = max(0.0, dot(normal, light));
    vec3 halfVector = normalize(light - normalize(position));
    float shine = max(0.0, dot(normal, halfVector));
    shine *= shine;
    shine *= shine;
    shine *= shine;
    vec3 lit = pigment * (0.24 + 0.67 * diffuse) + vec3(0.09 * shine);
    // No blending. Alpha identifies the actual winning primitive and phase.
    color = vec4(lit, float(tag) / 255.0);
}
