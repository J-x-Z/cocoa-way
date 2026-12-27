// Included by the patched scene.c only. No additional GPU copy or file I/O while mapped.
static unsigned capture;
static BYTE snapshots[3][HEIGHT][WIDTH * 4];
static_assert(sizeof(snapshots[0]) == 2073600);

static int save_capture(void) {
    static const wchar_t *const names[] = {L"0.rgba", L"60.rgba", L"120.rgba"};
    HANDLE files[3];
    unsigned opened = 0;
    int ok = 1;

    // Reserve all names before writing anything. Never reopen or unlink by path.
    for (; opened < 3; ++opened) {
        files[opened] = CreateFileW(names[opened], GENERIC_WRITE | DELETE, 0, NULL,
                                    CREATE_NEW, FILE_ATTRIBUTE_NORMAL, NULL);
        if (files[opened] == INVALID_HANDLE_VALUE) {
            out("error=capture_create frame=%u win32=%lu\n", opened * 60, GetLastError());
            ok = 0;
            break;
        }
    }
    for (unsigned i = 0; ok && i < 3; ++i) {
        DWORD written = 0;
        if (!WriteFile(files[i], snapshots[i], sizeof(snapshots[i]), &written, NULL)) {
            out("error=capture_write frame=%u win32=%lu\n", i * 60, GetLastError());
            ok = 0;
        } else if (written != sizeof(snapshots[i])) {
            out("error=capture_short frame=%u bytes=%lu\n", i * 60, written);
            ok = 0;
        } else if (!FlushFileBuffers(files[i])) {
            out("error=capture_flush frame=%u win32=%lu\n", i * 60, GetLastError());
            ok = 0;
        }
    }
    if (!ok) {
        FILE_DISPOSITION_INFO drop = {.DeleteFile = TRUE};
        for (unsigned i = 0; i < opened; ++i)
            if (!SetFileInformationByHandle(files[i], FileDispositionInfo, &drop, sizeof(drop)))
                out("error=capture_cleanup frame=%u win32=%lu\n", i * 60, GetLastError());
    }
    for (unsigned i = 0; i < opened; ++i) {
        if (!CloseHandle(files[i])) {
            out("error=capture_close frame=%u win32=%lu\n", i * 60, GetLastError());
            ok = 0;
        }
    }
    return ok;
}
