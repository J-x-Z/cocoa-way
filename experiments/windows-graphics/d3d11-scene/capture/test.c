// Host-only test: use the actual patched parser, sample loop and writer with API doubles.
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <wchar.h>

enum { WIDTH = 960, HEIGHT = 540, MAX_FRAMES = 100000, STRIDE = WIDTH * 4 + 13 };
typedef unsigned char BYTE;
typedef unsigned long DWORD;
typedef int HANDLE, HRESULT;
typedef long long LONGLONG;
typedef struct { int DeleteFile; } FILE_DISPOSITION_INFO;
typedef struct { const BYTE *pData; unsigned RowPitch; } D3D11_MAPPED_SUBRESOURCE;
enum { GENERIC_WRITE = 1, DELETE = 2, CREATE_NEW = 3, FILE_ATTRIBUTE_NORMAL = 4,
       FileDispositionInfo = 5, INVALID_HANDLE_VALUE = -1, TRUE = 1 };
static BYTE input[HEIGHT][STRIDE], expected[3][HEIGHT][WIDTH * 4];
static D3D11_MAPPED_SUBRESOURCE source = {input[0], STRIDE};
static int mapped, opened, writes, deleted, closed, errors;
static enum { NONE, EXISTS, WRITE, SHORT, FLUSH, CLOSE } fault;

#define ID3D11DeviceContext_CopyResource(...) assert(!mapped)
#define ID3D11DeviceContext_Map(a,b,c,d,e,dst) (*(dst) = source, mapped = 1, 0)
#define ID3D11DeviceContext_Unmap(...) do { assert(mapped); mapped = 0; } while (0)
#define CHECK(op) do { if ((op) != 0) return 0; } while (0)
#define GetLastError() 5UL
static void out(const char *fmt, ...) { (void)fmt; ++errors; }

static HANDLE CreateFileW(const wchar_t *name, int access, int share, void *sa, int create,
                          int attributes, void *template) {
    static const wchar_t *names[] = {L"0.rgba", L"60.rgba", L"120.rgba"};
    assert(!mapped && opened < 3 && !wcscmp(names[opened], name));
    assert(access == (GENERIC_WRITE | DELETE) && !share && !sa && create == CREATE_NEW);
    assert(attributes == FILE_ATTRIBUTE_NORMAL && !template);
    if (fault == EXISTS && opened == 2) return INVALID_HANDLE_VALUE;
    return opened++;
}

static int WriteFile(HANDLE h, const void *data, DWORD size, DWORD *written, void *overlap) {
    assert(!mapped && opened == 3 && h == writes && !overlap);
    assert(size == 2073600 && !memcmp(data, expected[h], size));
    ++writes;
    *written = size - (fault == SHORT && h == 1);
    return !(fault == WRITE && h == 1);
}

static int FlushFileBuffers(HANDLE h) { return !(fault == FLUSH && h == 2); }
static int SetFileInformationByHandle(HANDLE h, int kind, FILE_DISPOSITION_INFO *info, DWORD size) {
    assert(h < opened && kind == FileDispositionInfo && size == sizeof(*info) && info->DeleteFile);
    deleted |= 1 << h;
    return 1;
}
static int CloseHandle(HANDLE h) { assert(h == closed++); return !(fault == CLOSE && h == 0); }

#include "capture.h"
#include "options.inc"
#include "sample.inc"

int main(void) {
    wchar_t *args[] = {L"coast", L"--frames", L"121", L"--sync", L"0", L"--sample-every", L"60",
                       L"--offscreen", L"1", L"--capture", L"1"};
    assert(options(9, args) && !capture);
    Row r = {0};
    input[0][0] = 99;
    assert(sample(&r, 0) && !mapped && !snapshots[0][0][0]);
    assert(options(11, args) && capture);
    for (int i = 2; i <= 10; i += 2) {
        wchar_t *saved = args[i];
        args[i] = L"2";
        assert(!options(11, args));
        args[i] = saved;
        assert(options(11, args));
    }
    args[8] = L"0";
    assert(options(11, args));
    assert(!sample(&r, 1) && !mapped && !sample(&r, 180) && !mapped);
    source.RowPitch = WIDTH * 4 - 1;
    assert(!sample(&r, 0) && !mapped);
    source.RowPitch = STRIDE;

    for (unsigned i = 0; i < 3; ++i) {
        memset(input, 0xee, sizeof(input));
        uint64_t hash = UINT64_C(14695981039346656037);
        for (unsigned y = 0; y < HEIGHT; ++y) {
            for (unsigned x = 0; x < WIDTH * 4; ++x) {
                BYTE b = (BYTE)(x + 17*y + 31*i);
                input[y][x] = expected[i][y][x] = b;
                hash = (hash ^ b) * UINT64_C(1099511628211);
            }
        }
        Row row = {0};
        assert(sample(&row, 60*i) && !mapped && row.hash == hash && row.sampled && row.different);
    }
    memset(input, 0, sizeof(input)); // Mapped memory is gone before the first WriteFile.
    for (fault = NONE; fault <= CLOSE; ++fault) {
        opened = writes = deleted = closed = errors = 0;
        assert(save_capture() == (fault == NONE));
        assert(closed == opened && errors == (fault != NONE));
        if (fault == EXISTS) assert(!writes && deleted == 3);
        else if (fault == NONE || fault == CLOSE) assert(writes == 3 && !deleted);
        else assert(deleted == 7);
    }
    puts("PASS host double: opt-in, bounds, padded RGBA/FNV x3, collision, write/short/flush/close");
}
