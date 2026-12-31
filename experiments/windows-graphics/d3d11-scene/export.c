// Compile the same HLSL as scene.c without creating a GPU device or a window.
#define WIN32_LEAN_AND_MEAN
#define COBJMACROS
#include <windows.h>
#include <d3dcompiler.h>

static const unsigned char shader[] = {
#embed "scene.hlsl"
};

static int emit(int vertex) {
    static const char hex[] = "0123456789abcdef";
    static char line[2 * 65536 + 4];
    ID3DBlob *code = NULL;
    HRESULT hr = D3DCompile(shader, sizeof(shader), "scene.hlsl", NULL, NULL,
        vertex ? "vs_main" : "ps_main", vertex ? "vs_4_0" : "ps_4_0",
        D3DCOMPILE_ENABLE_STRICTNESS | D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &code, NULL);
    if (FAILED(hr) || !code) return 1;
    const unsigned char *data = ID3D10Blob_GetBufferPointer(code);
    SIZE_T size = ID3D10Blob_GetBufferSize(code);
    if (size < 32 || size > 65536) {
        ID3D10Blob_Release(code);
        return 2;
    }
    line[0] = vertex ? 'v' : 'p';
    line[1] = 's';
    line[2] = ' ';
    for (SIZE_T i = 0; i < size; ++i) {
        line[3 + 2*i] = hex[data[i] >> 4];
        line[4 + 2*i] = hex[data[i] & 15];
    }
    ID3D10Blob_Release(code);
    line[3 + size*2] = '\n';
    DWORD count = 0, length = (DWORD)(4 + size*2);
    return WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), line, length, &count, NULL) && count == length ? 0 : 3;
}

void mainCRTStartup(void) {
    int status = emit(1);
    ExitProcess(status ? status : emit(0));
}
