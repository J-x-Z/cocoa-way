"""CWSCENE only. The caller owns the PE pins, process exits and seat lifetime."""
import re


def audit(stdout: bytes, stderr: bytes, host: dict) -> dict:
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
    # virgl_owner.c gives this seat no allow_pair capability.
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
    take("client_sha256=97f779c3e04bd372ab81d0c6984a9dd6c64353fb8bf4f1b03d0c61d3c81c5940 bytes=1004032")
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
