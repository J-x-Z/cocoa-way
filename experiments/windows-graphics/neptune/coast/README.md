# Coast-v1: native DXMT and local Neptune wire v2

From this directory on the existing arm64 Mac:

```sh
python3 -I -B -S run.py --build
```

Build only. Reuses the [parent CMake worker](../CMakeLists.txt) and the installed
`target/neptune-lab` without building the old probe or changing the lab.
The launcher restricts writes to `target/neptune-coast-build`, denies network
and sets a 60 s timeout per render. **Only the following two modes render**:

```sh
python3 -I -B -S run.py --control /path/to/vs.cso /path/to/ps.cso
python3 -I -B -S run.py --npt2    /path/to/vs.cso /path/to/ps.cso
```

Use the same trusted DXBC pair from [scene.hlsl](../../d3d11-scene/scene.hlsl):
`vs_main/vs_4_0` and `ps_main/ps_4_0`, strictness + O3 per
[scene.c](../../d3d11-scene/scene.c#L188). The reader requires regular files
(no final symlink), <=64 KiB each, a complete DWORD-aligned DXBC v1 container,
1..32 bounded nonoverlapping chunks, one matching SM4.0 token stream and no DXIL.
These checks do not authenticate HLSL or validate arbitrary shader instructions.
Verify both logged SHA-256 values against the producer. No command input, replay,
shader compilation, window, swap chain, Present, VM or software fallback.

## Compare

Require exit 0, three distinct nonuniform samples and
`reason=complete draws=121 samples=3 readback_bytes=6220800 present_calls=0`.
Each fresh `output=` directory contains `0.rgba`, `60.rgba`, `120.rgba`:
960x540 top-to-bottom RGBA8 UNORM, 2,073,600 bytes each. Pitches must be
3840..8192 and fit the mapped extent. The pixel lines match the original
[offscreen sampling](../../d3d11-scene/scene.c#L250): FNV-1a-64 on those bytes
without padding and count of pixels unequal to the first pixel. No synthetic
Windows compiler, adapter or timing records.

For this same Mac and identical inputs, set `A` and `B` to the two output
directories and require a byte match:

```sh
cmp "$A/0.rgba" "$B/0.rgba"
cmp "$A/60.rgba" "$B/60.rgba"
cmp "$A/120.rgba" "$B/120.rgba"
```

Different GPU implementations can round shader results differently. These are
host checks for a shared workload, not Linux/Windows execution or FPS evidence.

## Protocol scope

Both use the pinned native hardware backend. [Control](control.c) calls D3D11
directly. [NPT2](npt2.c) submits only locally constructed commands via the real
`npt_context_submit_cmd`: device, shaders, textures, GetDesc, RTV, constants,
pipeline, then inline RESOURCE_UPDATE (16 bytes), bind, clear, Draw(3,0),
unbind per frame. Samples use CopyResource and transport MAP/UNMAP through
private file-backed SHM (128-byte reply slot, 8192x540 pixel slot). SHM import,
encoder setup and object release are local. No guest ring or virtual transport.
All except UPDATE require matching replies. A complete run including ClearState
requires 628 commands, 507 replies, 35,308 command bytes plus both CSO lengths.
`map_to_shm_bytes` includes pitch padding and is separate from packed RGBA size.

Source pins from [../run.py](../run.py#L27):
[virglrenderer Neptune](https://github.com/utmapp/virglrenderer/tree/dd0652b13e589c4c124ea79123a3adcd85173f4f/src/neptune)
and [DXMT](https://github.com/utmapp/dxmt/tree/1fe2e752c98207518a99c9322482f63ebb9f0232/src/d3d11).
