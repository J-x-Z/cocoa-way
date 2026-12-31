// Runs inside the disposable EFI application, not in the host window.
// Each new GOP pattern requires the preceding key to have reached ConIn.
typedef struct { uint16_t scan, key; } stroke;
typedef struct { void *reset; uint64_t (*read)(void *, stroke *); } console_input;

static uint32_t pixel(uint32_t color, uint32_t format) {
    if (format == 1) return color;
    return (color & 0xff00) | ((color & 255) << 16) | (color >> 16);
}

static int console_test(system_table *st, graphics *g) {
    static const uint32_t colors[] = {0x4389ee, 0x18bbad, 0xf1b045, 0x78d491};
    static const uint16_t keys[] = {'a', 'z', 13};
    console_input *in = st->consoles[1];
    display_mode *d = g->mode;
    if (!in || !in->read || !d || !d->info || !d->base || !st->boot->stall) return 0;
    mode_info info = *d->info;
    if (info.format > 1 || info.width < 640 || info.height < 480 ||
        info.width > info.pitch || info.pitch > 8192 || info.height > 4096 ||
        4ULL * info.height * info.pitch > d->length) return 0;
    volatile uint32_t *fb = (volatile uint32_t *)d->base;
    uint32_t w = info.width, h = info.height;
    for (unsigned stage = 0; stage < 4; stage++) {
        uint32_t accent = pixel(colors[stage], info.format);
        uint32_t dark = pixel(0x101924, info.format);
        uint32_t track = pixel(0x24364d, info.format);
        for (uint32_t y = 0; y < h; y++) {
            for (uint32_t x = 0; x < w; x++) {
                int band = y >= 3*h/8 && y < 5*h/8 && x >= w/4 && x < 3*w/4;
                int progress = y >= 11*h/16 && y < 11*h/16 + 10 && x >= w/4 && x < 3*w/4;
                uint32_t color = dark;
                if (band) color = accent;
                if (progress) color = x < w/4 + (stage + 1)*w/8 ? accent : track;
                fb[y * info.pitch + x] = color;
            }
        }
        __asm__ volatile("dsb sy" ::: "memory");
        serial("CW_PATTERN "); digits(stage); serial("\r\n");
        if (stage == 3) return st->boot->stall(400000) == 0;
        unsigned i;
        for (i = 0; i < 320; i++) {
            stroke key = {0};
            uint64_t status = in->read(in, &key);
            if (!status) {
                serial("CW_KEY "); digits(key.key); serial("\r\n");
                if (key.scan || key.key != keys[stage]) return 0;
                break;
            }
            if (status != 0x8000000000000006ULL || st->boot->stall(16000)) return 0;
        }
        if (i == 320) return 0;
    }
    return 0;
}
