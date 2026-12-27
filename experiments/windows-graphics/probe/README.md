# Windows D3D11 offscreen probe

Standalone user-mode console test. No driver package, service, window, swap
chain, network access, or installation. Requires native Windows 11 ARM64 or
x64, system DXGI/D3D11 and d3dcompiler_47.dll, and a DXGI hardware adapter
supporting feature level 11_0 or 11_1.

## Run on Windows

1. Put the matching executable from `target/d3d-long/` in a local folder
   on the Windows machine. Open a normal PowerShell in that folder.
2. Run **one** command: `.\d3d11-arm64.exe` on ARM64 or
   `.\d3d11-x64.exe` on x64. Emulated processes are rejected.
3. Read `$LASTEXITCODE` immediately afterwards. Require **0 and the final
   PASS line**. Preserve the entire console output, Windows build and VM/GPU
   configuration. Exit 1 is a diagnostic failure; 2 means invalid arguments.
4. To require a specific zero-based DXGI index, use e.g.
   `.\d3d11-arm64.exe -adapter 1` or `.\d3d11-x64.exe -adapter 1`.
   A missing, rejected or failing pinned device must fail, never switch GPUs.
   Check the printed identity each run; enumeration order can change.

Optional: `.\d3d11-arm64.exe -frames 10000` (or the x64 binary) runs the
normal validation **first**, then 10,000 consecutive offscreen frames on
that same device. Combine with `-adapter` if needed. Zero or omitted means
validation only; the maximum is 1,000,000. Require `verified_frames` to
match the request as well as exit 0 and PASS.

Auto mode tries adapters in DXGI order until device creation succeeds.
It rejects software/remote flags, basic and known software names, selected
Microsoft display IDs and incomplete identities. The explicit adapter requires
[D3D_DRIVER_TYPE_UNKNOWN](https://github.com/MicrosoftDocs/sdk-api/blob/docs/sdk-api-src/content/d3d11/nf-d3d11-d3d11createdevice.md);
there is no default-device or WARP fallback. The created device's adapter
must pass the filter again and match LUID, vendor and device ID. Subsequent
failures stop the run. Feature level is negotiated within 11_1/11_0, not
the maximum available. [DXGI driver version](https://github.com/MicrosoftDocs/sdk-api/blob/docs/sdk-api-src/content/dxgi/nf-dxgi-idxgiadapter-checkinterfacesupport.md)
is a package-version hint, not a D3D11 binary inspection; unavailable is
reported explicitly.

## Checks and timings

Each of 5 warmups and 100 measured iterations checks **all 4,096 RGBA8
pixels twice**, including the background. The first test uploads a changing
texture. The second clears a separate target, draws a clockwise triangle
using SV_VertexID and loads the input texels with red and blue swapped.
The CPU predicts coverage at pixel centers, colors and clear value. A mismatch
reports the stage, zero-based iteration, coordinates and actual/expected bytes.

The default lines report nearest-rank p50/p95/p99 guest CPU wall time in nanoseconds:

- `upload_copy_readback`: UpdateSubresource through staging readback.
- `clear_bind_draw_unbind_copy_readback`: clear, bind views, Draw(3,0),
  unbind views and read back the target. No second upload.

Each includes CopyResource, blocking Map(READ), row-pitch-aware copying to CPU
memory and Unmap. Setup, shader compilation, input generation and comparison
are excluded. These serialized timings include API and synchronization overhead,
not isolated GPU time, FPS or presentation latency.

With `-frames N`, each additional sample times input generation, upload,
clear/bind/draw/unbind, **one blocking target readback** and CPU validation
of every pixel. Frames use distinct texels even after iteration 255.
The `continuous_offscreen_frame` line gives guest wall nanoseconds: mean,
nearest-rank p50/p95/p99, maximum and mean of the slowest 1% and 0.1%
(round sample counts up). Setup, default checks and reporting are excluded.
Textures and buffers are reused; only durations are retained (8 bytes/frame,
at most 8 MB). A failed frame stops the run without a continuous summary.

A pass establishes offscreen correctness on the **guest-reported** non-software
adapter. Driver metadata can be misleading, especially on virtual adapters.
It cannot prove physical GPU use or Metal translation. Correlate that same run
with independent host graphics-command and GPU execution evidence before
attributing a backend. No swap chain, Present or display timing is involved.

## Rebuild on macOS

From this directory with local Go 1.26+ in zsh or bash, offline, one CPU:

```sh
out="$PWD/../../../target/d3d-long"
mkdir -p "$out/home" "$out/cache" "$out/tmp"
probe_go() {
  HOME="$out/home" GOCACHE="$out/cache" TMPDIR="$out/tmp" GOTMPDIR="$out/tmp" \
    GOENV=off GOWORK=off GOPROXY=off GOSUMDB=off GOTOOLCHAIN=local \
    CGO_ENABLED=0 GOMAXPROCS=1 go "$@"
}
probe_go test -p 1 -buildvcs=false .
GOOS=windows GOARCH=arm64 probe_go build -p 1 -trimpath -buildvcs=false -o "$out/d3d11-arm64.exe" .
GOOS=windows GOARCH=amd64 probe_go build -p 1 -trimpath -buildvcs=false -o "$out/d3d11-x64.exe" .
```

Host tests cover policy, CPU fixtures, pitched rows, frame control and statistics.
Cross-building does not exercise Windows DLLs, HLSL compilation or hardware.
