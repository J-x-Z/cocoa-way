static int software_hint(const char *name, unsigned vendor, unsigned device) {
    if (vendor == 0x1414 && device == 0x8c) return 1;
    const char *tokens[] = {"warp", "basic render", "basic display", "software",
                            "llvmpipe", "lavapipe", "softpipe", "swiftshader", "swrast"};
    for (unsigned i = 0; i < sizeof(tokens)/sizeof(tokens[0]); ++i) {
        for (const char *p = name; *p; ++p) {
            unsigned j = 0;
            while (tokens[i][j]) {
                char c = p[j];
                if (c >= 'A' && c <= 'Z') c += 'a' - 'A';
                if (c != tokens[i][j]) break;
                ++j;
            }
            if (!tokens[i][j]) return 1;
        }
    }
    return 0;
}
