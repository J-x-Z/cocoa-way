/* SCENE12, one authorized app-local Windows x64 path. The visible window
 * belongs to the host. The hidden HWND is the guest DXGI window identity. */
#include "client.inc"
#include "factory.h"
#include "window.h"
#include "wire.h"
#include "close_port.h"

/* Only the pinned application-local renderer resolves this ABI. The
 * call is synchronous on its context creator, never under DllMain. */
__declspec(dllexport) HRESULT WINAPI CWNeptuneContextReadyV1(uint32_t context)
{
    return cwn_close_prepare(context,20000);
}

enum { IDLE_MS=15000 };
static HANDLE stop_event; /* borrowed until terminal close, never reset */
static bool woke, quit;

static void messages(void)
{
    MSG m;
    for (unsigned n=0;n<64 && PeekMessageW(&m,NULL,0,0,PM_REMOVE);++n) {
        if (m.message==WM_QUIT) { quit=true; break; }
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
}

static int check_stop(void)
{
    messages();
    if (woke) return 0;
    DWORD r=WaitForSingleObject(stop_event,0);
    if (r==WAIT_OBJECT_0) woke=true;
    else if (r!=WAIT_TIMEOUT) {
        stage="ClosePoll";
        return r==WAIT_FAILED ? win_error(76) : failure(76,E_UNEXPECTED);
    }
    return 0;
}

/* With a fence, a STOP only inhibits further work: it cannot complete the
 * fence. Remove the latched manual-reset handle from the wait set and keep
 * the original absolute budget even during a flood of window messages. */
static DWORD wait_ui(HANDLE fence, DWORD budget)
{
    ULONGLONG start=GetTickCount64();
    for (;;) {
        if (!fence && (woke || quit)) return WAIT_OBJECT_0;
        HANDLE handles[2];
        DWORD n=0;
        if (fence) handles[n++]=fence;
        if (!woke) handles[n++]=stop_event;
        ULONGLONG elapsed=GetTickCount64()-start;
        if (elapsed>=budget) return WAIT_TIMEOUT;
        DWORD r=MsgWaitForMultipleObjectsEx(n,handles,budget-(DWORD)elapsed,
                                            QS_ALLINPUT,MWMO_INPUTAVAILABLE);
        if (r==WAIT_OBJECT_0+n) messages();
        else if (r==WAIT_OBJECT_0 && fence) return WAIT_OBJECT_0;
        else if (!woke && r==WAIT_OBJECT_0+(fence!=NULL)) woke=true;
        else return r;
    }
}

#include "scene_core.inc"

static_assert(WIDTH==960 && HEIGHT==540 && BANKS==2 && FRAMES==384 && STEPS==96);
static_assert((int)COLOR==(int)CWN_RGBA && (int)BANKS==(int)CWN_BUFFERS);

static int frame(struct slot *s, unsigned i)
{
    const unsigned draws=app.draws, binds=app.binds, indices=app.indices;
    NEXT(record(s,i/STEPS,i%STEPS));
    int rc=check_stop();
    if (rc || woke || quit) {
        /* No ExecuteCommandLists, no ticket and no credit for this recording. */
        app.draws=draws;
        app.binds=binds;
        app.indices=indices;
        stage="DiscardList";
        HRESULT hr=ID3D12GraphicsCommandList_Close(s->list);
        if (hr!=S_OK) return failure(45,hr);
        if (rc) stage="ClosePoll";
        return rc;
    }
    NEXT(execute(s));
    ++app.submitted;
    HRESULT hr=IDXGISwapChain3_Present(app.chain,app.sync,0);
    if (hr==S_OK) ++app.presented;
    /* Never retry Present; even a rejected Present follows an executed list. */
    rc=signal_slot(s);
    if (hr!=S_OK) {
        stage="Present";
        return failure(69,hr);
    }
    return rc;
}

static int play(void)
{
    int rc=0;
    report("phase=present frames=%u buffers=%u sync=%u displayed=unknown\n",
           FRAMES,BANKS,app.sync);
    for (unsigned i=0;i<FRAMES;i++) {
        rc=check_stop();
        if (rc || woke || quit) break;
        unsigned b=IDXGISwapChain3_GetCurrentBackBufferIndex(app.chain);
        if (b>=BANKS || b!=i%BANKS) {
            stage="GetCurrentBackBufferIndex";
            rc=failure(68,E_UNEXPECTED);
            break;
        }
        struct slot *s=app.slot+b;
        NEXT(wait_ticket(s->ticket));
        rc=check_stop();
        if (rc || woke || quit) break;
        rc=frame(s,i);
        if (rc || woke || quit) break;
    }
    if (app.unfenced) return rc ? rc : failure(74,E_UNEXPECTED);
    const char *where=stage;
    NEXT(wait_ticket(app.last));
    stage=where;
    return rc;
}

static int totals(void)
{
    /* Independent counts from the four pinned views, including partial poses. */
    static const unsigned expected[POSES][3]={
        {45,18,2160}, {116,27,6198}, {45,28,3633}, {92,23,3510}
    };
    unsigned draws=0,binds=0,indices=0,left=app.submitted;
    for (unsigned p=0;p<POSES;p++) {
        unsigned n=left>STEPS ? STEPS : left;
        draws+=n*expected[p][0];
        binds+=n*expected[p][1];
        indices+=n*expected[p][2];
        left-=n;
    }
    UINT count=0;
    stage="Totals";
    HRESULT hr=IDXGISwapChain3_GetLastPresentCount(app.chain,&count);
    if (hr!=S_OK || left || app.submitted!=app.presented || app.presented!=count ||
        draws!=app.draws || binds!=app.binds || indices!=app.indices ||
        app.unfenced || app.completed!=app.last || app.last!=app.submitted+1)
        return failure(72,hr==S_OK ? E_UNEXPECTED : hr);
    return 0;
}

static int run(void)
{
    int argc=0;
    WCHAR **argv=CommandLineToArgvW(GetCommandLineW(),&argc);
    if (!argv) return win_error(2);
    bool valid=argc==2 && !wcscmp(argv[1],L"--neptune-window");
    LocalFree(argv);
    if (!valid) {
        stage="arguments";
        report("usage: CWSCENE.EXE --neptune-window\n");
        return 2;
    }

    begin("System32");
    if (!SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)) return win_error(51);
    app.visible=true;
    app.sync=1;
    report("scene12=1 arch=x86_64 mode=neptune-window api=CWCreateNptDevice min_fl=0xb000 warp_fallback=0\n");
    NEXT(load_scene());
    NEXT(open_device());
    NEXT(pipeline());
    NEXT(swapchain());
    begin("CWNeptuneCloseEvent");
    stop_event=CWNeptuneCloseEvent(app.chain);
    if (!stop_event) return failure(76,DXGI_ERROR_UNSUPPORTED);
    NEXT(check_stop());
    if (!woke && !quit) {
        NEXT(targets());
        NEXT(upload());
        NEXT(play());
        NEXT(totals());
    }
    NEXT(check_stop());
    if (!woke && !quit) {
        stage="AwaitClose";
        report("phase=idle present_ok=%u fence=%llu wait_ms=%u\n",app.presented,app.completed,IDLE_MS);
        DWORD r=wait_ui(NULL,IDLE_MS);
        if (r==WAIT_FAILED) return win_error(76);
        if (r==WAIT_TIMEOUT) return failure(77,HRESULT_FROM_WIN32(ERROR_TIMEOUT));
        if (r!=WAIT_OBJECT_0) return failure(76,E_UNEXPECTED);
    }
    /* A local quit is not proof of a host request. In particular, CLOSE
     * itself may prompt a final STOP from the ring after our deadline. */
    if (!woke) { stage="LocalQuit"; return failure(67,E_ABORT); }
    stage="GetDeviceRemovedReason";
    HRESULT hr=ID3D12Device_GetDeviceRemovedReason(app.device);
    return hr==S_OK ? 0 : failure(71,hr);
}

