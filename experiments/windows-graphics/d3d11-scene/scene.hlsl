// A fixed-step coastal drive. All geometry and colour come from the frame index.
cbuffer Frame : register(b0) {
    float2 invSize;
    float phase;
    float aspect;
};

float4 vs_main(uint id : SV_VertexID) : SV_Position {
    float2 p = float2((id << 1) & 2, id & 2);
    return float4(p * float2(2, -2) + float2(-1, 1), 0, 1);
}

float ridge(float x) {
    return abs(frac(x) * 2.0 - 1.0);
}

float4 ps_main(float4 pos : SV_Position) : SV_Target {
    float2 uv = pos.xy * invSize;
    float x = (uv.x - 0.5) * aspect;
    float y = uv.y - 0.46;
    float sway = ridge(phase * 2.0) - 0.5;
    float2 sun = float2(x - 0.28 + sway * 0.08, y + 0.145);
    float d = dot(sun, sun);
    float3 light = float3(1.0, 0.68, 0.33);
    float3 sky = lerp(float3(1.0, 0.51, 0.29), float3(0.12, 0.23, 0.47), saturate(-y * 2.45));
    sky += light * (0.004 / (0.012 + d));
    sky = lerp(sky, float3(1.0, 0.98, 0.75), saturate((0.009 - d) * 2500.0));

    float a = x - sway * 0.10;
    float b = x - sway * 0.21;
    float farHill = 0.135 * ridge(2.4 * a) + 0.035 * ridge(6.7 * a + 0.3);
    float hill = 0.08 * ridge(3.1 * b + 0.6) + 0.016 * ridge(17.0 * b);
    sky = lerp(sky, float3(0.50, 0.30, 0.37), saturate((y + farHill) * 450.0));
    sky = lerp(sky, float3(0.20, 0.19, 0.31), saturate((y + hill) * 450.0));
    if (y < 0.0) return float4(sky, 1.0);

    float depth = 1.0 / (0.025 + y);
    float u = abs(x * depth - sway * (0.95 - 1.7 * y));
    float z = depth * 0.9 - 32.0 * phase;
    float foam = saturate((0.12 - ridge(z * 3.0 + ridge(x * 7.0))) * 10.0);
    float3 sea = lerp(float3(0.45, 0.63, 0.68), float3(0.04, 0.36, 0.42), y * 1.8);
    sea += foam * (0.09 + light * saturate(1.0 - abs(sun.x) * 5.0));
    float3 road = float3(0.115, 0.12, 0.19) + 0.035 * ridge(z * 5.0);
    float edge = saturate((0.055 - abs(u - 0.96)) * 75.0);
    road = lerp(road, lerp(light, float3(0.91, 0.23, 0.16), saturate((frac(z * 2.0) - 0.5) * 50.0)), edge);
    float dash = saturate((0.018 - u) * 120.0) * saturate((frac(z) - 0.45) * 55.0);
    road = lerp(road, float3(1.0, 0.95, 0.81), dash);
    float3 ground = lerp(road, sea, saturate((u - 1.02) * 60.0));
    return float4(lerp(sky, ground, saturate(y * 30.0)), 1.0);
}
