#define WIN32_LEAN_AND_MEAN
#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0a00
#endif
#include "close_port.h"

#ifdef CW_NPT_CLOSE_PORT
#include "../../graphics/core/cwn_close.h"
#include <bcrypt.h>

struct cwn_close_port {
    uint64_t session, generation, nonce;
    HANDLE wake, borrowed, cancel, thread;
    LONG refs;
    HRESULT result;
#if defined(CW_NPT_START_GATE) && CW_NPT_START_GATE == 1
    HANDLE device;
    ULONGLONG deadline;
#endif
};

static LONG started;

#if defined(CW_NPT_START_GATE) && CW_NPT_START_GATE == 1
static SRWLOCK gate_lock=SRWLOCK_INIT;
static struct cwn_close_port *pending;
static BOOL prepared;
#endif

static HRESULT last_failure(void)
{
    DWORD error=GetLastError();
    return HRESULT_FROM_WIN32(error ? error : ERROR_GEN_FAILURE);
}

static void release_port(struct cwn_close_port *p)
{
    if (InterlockedDecrement(&p->refs)) return;
#if defined(CW_NPT_START_GATE) && CW_NPT_START_GATE == 1
    if (p->device!=INVALID_HANDLE_VALUE) CloseHandle(p->device);
#endif
    if (p->thread) CloseHandle(p->thread);
    if (p->cancel) CloseHandle(p->cancel);
    if (p->borrowed) CloseHandle(p->borrowed);
    if (p->wake) CloseHandle(p->wake);
    HeapFree(GetProcessHeap(),0,p);
}

static inline DWORD remaining(const struct cwn_close_port *p)
{
#if defined(CW_NPT_START_GATE) && CW_NPT_START_GATE == 1
    if (p->deadline) {
        ULONGLONG now=GetTickCount64();
        return now<p->deadline ? (DWORD)(p->deadline-now) : 0;
    }
#else
    (void)p;
#endif
    return INFINITE;
}

/* Only the worker touches the device and the OVERLAPPED. Cancellation is
 * latched even if end races submission. Never retire the buffer on a mere
 * cancellation request: the last completion can outlive the caller. */
static HRESULT transfer(struct cwn_close_port *p, HANDLE device, HANDLE done,
                        uint8_t *data, DWORD left, BOOL writing)
{
    const HANDLE events[]={p->cancel,done};
    while (left) {
        if (WaitForSingleObject(p->cancel,0)!=WAIT_TIMEOUT) return E_ABORT;
        if (!remaining(p)) return HRESULT_FROM_WIN32(ERROR_TIMEOUT);
        OVERLAPPED op={.hEvent=done};
        if (!ResetEvent(done)) return last_failure();
        BOOL ok=writing ? WriteFile(device,data,left,NULL,&op)
                        : ReadFile(device,data,left,NULL,&op);
        DWORD count=0;
        if (!ok) {
            if (GetLastError()!=ERROR_IO_PENDING) return last_failure();
            DWORD wait=WaitForMultipleObjects(2,events,FALSE,remaining(p));
            if (wait!=WAIT_OBJECT_0+1) {
                CancelIoEx(device,&op);
                GetOverlappedResult(device,&op,&count,TRUE);
                return wait==WAIT_TIMEOUT ? HRESULT_FROM_WIN32(ERROR_TIMEOUT) : E_ABORT;
            }
        }
        if (!GetOverlappedResult(device,&op,&count,TRUE)) return last_failure();
        if (!count || count>left) return HRESULT_FROM_WIN32(ERROR_BROKEN_PIPE);
        data+=count;
        left-=count;
    }
    return S_OK;
}

static HRESULT send_frame(struct cwn_close_port *p, HANDLE device, HANDLE done, uint32_t kind)
{
    uint8_t frame[CWNC_SIZE], wire[2*CWNC_SIZE];
    if (!cwnc_pack(frame,kind,p->session,p->generation,p->nonce)) return E_INVALIDARG;
    DWORD bytes=(DWORD)cwnc_escape(wire,frame);
    return transfer(p,device,done,wire,bytes,TRUE);
}

/* vioser can be running before the named device exists. Retry only that
 * initial lookup, never contention, disconnects or a failed exchange. */
