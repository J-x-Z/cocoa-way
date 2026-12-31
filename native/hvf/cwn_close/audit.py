"""Join the fixed CWSCENE process, display and broker receipts. No log rewriting."""
import re
from hashlib import sha256

from winarm_lab import require as need

SCENE = "fa28938a185adf022b9361de838817544a16a61c3f9ba29f7591b35bf8309756"
CLIENT_SHA = "97f779c3e04bd372ab81d0c6984a9dd6c64353fb8bf4f1b03d0c61d3c81c5940"
NAME, CLIENT = "CWSCENE.EXE", "CW12X.DLL"
JOURNALS = ("NPGUARD.LOG", "NPWORK.LOG")
LOGS = ("QA.LOG", "MT.LOG", "MT.ERR", *JOURNALS, "SCENE.LOG", "SCENE.ERR")
SERIAL_LOGS = ("VERIFY.JSN", "VERIFY.ERR", "PNP.LOG")
FENCE_LINE = b"NPT_PERF=no_fence_feedback"
END = "exit=0 (not a graphics acceptance claim)"
VERIFY_REPORT = "5fb6c10e9a184a456fc94080e5349435f71c80d4cc4036f3779caf9b21fecfa3"


def transport(engine):
    # The pinned helper can finish control-close only after PROBE/READY,
    # LISTEN/STOP, ACK and the actual device close. There is no synthetic READY.
    events = [s for s in engine.splitlines() if s.startswith(b"CWNC_")]
    need(events == [b"CWNC_PORT id=3 rx=8 tx=9 name=org.cocoaway.gpu.lab.v1",
                    b"CWNC_TRANSPORT end=control-close"], "missing or invalid CWNC lifecycle")


def _one(lines, pattern):
    matches = [m for line in lines if (m := re.fullmatch(pattern, line))]
    need(len(matches) == 1, "missing or ambiguous " + pattern.split()[0])
    return matches[0]


def _journal(data):
    return [s.partition(" ")[2] for s in data.decode("utf-8").splitlines()]


def _restored(guard, worker):
    pattern = r"original paths=2 modes=\d+ fingerprint=([a-f0-9]{64})"
    original = _one(guard, pattern)[1]
    need(original == _one(worker, pattern)[1], "disagreeing snapshots")
    stable = ["readback fingerprint=" + original] * 2
    for journal in (guard, worker):
        marker = _one(journal, "restore verified twice")[0]
        pos = journal.index(marker)
        need(journal[pos-2:pos] == stable and "CRITICAL restore NOT verified" not in journal,
                  "unverified restoration")
    final = _one(guard, r"final paths=2 modes=\d+ fingerprint=" + original)[0]
    need(guard.index(final) > guard.index("restore verified twice"), "missing final readback")
    return original