int main(void)
{
    SetErrorMode(SEM_FAILCRITICALERRORS|SEM_NOGPFAULTERRORBOX|SEM_NOOPENFILEERRORBOX);
    int rc=run();
    /* No-op after the swapchain has consumed the prepared port. */
    cwn_close_abort();
    const char *where=stage;
    if (rc && app.device)
        report("removed_reason=0x%08lx\n",(unsigned long)ID3D12Device_GetDeviceRemovedReason(app.device));
    if (app.unfenced || app.last!=app.completed) {
        report("pending=1 unfenced=%d last=%llu\n",app.unfenced,app.last);
        if (!rc) { rc=74; where="Pending"; }
    } else {
        HRESULT hr=S_OK;
        if (app.chain) {
            stop_event=NULL;
            begin("CWCloseNeptuneFactorySwapChain");
            hr=CWCloseNeptuneFactorySwapChain(app.chain);
            report("cwn=1 wake_before_close=%d close_hr=0x%08lx present_ok=%u displayed=unknown\n",
                   woke,(unsigned long)hr,app.presented);
            if (hr!=S_OK && !rc) { rc=75; where=stage; }
        }
        /* On ambiguous drain do not reenter CLOSE through final Release. */
        if (hr==S_OK) release_all();
        else report("pending=1 host_drain=unconfirmed\n");
    }
    report("submitted=%u draws=%u binds=%u indices=%u present_ok=%u matched=0 fence=%llu displayed=unknown\n",
           app.submitted,app.draws,app.binds,app.indices,app.presented,app.completed);
    if (io_error) { rc=50; where="output"; }
    report("result=%s stage=%s exit=%d\n",rc?"fail":"closed",rc?where:"complete",rc);
    return io_error ? 50 : rc;
}
