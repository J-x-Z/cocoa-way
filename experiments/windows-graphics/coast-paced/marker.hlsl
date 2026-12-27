// Return -1 outside the marker. The scalar code is also exercised by check.c.
float coast_marker(float px, float py, float t) {
    if (px < 8.0f || px >= 56.0f || py < 8.0f || py >= 32.0f) return -1.0f;
    uint col = ((uint)px - 8u) / 6u;
    uint row = ((uint)py - 8u) / 6u;
    uint n = (uint)(t * 960.0f + 0.5f);
    uint parity = n ^ (n >> 8u);
    parity ^= parity >> 4u;
    parity ^= parity >> 2u;
    parity ^= parity >> 1u;
    uint code = 0xb400u | ((parity & 1u) << 9u) | n;
    uint shift = col + 8u * (row & 1u);
    return (float)(((code >> shift) ^ (row >> 1u)) & 1u);
}
