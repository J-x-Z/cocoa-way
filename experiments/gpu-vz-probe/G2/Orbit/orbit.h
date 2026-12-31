#include <stddef.h>

enum { ORBIT_DRAWS = 10, ORBIT_INDICES = 192, ORBIT_CYCLE = 64 };

// One coherent allocation. The transfer writes only [0, BYTES), never this tail.
struct orbit_mesh {
    float point[34][3];
    uint16_t index[ORBIT_INDICES];
    uint32_t frame;
};
_Static_assert(sizeof(struct orbit_mesh) == 796, "unexpected vertex/index layout");

static void orbit_upload(void *mapping)
{
    // Four octagonal rings, two cap centers and three bands of quads.
    static const int xy[8][2] = {
        {256, 0}, {181, 181}, {0, 256}, {-181, 181},
        {-256, 0}, {-181, -181}, {0, -256}, {181, -181}
    };
    static const float z[] = {-0.625f, -0.375f, 0.375f, 0.625f};
    struct orbit_mesh m = {0};
    unsigned n = 0;
    for (unsigned ring = 0; ring < 4; ++ring) {
        float radius = ring == 0 || ring == 3 ? 0.75f : 1.0f;
        for (unsigned i = 0; i < 8; ++i) {
            unsigned a = ring * 8 + i, b = ring * 8 + ((i + 1) & 7);
            m.point[a][0] = xy[i][0] * radius / 256;
            m.point[a][1] = xy[i][1] * radius / 256;
            m.point[a][2] = z[ring];
            if (ring < 3) {
                m.index[n++] = a; m.index[n++] = b; m.index[n++] = a + 8;
                m.index[n++] = b; m.index[n++] = b + 8; m.index[n++] = a + 8;
            }
            if (ring == 0 || ring == 3) {
                m.index[n++] = ring == 0 ? 32 : 33;
                m.index[n++] = ring == 0 ? b : a;
                m.index[n++] = ring == 0 ? a : b;
            }
        }
    }
    m.point[32][2] = z[0];
    m.point[33][2] = z[3];
    memcpy((uint8_t *)mapping + BYTES, &m, sizeof(m));
}

static const VkVertexInputBindingDescription orbit_bindings[] = {
    {0, 3 * sizeof(float), VK_VERTEX_INPUT_RATE_VERTEX},
    {1, sizeof(uint32_t), VK_VERTEX_INPUT_RATE_INSTANCE},
};
static const VkVertexInputAttributeDescription orbit_attributes[] = {
    {0, 0, VK_FORMAT_R32G32B32_SFLOAT, 0},
    {1, 1, VK_FORMAT_R32_UINT, 0},
};

static void orbit_draw(VkCommandBuffer cmd, VkPipelineLayout layout, VkBuffer buffer)
{
    const VkBuffer buffers[] = {buffer, buffer};
    const VkDeviceSize offsets[] = {BYTES, BYTES + offsetof(struct orbit_mesh, frame)};
    vkCmdBindVertexBuffers(cmd, 0, 2, buffers, offsets);
    vkCmdBindIndexBuffer(cmd, buffer, BYTES + offsetof(struct orbit_mesh, index), VK_INDEX_TYPE_UINT16);
    for (uint32_t id = 0; id < ORBIT_DRAWS; ++id) {
        vkCmdPushConstants(cmd, layout, VK_SHADER_STAGE_VERTEX_BIT, 0, sizeof(id), &id);
        vkCmdDrawIndexed(cmd, ORBIT_INDICES, 1, 0, 0, 0);
    }
}

struct orbit_stats {
    uint32_t digest, covered, changes, previous;
    uint32_t center[ORBIT_CYCLE];
};

static const uint8_t *orbit_at(const uint8_t *pixels, unsigned x, unsigned y)
{
    return pixels + (y * WIDTH + x) * 4;
}

static int orbit_probe(struct orbit_stats *stats, const uint8_t *pixels, uint32_t frame)
{
    const unsigned t = frame % ORBIT_CYCLE;
    const uint8_t *front = orbit_at(pixels, WIDTH / 2, HEIGHT / 2);
    const uint8_t *back = orbit_at(pixels, WIDTH / 2 + 166, HEIGHT / 2);
    if (front[3] != t + 1 || front[1] < front[0] + 40 ||
        back[3] != t + 65 || back[0] < back[2] + 40) return 0;
    uint32_t rgb = (front[0] << 16) | (front[1] << 8) | front[2];
    if (frame >= ORBIT_CYCLE && stats->center[t] != rgb) return 0;
    stats->center[t] = rgb;
    if (frame && rgb != stats->previous) ++stats->changes;
    stats->previous = rgb;

    // Sample each corner guard and a 40 x 22 interior lattice, not a full CPU scan.
    for (unsigned i = 0; i < 4; ++i) {
        for (unsigned y = 0; y < 4; ++y) {
            for (unsigned x = 0; x < 4; ++x) {
                const uint8_t *p = orbit_at(pixels, i & 1 ? WIDTH - 1 - x : x, i & 2 ? HEIGHT - 1 - y : y);
                if (p[0] || p[1] || p[2] || p[3] != 255) return 0;
            }
        }
    }
    unsigned covered = 0, satellites = 0;
    unsigned first = 129 + 8 * (t & 7);
    if ((t & 7) == 0) {
        // A different satellite crosses each axis every eighth tick.
        static const int axis[4][2] = {{448, 0}, {0, 246}, {-448, 0}, {0, -246}};
        for (unsigned i = 0; i < 4; ++i) {
            const uint8_t *p = orbit_at(pixels, WIDTH / 2 + axis[i][0], HEIGHT / 2 + axis[i][1]);
            if (p[3] != first + ((2 * i + 8 - t / 8) & 7)) return 0;
        }
    }
    for (unsigned y = 24; y < HEIGHT; y += 32) {
        for (unsigned x = 16; x < WIDTH; x += 32) {
            const uint8_t *p = orbit_at(pixels, x, y);
            if (p[3] == 255) {
                if (p[0] || p[1] || p[2]) return 0;
                continue;
            }
            if (!(p[0] | p[1] | p[2])) return 0;
            if (p[3] >= first && p[3] < first + 8) satellites |= 1u << (p[3] - first);
            else if (p[3] != t + 1 && p[3] != t + 65) return 0;
            ++covered;
        }
    }
    if (satellites != 255 || covered < 120 || covered > 380) return 0;
    stats->covered += covered;
    // FNV-1a over interior RGBA probes only. Ignore rasterization at silhouette edges.
    for (unsigned i = 0; i < 4; ++i) {
        stats->digest = (stats->digest ^ front[i]) * UINT32_C(16777619);
        stats->digest = (stats->digest ^ back[i]) * UINT32_C(16777619);
    }
    return 1;
}
