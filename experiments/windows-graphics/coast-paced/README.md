# Coast: a paced D3D11 window

A reproducible **workload**, not a Windows driver, VM installer, game or benchmark
of the shipping app. This builds the same x64 program for both guests and an
ARM64 control. It does not run them or change which GPU a guest uses.

## Build on macOS

Use a checkout under an external volume's `work/` directory, as required by
the [lab paths](../../../tests/hvf/windows/lab_paths.py). From the repository
root with Xcode and Homebrew LLVM, LLD, Zig and shaderc installed:

```sh
mkdir -p target
export DEVELOPER_DIR="$(xcode-select -p)"
export HOMEBREW_PREFIX="$(brew --prefix)"
python3 -B experiments/windows-graphics/coast-paced/build.py
python3 -B experiments/gpu-vz-probe/G2/MarkerTests.py
```

The builder checks the [base scene](../d3d11-scene/), tests all 301 frame
codes, performs two isolated builds, compares bytes and prints a new directory
under `target/`. Clang/LLD 23.1.2 and Zig 0.17.0 headers produced
`coast-paced-x86_64.exe` with SHA-256
`1d0c397701442ac063e6192bf657702b60b7354d03ee8ac4b421468826d82678`.
Other toolchains can differ. Copy **the same file** to both test environments.

## Measure

Run `coast-paced-x86_64.exe` without arguments on the guest's visible desktop
(or via the guest's x64 Wine environment). Retain standard output and error
separately. Check the actual adapter, feature level, six changing readbacks,
301 successful presents and exit status. Software fallback, a hidden window
and a failed hardware request are not accelerated display results.

The window has a 960 x 540 client area. The producer requests 30 Hz using
absolute QPC deadlines, skips overdue slots and requests sync interval zero.
Readback is part of the test, every 60 frames including 0 and 300.
Analyze the unmodified stdout with:

```sh
python3 -B experiments/gpu-vz-probe/G2/Games/coast.py guest.log
```

That measures **guest calls only**. For a separate host measurement, decode
[the tag](marker.hlsl) in the unscaled source, at client offset (8, 8).
Each of the 8 x 4 cells is 6 pixels square. Two rows store a little-endian
16-bit word, then two store its complement. Check the magic, parity and
frame ID 0..300. Associate that ID with the same drawable's first nonzero
Metal `presentedTime`, not with a commit or a nearby callback.

The [Mac viewer](../../../graphics/surface-metal/src/bin/cocoa-way-viewer/receipt.rs)
has an opt-in reader for the Linux path. Build it and check the decoder:

```sh
cargo build --locked --release --manifest-path graphics/surface-metal/Cargo.toml --features viewer --bin cocoa-way-viewer
cargo test --locked --manifest-path graphics/surface-metal/Cargo.toml --features viewer --bin cocoa-way-viewer receipt::
```

When launching the viewer from a Surface Kit host, use these exact arguments:
`run-virtio --pointer --on-demand --presentation-receipt --coast-marker`.
This is **not** a standalone shell command. The launcher must pass connected
control, input, image and cursor sockets as descriptors 3 through 6, and
collect stdout at exit. No clipboard or shared-slot lane is used. The marker
reader inspects the top left of the CPU image, without a GPU readback.
It does not save pixels. Check the final `g2_app_presented` record for
pending or overflowed receipts; do not treat those as observed presentations.

Extract only the `g2_app_marker` line from one run, or supply a record from
another instrumented host. The [reader](../../gpu-vz-probe/G2/Games/markers.py)
expects **one** JSON object. Example format (synthetic, not a measurement):

```json
{"event":"g2_app_marker","marker_v":1,"matched":3,"shown":"0:0:23000,60:2000000:2022000,62:2066000:2088000"}
```

```sh
grep '^{"event":"g2_app_marker",' viewer.log | python3 -B experiments/gpu-vz-probe/G2/Games/markers.py -
# Or, for a single exported record:
python3 -B experiments/gpu-vz-probe/G2/Games/markers.py host-marker.json
```

`matched` counts decoded samples including repeats. `shown` contains unique
`source:received_us:presented_us` triples on one relative **host** clock.
Unobserved IDs are not automatically dropped frames. Steady metrics start
at source ID 60. Never subtract a guest QPC timestamp from a host timestamp.
The reader validates records; it cannot prove the origin of a supplied file.
The development branch includes the fixture and analysis tools, not the
machine-specific capture setup or a preconfigured guest.
