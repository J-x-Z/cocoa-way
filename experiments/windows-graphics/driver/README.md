# UTM v0.6 Windows ARM64 driver evidence

From the worktree root, with Python 3.9+ (stdlib only):

```sh
python3 -IB experiments/windows-graphics/driver/inspect_driver.py target/triton-driver/viogpu3d-arm64x-signed.zip
python3 -IB -m unittest discover -s experiments/windows-graphics/driver
```

One compact, sorted JSON object (<2 KiB), also available as `inspect_archive(path)`.
Require `schema == "triton.driver.v1"` and check `status`: `3d_candidate` (exit 0),
`display_only` (1), or `unknown` (2, including unreadable or changed bytes).
Only the exact 3D package qualifies for further investigation. **No status
authorizes installation, redistribution, or a claim of working acceleration.**
The inspector hashes one bounded snapshot before parsing that same buffer.
No downloads, extraction, driver execution, or caller-provided pin overrides.

## Reproduce

[Release](https://github.com/utmapp/viogpu-wddm/releases/tag/v0.6) ·
[GitHub asset sizes and SHA-256](https://api.github.com/repos/utmapp/viogpu-wddm/releases/tags/v0.6).
Place these two unchanged assets in `target/triton-driver/` for the real-package
tests (skipped if missing). Do not vendor them. The tag alone is not a pin.

| ZIP | Bytes | SHA-256 |
| --- | ---: | --- |
| [viogpu3d-arm64x-signed.zip](https://github.com/utmapp/viogpu-wddm/releases/download/v0.6/viogpu3d-arm64x-signed.zip) | 2784710 | `723131a1d0a8b7f01037b7efe3b6ac7b90f034734460885fba0edd7d8c75425f` |
| [viogpudo-arm64-signed.zip](https://github.com/utmapp/viogpu-wddm/releases/download/v0.6/viogpudo-arm64-signed.zip) | 267581 | `1b7fe46d26810eefee6ae95117d5971e9e442975839e044874a44db913fea08d` |

The [WDDM tag commit](https://github.com/utmapp/viogpu-wddm/tree/d25bb08c4a9cfb034f4db9ea9e2982a8be02e86b)
and [Mesa commit](https://github.com/utmapp/mesa/tree/68b837cda82b83e4778f60dc40b471b0545ea9c3)
resolve the 3D INF's short revision stamps, not a reproducible-build attestation.
The DOD INF has no such stamps. Both target `PCI\VEN_1AF4&DEV_1050` with
the same DriverVer. Only 3D registers Neptune D3D and the Venus Vulkan ICD.
Its kernel is ARM64. Both front DLLs use ARM64 COFF plus CHPE metadata and
[ARM64X dynamic relocations](https://github.com/llvm/llvm-project/blob/main/llvm/include/llvm/BinaryFormat/COFF.h);
the ARM64EC companions use AMD64 COFF with CHPE metadata. These checks are
specific to these assets, not a general Windows loader or INF implementation.

## Windows guest preflight

Before any install, use normal PowerShell on the **intended offline ARM64 guest**.
Keep the helper outside the already extracted directory on a fixed local drive:

```powershell
.\driver-verify-arm64.exe 'C:\scratch\drivers\viogpu3d'
$LASTEXITCODE
```

One `triton.driver.verify.v1` JSON object. `status` classifies **bytes only**:
exact names, sizes and SHA-256 of all 13 files (5 for `viogpudo`), or `unknown`.
Exit 0 (3D candidate) or 1 (display only) requires all three checks below;
2 means invalid, failed or incomplete. Preserve the JSON and guest build.

- `windows_trust`: Authenticode on the pinned CAT. `catalog_membership`:
  [explicit CAT verification](https://learn.microsoft.com/windows/win32/api/wintrust/ns-wintrust-wintrust_catalog_info)
  of the INF and every other member using Windows SHA-256 catalog tags.
- `driver_action_verify`: [WinVerifyTrust](https://learn.microsoft.com/windows/win32/api/wintrust/nf-wintrust-winverifytrust)
  driver policy on the same subjects, requesting the SDK's
  [Code Integrity driver mode](https://github.com/microsoft/win32metadata/blob/main/generation/WinSDK/RecompiledIdlHeaders/um/WinTrust.h).
  Only zero passes. `checks` records both codes per file.

Read-only, no payload execution or registration. [Cache-only](https://learn.microsoft.com/windows/win32/api/wintrust/ns-wintrust-wintrust_data)
revocation checks can fail without cached evidence. No `/kp`, kernel load,
WDDM version or hardware 3D result is inferred. AMD64 is diagnostic only.

From `driver/verify` on macOS (Go 1.26+, standard library; tests mock Windows):

```sh
out="$PWD/../../../../target/driver-verify"
mkdir -p "$out/tmp"
verify_go() {
  HOME="$out/home" GOCACHE="$out/cache" GOPATH="$out/gopath" GOMODCACHE="$out/mod" \
    TMPDIR="$out/tmp" GOTMPDIR="$out/tmp" GOENV=off GOWORK=off GOTOOLCHAIN=local \
    GOPROXY=off GOSUMDB=off CGO_ENABLED=0 go "$@"
}
verify_go test -buildvcs=false .
GOOS=windows GOARCH=arm64 verify_go build -buildvcs=false -trimpath -o "$out/driver-verify-arm64.exe" .
GOOS=windows GOARCH=amd64 verify_go build -buildvcs=false -trimpath -o "$out/driver-verify-amd64.exe" .
```

## Separate gates

- Catalog presence and GitHub digests do not establish signer trust or membership.
  On the intended offline Windows build, separately use an existing [SignTool](https://learn.microsoft.com/windows-hardware/drivers/devtest/signtool)
  `verify /kp <catalog>`, then `verify /kp /c <catalog> <file>` for the INF and
  each payload under normal policy. Not run here. Hardware D3D needs guest evidence.
- Review the 3D INF's machine-wide graphics writes (`EnablePreemption=0`,
  `TdrDebugMode=1`) and both packages' automatic resolution service before deployment.
- Review [WDDM binary notice requirements](https://github.com/utmapp/viogpu-wddm/blob/d25bb08c4a9cfb034f4db9ea9e2982a8be02e86b/LICENSE),
  component licenses (VirtIO, helpers, DOD), [Mesa and dependencies](https://github.com/utmapp/mesa/blob/68b837cda82b83e4778f60dc40b471b0545ea9c3/docs/license.rst)
  and terms for the signed binaries separately. No redistribution clearance.