static HRESULT open_port(struct cwn_close_port *p, HANDLE *device)
{
    enum { grace_ms=2000, retry_ms=50 };
    ULONGLONG start=GetTickCount64();
    DWORD delay=0;
    for (;;) {
        DWORD left=remaining(p);
        if (delay>left) delay=left;
        DWORD wait=WaitForSingleObject(p->cancel,delay);
        if (wait==WAIT_FAILED) return last_failure();
        if (wait!=WAIT_TIMEOUT) return E_ABORT;
        if (!remaining(p) || GetTickCount64()-start>=grace_ms) return HRESULT_FROM_WIN32(ERROR_TIMEOUT);
        *device=CreateFileW(L"\\\\.\\Global\\org.cocoaway.gpu.lab.v1",
            GENERIC_READ|GENERIC_WRITE,0,NULL,OPEN_EXISTING,FILE_FLAG_OVERLAPPED,NULL);
        if (*device!=INVALID_HANDLE_VALUE) return S_OK;
        HRESULT hr=last_failure();
        if (hr!=HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND) &&
            hr!=HRESULT_FROM_WIN32(ERROR_PATH_NOT_FOUND)) return hr;
        ULONGLONG elapsed=GetTickCount64()-start;
        if (elapsed>=grace_ms) return HRESULT_FROM_WIN32(ERROR_TIMEOUT);
        delay=grace_ms-(DWORD)elapsed;
        if (delay>retry_ms) delay=retry_ms;
    }
}

static HRESULT new_port(struct cwn_close_port **out)
{
    if (InterlockedCompareExchange(&started,1,0))
        return HRESULT_FROM_WIN32(ERROR_ALREADY_INITIALIZED);
    struct cwn_close_port *p=HeapAlloc(GetProcessHeap(),HEAP_ZERO_MEMORY,sizeof *p);
    if (!p) return E_OUTOFMEMORY;
    p->refs=1;
#if defined(CW_NPT_START_GATE) && CW_NPT_START_GATE == 1
    p->device=INVALID_HANDLE_VALUE;
#endif
    p->cancel=CreateEventW(NULL,TRUE,FALSE,NULL);
    if (!p->cancel) {
        HRESULT hr=last_failure();
        release_port(p);
        return hr;
    }
    *out=p;
    return S_OK;
}

static HRESULT run_worker(struct cwn_close_port *p, LPTHREAD_START_ROUTINE fn)
{
    uint64_t previous=p->nonce;
    if (BCryptGenRandom(NULL,(PUCHAR)&p->nonce,sizeof p->nonce,BCRYPT_USE_SYSTEM_PREFERRED_RNG)!=0 ||
        !p->nonce || p->nonce==previous) return E_FAIL;
    p->result=E_FAIL;
    InterlockedIncrement(&p->refs);
    p->thread=CreateThread(NULL,0,fn,p,0,NULL);
    if (p->thread) return S_OK;
    HRESULT hr=last_failure();
    release_port(p);
    return hr;
}

#if defined(CW_NPT_START_GATE) && CW_NPT_START_GATE == 1
static DWORD WINAPI probe(void *arg)
{
    struct cwn_close_port *p=arg;
    HANDLE done=CreateEventW(NULL,TRUE,FALSE,NULL);
    HRESULT hr=done ? open_port(p,&p->device) : last_failure();
    uint8_t frame[CWNC_SIZE];
    if (SUCCEEDED(hr)) hr=send_frame(p,p->device,done,CWNC_PROBE);
    if (SUCCEEDED(hr)) hr=transfer(p,p->device,done,frame,sizeof frame,FALSE);
    if (SUCCEEDED(hr)) {
        uint64_t session=cwnc_u64(frame+8), generation=cwnc_u64(frame+16);
        if (!cwnc_match(frame,CWNC_READY,session,generation,p->nonce))
            hr=HRESULT_FROM_WIN32(ERROR_INVALID_DATA);
        else {
            p->session=session;
            p->generation=generation;
        }
    }
    if (done) CloseHandle(done);
    p->result=hr;
    release_port(p);
    return 0;
}

/* Until the probe thread has exited, prepare owns the caller reference.
 * Abort can revoke it, but only the worker may retire outstanding I/O. */
static struct cwn_close_port *take_prepared(void)
{
    AcquireSRWLockExclusive(&gate_lock);
    struct cwn_close_port *p=pending;
    pending=NULL;
    if (p && !prepared) {
        SetEvent(p->cancel);
        p=NULL;
    }
    ReleaseSRWLockExclusive(&gate_lock);
    return p;
}

void cwn_close_abort(void)
{
    struct cwn_close_port *p=take_prepared();
    if (p) release_port(p);
}

