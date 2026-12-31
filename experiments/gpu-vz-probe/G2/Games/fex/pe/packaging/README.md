# FEX / Wine 11 x64 PE: offline host packaging

From G2, with Python 3.11+:

```sh
export D="$PWD/.build/play/fex-pe-prep"
P=Games/fex/pe/packaging
python3 -B "$P/verify_archives.py" --scene "$D/coast.exe"
python3 -B "$P/build.py" --scene "$D/coast.exe"
```

The first command only reads the two tarballs, their exact SHA-256 sidecars
and the external scene. It checks the fixed COAST hashes from
[kit.py](../../kit.py), internal SHA256SUMS, launcher bytes and modes,
probe hash, and scene AMD64 imports. No extraction or guest execution.

The second command needs bash, bsdtar, zstd, gpg/gpgv, clang, llvm-dlltool,
lld-link, llvm-readelf and llvm-readobj on PATH. Optionally set LLVM_BIN
to prepend the LLVM tools directory (lld-link may be separate). The matching
macOS build used Python 3.13.5, zlib 1.2.12 and LLVM/LLD 23.1.2. Toolchain
or compression differences are failures, not reasons to refresh the pins.

Read-only rebuild inputs, in addition to the explicit scene:

- D: winehq.key, winehq.InRelease, winehq.gz, universe.xz, cache/*.deb,
  and the frozen run.sh and scene.sh checked against FROZEN in verify_archives.py.
  These are the original archive members, not the mutable guest overrides
  in the parent source directory. No old Python code, staged files, probe
  binary or output tarballs are needed.
- D/../fex-prep: fex-play.tar.gz and cache/{ubuntu.asc,amd64.InRelease,amd64.xz}.
- D/../fex-vk-prep: fex-vk.tar.gz and shared Ubuntu packages in cache/.

[sources.py](sources.py) checks both signed releases, three package indexes,
package sizes and digests, and the base and thunk hashes. Package URLs and
versions are recorded in each pins.json. WineHQ [noble](https://dl.winehq.org/wine-builds/ubuntu/dists/noble/InRelease)
supplies 11.0.0.0~noble-1; Ubuntu [resolute](https://archive.ubuntu.com/ubuntu/dists/resolute/InRelease)
supplies the x64 libraries and dxvk-wine64 2.6+ds-1. No fetch step.

The builder cross-links only the CRT-free probe. It streams the packages,
keeps the selected Wine files in memory, and writes only under a fresh
D/../pack-verify-* directory. It checks both output archives against the
original pins before reporting success. The external scene is never packed.
This reproduces the payloads, not an ARM64 guest or graphics run.

## WineD3D and wineboot deltas only

From G2, without rebuilding the large packages:

```sh
P=Games/fex/pe/packaging
python3 -B -S "$P/test_deltas.py"
python3 -B -S "$P/deltas.py" verify
python3 -B -S "$P/deltas.py" build "$P/reproduced-deltas"
python3 -B -S "$P/deltas.py" verify "$P/reproduced-deltas"
```

Tests use tiny disposable fixtures. Plain `verify` reads the existing pair in
`D/../wined3d-prep` and `D/../wineboot-delta`; with a directory it checks both
there. It verifies the pinned archive hashes, exact sidecars, member lists,
internal SHA256SUMS and input receipts. Both commands need only Python 3.11+.

`build` requires a **new** directory under an existing parent. It stages and
checks both deltas before creating the output directory and linking the four
files exclusively. Existing destinations, including dangling links, are refused.
No previous delta or temporary build script is used. Inputs default to
`G2/.build/play/fex-pe-prep` (override with `D` or `--prep`):

- `winehq.key`, `winehq.InRelease`, `winehq.gz`, `cache/amd64.deb`, and
  `coast.exe` (override the latter with `--scene`).
- `fex-pe.tar.gz`, `fex-pe-dxvk.tar.gz`, `../fex-prep/fex-play.tar.gz`
  and their matching `.sha256` files.

Use gpg/gpgv, bsdtar and zstd on PATH; provide llvm-readobj, llvm-nm and
llvm-objdump on PATH or via `LLVM_BIN`. No network, compiler, Wine or VM.
[deltas.py](deltas.py) streams the signed WineHQ package once.
[delta_checks.py](delta_checks.py) checks the PE and ELF graphics dependencies
and the Wine-specific wineboot delay imports, ordinary imports and used
forwarders. The static check requires exactly the missing newdev entry before
the addition and no missing entry afterward.

Expected SHA-256 (also pinned by [kit.py](../../kit.py)):

- `fex-pe-wined3d.tar.gz` (builtin d3d11.dll and dxgi.dll):
  `6f77322a8474d89d279e519c45dfdb787c30e3d58121bc8df8f33712a353c671`
- `fex-pe-wineboot.tar.gz` (newdev.dll):
  `1aa5a48d9adc6e261d2496130b76d1834a0f609ca58b57ded2e1f83a8762b8df`