def launch(files, guard, worker, original):
    need(not files["MT.ERR"], "guard stderr")
    child = _one(worker, r"pair reaped pid=([1-9]\d{0,9}) exit=0 modules=true rechecked=true")
    pid = int(child[1])
    status = _one(worker, r"SCENE exit=0 hex=0x00000000 elapsed=(\S+) context=<nil> err=<nil> "
                  f"stdout={len(files['SCENE.LOG'])} stderr={len(files['SCENE.ERR'])} "
                  "truncated=false write=<nil>/<nil> sync=<nil>/<nil>")
    a = _one(guard, r"lab03 display QA pid=([1-9]\d*) worker=false")[1]
    b = _one(worker, r"lab03 display QA pid=([1-9]\d*) worker=true")[1]
    need(1 < pid < 2**32 and len({int(a), int(b), pid}) == 3, "PID collision")
    qa = files["QA.LOG"].splitlines()
    need(qa[-4:] == [FENCE_LINE, b"arch=ARM64", b"MTEST=0", b"done"]
         and qa.count(FENCE_LINE) == 1 and sum(s.startswith(b"MTEST=") for s in qa) == 1,
         "QA did not close with the expected guard status")
    replay = b"".join(b"=== " + n.encode() + b" ===\n" + files[n] for n in JOURNALS)
    need(files["MT.LOG"] == replay + b"MTEST exit=0\n" and guard[-1] == worker[-1] == END,
         "supervisor replay")
    armed = _one(guard, f"guard armed pid={b} deadline=76s")[0]
    done = _one(guard, "worker exit=0 wait=<nil> reaped=true context=<nil>")[0]
    need(guard.index(_one(guard, "CWNC1 serial ready")[0]) < guard.index(armed)
         < guard.index(done) < guard.index("restore verified twice")
         and [s for s in guard if s.startswith(("guard armed ", "worker exit="))] == [armed, done],
         "guard lifetime")
    pattern = r"plan paths=([12]) VirtIO=\{(\d+) (-?\d+)\} proposed=([0-9a-f]{64})"
    paths,lo,hi,proposed = _one(worker,pattern).groups()
    need(_one(guard,pattern).groups()==(paths,lo,hi,proposed) and original!=proposed
         and int(lo)<2**32 and -2**31<=int(hi)<2**31, "display plan")
    luid = f"{int(hi)&0xffffffff:08x}{int(lo):08x}"
    module = _one(worker,rf"pair modules pid={pid} native=aa64 process=(0000|8664) "+
                 re.escape(r"image=D:\APPS\CWSCENE.EXE client=D:\APPS\CW12X.DLL dxgi=C:\Windows\System32\dxgi.dll")+
                 r" samples=([1-9]\d{0,2})")
    need(int(module[2])<=256,"unbounded module sample")
    apply = f"SetDisplayConfig flags=0xa0 paths={paths} fingerprint={proposed} rc=0"
    primary = f"scene12 primary verified luid={luid} proposed={proposed}"
    expected = ["armed; applying temporary configuration",apply,primary,
        rf"launch D:\APPS\CWSCENE.EXE sha256={SCENE} --neptune-window",f"pair start pid={pid} parent={b}",
        module[0], child[0], status[0],"restore verified twice"]
    need([s for s in worker if s in expected or s.startswith(("launch ","pair ","SCENE exit=",
         "scene12 primary verified "))]==expected,"missing, duplicate or out-of-order execution")
    reads = [s for s in worker[worker.index(apply)+1:worker.index(primary)] if s.startswith("readback paths=")]
    need(reads and re.fullmatch(rf"readback paths={paths} modes=\d+ fingerprint={proposed}",reads[-1]),
         "primary readback")
    return dict(guard_pid=int(a),worker_pid=int(b),child_pid=pid,luid=luid,guard_exit=0,
                process_machine=module[1],module_samples=int(module[2]),native_machine="aa64",
                client=CLIENT_SHA,executable=SCENE)