HRESULT cwn_close_prepare(uint32_t context, DWORD timeout_ms)
{
    if (!context || !timeout_ms || timeout_ms==INFINITE) return E_INVALIDARG;
    ULONGLONG deadline=GetTickCount64()+timeout_ms;
    struct cwn_close_port *p=NULL;
    AcquireSRWLockExclusive(&gate_lock);
    HRESULT hr=new_port(&p);
    if (SUCCEEDED(hr)) pending=p;
    ReleaseSRWLockExclusive(&gate_lock);
    if (FAILED(hr)) return hr;

    p->session=context;
    p->generation=1;
    p->deadline=deadline;
    hr=run_worker(p,probe);
    if (SUCCEEDED(hr)) {
        const HANDLE events[]={p->cancel,p->thread};
        DWORD wait=WaitForMultipleObjects(2,events,FALSE,remaining(p));
        if (wait==WAIT_OBJECT_0+1) hr=p->result;
        else if (wait==WAIT_TIMEOUT) hr=HRESULT_FROM_WIN32(ERROR_TIMEOUT);
        else hr=wait==WAIT_FAILED ? last_failure() : E_ABORT;
    }

    AcquireSRWLockExclusive(&gate_lock);
    if (pending!=p) hr=E_ABORT;
    if (SUCCEEDED(hr) && !remaining(p)) hr=HRESULT_FROM_WIN32(ERROR_TIMEOUT);
    if (SUCCEEDED(hr)) {
        CloseHandle(p->thread);
        p->thread=NULL;
        p->deadline=0;
        prepared=TRUE;
    } else {
        pending=NULL;
        SetEvent(p->cancel);
    }
    ReleaseSRWLockExclusive(&gate_lock);
    if (FAILED(hr)) release_port(p);
    return hr;
}
#endif

static DWORD WINAPI listen_for_stop(void *arg)
{
    struct cwn_close_port *p=arg;
    HANDLE done=CreateEventW(NULL,TRUE,FALSE,NULL);
#if defined(CW_NPT_START_GATE) && CW_NPT_START_GATE == 1
    HANDLE device=p->device;
    p->device=INVALID_HANDLE_VALUE;
    HRESULT hr=done ? S_OK : last_failure();
#else
    HANDLE device=INVALID_HANDLE_VALUE;
    HRESULT hr=done ? open_port(p,&device) : last_failure();
#endif
    uint8_t frame[CWNC_SIZE];
    if (SUCCEEDED(hr)) hr=send_frame(p,device,done,CWNC_LISTEN);
    if (SUCCEEDED(hr)) hr=transfer(p,device,done,frame,sizeof frame,FALSE);
    if (SUCCEEDED(hr) && !cwnc_match(frame,CWNC_STOP,p->session,p->generation,p->nonce))
        hr=HRESULT_FROM_WIN32(ERROR_INVALID_DATA);

    /* A transport error must also wake an idle application. Only a matched
     * STOP can generate an ACK, and only end() reports the final outcome. */
    if (!SetEvent(p->wake)) hr=last_failure();
    if (SUCCEEDED(hr)) hr=send_frame(p,device,done,CWNC_ACK);
    if (device!=INVALID_HANDLE_VALUE && !CloseHandle(device) && SUCCEEDED(hr)) hr=last_failure();
    if (done) CloseHandle(done);
    p->result=hr;
    release_port(p);
    return 0;
}

HRESULT cwn_close_start(uint64_t session, uint64_t generation,
                        struct cwn_close_port **out, HANDLE *borrowed)
{
    if (out) *out=NULL;
    if (borrowed) *borrowed=NULL;
    if (!out || !borrowed || !session || !generation) {
#if defined(CW_NPT_START_GATE) && CW_NPT_START_GATE == 1
        cwn_close_abort();
#endif
        return !out || !borrowed ? E_POINTER : E_INVALIDARG;
    }
    HRESULT hr;
#if defined(CW_NPT_START_GATE) && CW_NPT_START_GATE == 1
    struct cwn_close_port *p=take_prepared();
    if (!p) return E_UNEXPECTED;
    if (session!=p->session || generation!=p->generation) {
        release_port(p);
        return HRESULT_FROM_WIN32(ERROR_INVALID_DATA);
    }
#else
    struct cwn_close_port *p=NULL;
    hr=new_port(&p);
    if (FAILED(hr)) return hr;
    p->session=session;
    p->generation=generation;
#endif
    p->wake=CreateEventW(NULL,TRUE,FALSE,NULL);
    if (!p->wake || !DuplicateHandle(GetCurrentProcess(),p->wake,GetCurrentProcess(),
                                    &p->borrowed,SYNCHRONIZE,FALSE,0)) hr=last_failure();
    else hr=run_worker(p,listen_for_stop);
    if (FAILED(hr)) {
        release_port(p);
        return hr;
    }
    *borrowed=p->borrowed;
    *out=p;
    return S_OK;
}

HRESULT cwn_close_end(struct cwn_close_port **port, DWORD budget_ms)
{
    if (!port || !*port) return S_OK;
    struct cwn_close_port *p=*port;
    *port=NULL;
    HRESULT hr=E_ABORT;
    if (budget_ms && budget_ms!=INFINITE) {
        DWORD wait=WaitForSingleObject(p->thread,budget_ms);
        if (wait==WAIT_OBJECT_0) hr=p->result;
        else if (wait==WAIT_TIMEOUT) hr=HRESULT_FROM_WIN32(ERROR_TIMEOUT);
        else if (wait==WAIT_FAILED) hr=last_failure();
    }
    if (FAILED(hr)) {
        SetEvent(p->cancel);
        SetEvent(p->wake);
    }
    release_port(p);
    return hr;
}
#endif