def scene(stdout: bytes, stderr: bytes, host: dict, *, borrow_pair=False) -> dict:
    """Join one complete guest transcript to the same launch's collected seat.report."""
    def require(ok, reason):
        if not ok:
            raise ValueError("CWSCENE: " + reason)

    fields = ("submitted", "gpu_completed", "ca_returned", "ca_positive", "copied")
    require(type(host) is dict and set(host) == {*fields, "borrowed"}, "seat.report")
    pair = host["borrowed"]
    require(type(pair) is list and len(pair) == 2 and
            all(type(x) is int for x in [*(host[k] for k in fields), *pair]), "counter types")
    n, gpu, ca, positive, copied = (host[k] for k in fields)
    require(0 < positive <= ca == gpu == n <= 384, "GPU/CA accounting")
    # Never infer the selected route from the counters themselves. The
    # sealed scene starts at slot zero, advances once per PRESENT, never resizes.
    if borrow_pair:
        require(copied == 0 and pair == [(n + 1) // 2, n // 2], "borrow accounting")
    else:
        require(copied == n and pair == [0, 0], "source accounting")
    require(type(stdout) is bytes and type(stderr) is bytes and not stderr and
            len(stdout) <= 65536 and stdout.endswith(b"\n") and b"pending=" not in stdout,
            "guest streams")
    rows = stdout.decode("utf-8").replace("\r\n", "\n").split("\n")
    pos = 0

    def take(expected=None):
        nonlocal pos
        require(pos < len(rows) - 1 and (expected is None or rows[pos] == expected),
                f"guest line {pos + 1}")
        pos += 1
        return rows[pos - 1]

    def stages(names):
        for name in names.split():
            take("stage=" + name)

    stages("System32")
    take("scene12=1 arch=x86_64 mode=neptune-window api=CWCreateNptDevice min_fl=0xb000 warp_fallback=0")
    stages("pinned_map")
    take("scene=lq_e0m1 viewport=960x540 vertices=15869 indices=24819 textures=108 upload_bytes=3558400")
    stages("LoadLibrary.dxgi GetProcAddress.CreateDXGIFactory1 CreateDXGIFactory1 QueryInterface.IDXGIFactory4")
    if rows[pos] == "stage=EnumWarpAdapter.identity_only":
        stages("EnumWarpAdapter.identity_only")
        if rows[pos] == "stage=GetDesc1.warp":
            stages("GetDesc1.warp")
    require(re.fullmatch(r"warp_identity=[01] hr=0x[0-9a-f]{8} luid=[0-9a-f]{16} "
                         r"unconfirmed_alias=[01] warp_device_requested=0", take()), "WARP identity")
    chosen, failed = None, 0
    for i in range(65):
        stages("EnumAdapters1")
        take(f"index={i}")
        if rows[pos].startswith("enumerated="):
            take(f"enumerated={i} eligible=1 desc_failed={failed}")
            break
        stages("GetDesc1")
        row = take()
        if re.fullmatch(rf"adapter={i} desc_hr=0x[0-9a-f]{{8}} excluded=1", row):
            failed += 1
            continue
        m = re.fullmatch(f'adapter={i} ' + r'name="[^"\x00-\x1f]{0,511}" vendor=([0-9a-f]{4,8}) '
                         r"device=([0-9a-f]{4,8}) luid=([0-9a-f]{16}) flags=0x[0-9a-f]{1,8} "
                         r"dedicated=[0-9]{1,20} software=([01]) software_hint=([01]) "
                         r"warp_match=([01]) excluded=([01])", row)
        require(m and (m[7] == "1") == ("1" in m.groups()[3:6]), "adapter selection")
        if m[7] == "0":
            require(chosen is None and (m[1], m[2]) == ("1af4", "1050") and int(m[3], 16), "VirtIO")
            chosen = i, m[3]
    else:
        raise ValueError("CWSCENE: enumeration limit")
    require(chosen is not None, "no adapter")
    stages("CheckVirtIO CheckVirtIO.desc ClientPath ClientPin")
    take(f"client_sha256={CLIENT_SHA} bytes=1004032")
    stages("LoadLibraryEx.client GetProcAddress.CWCreateNptDevice CWCreateNptDevice")
    take(f"client_create={chosen[0]} hr=0x00000000 device=1 transport_luid={chosen[1]} transport_match=1")
    stages("GetAdapterLuid")
    require(re.fullmatch(r"device_luid=(?!0{16})[0-9a-f]{16} source=NPT_host", take()), "host device")
    stages("CreateCommandQueue CreateFence CreateEvent CreateRootSignature CreateGraphicsPipelineState "
           "CreateWindow CWCreateNeptuneFactory CreateSwapChainForHwnd QuerySwapChain3 GetSwapDesc "
           "CWNeptuneCloseEvent CreateDescriptorHeap CreateDescriptorHeap CreateDepthStencilView "
           "CreateCommandAllocator CreateCommandList GetBuffer CreateRenderTargetView "
           "CreateCommandAllocator CreateCommandList CloseUnused GetBuffer CreateRenderTargetView "
           "MapUpload GetGPUVirtualAddress CreateDescriptorHeap UploadAlbedo")
    take("upload=complete fence=1 material_count=108")
    take("phase=present frames=384 buffers=2 sync=1 displayed=unknown")
    # STOP can arrive during the last frame or its fence, before the idle log.
    idle = rows[pos].startswith("phase=idle")
    if idle:
        require(n == 384, "idle before final frame")
        take("phase=idle present_ok=384 fence=385 wait_ms=15000")
    stages("CWCloseNeptuneFactorySwapChain")
    take(f"cwn=1 wake_before_close=1 close_hr=0x00000000 present_ok={n} displayed=unknown")
    views = ((45, 18, 2160), (116, 27, 6198), (45, 28, 3633), (92, 23, 3510))
    counts = [min(96, max(0, n - 96*i)) for i in range(4)]
    draws, binds, indices = (sum(k*v for k, v in zip(counts, column)) for column in zip(*views))
    take(f"submitted={n} draws={draws} binds={binds} indices={indices} present_ok={n} "
         f"matched=0 fence={n+1} displayed=unknown")
    take("result=closed stage=complete exit=0")
    require(pos == len(rows) - 1, "trailing output")
    return dict(workload="full" if n == 384 else "partial", idle_observed=idle, transport_luid=chosen[1],
                guest_submitted=n, present_ok=n, fence=n+1, draws=draws, binds=binds, indices=indices,
                host_submitted=n, copied=copied, borrowed=pair.copy(), gpu_completed=gpu,
                ca_returned=ca, ca_positive=positive, ca_nonpositive=ca-positive)


def assess(logs, report, *, borrow_pair=False):
    need(set(logs) == set(LOGS + SERIAL_LOGS), "incomplete journals")
    need(sha256(logs["VERIFY.JSN"]).hexdigest() == VERIFY_REPORT
         and not logs["VERIFY.ERR"] and logs["PNP.LOG"], "serial verification")
    guard, worker = (_journal(logs[n]) for n in JOURNALS)
    job = launch(logs, guard, worker, _restored(guard, worker))
    result = scene(logs["SCENE.LOG"], logs["SCENE.ERR"], report, borrow_pair=borrow_pair)
    need(job["luid"] == result["transport_luid"], "rendered on a different adapter")
    return dict(job=job, scene=result)
