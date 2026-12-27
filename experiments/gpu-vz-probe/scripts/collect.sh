#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEVICE="$(python3 -I -B -S "$ROOT/G2/Paths.py" "$ROOT")"
OUT="$ROOT/evidence/environment-20261020"
test ! -L "$OUT"
mkdir -p "$OUT/headers" "$OUT/apple-docs" "$OUT/containerization" "$ROOT/.build/tmp"
export TMPDIR="$ROOT/.build/tmp/"
date -u > "$OUT/date.txt"
sw_vers > "$OUT/os.txt"
sysctl hw.model hw.memsize hw.pagesize hw.ncpu > "$OUT/hardware.txt"
xcodebuild -version > "$OUT/xcode.txt"
xcrun swiftc --version > "$OUT/swift.txt"
xcrun --show-sdk-version > "$OUT/sdk-version.txt"
xcrun --show-sdk-path > "$OUT/sdk-path.txt"
zig version > "$OUT/zig-version.txt"
diskutil info "$DEVICE" > "$OUT/volume.txt"
ps -axo pid,ppid,comm | grep -E 'Virtualization|OrbStack|orbital|container-runtime|gpu-vz-probe|qemu' > "$OUT/related-processes.txt" || true
SDK="$(xcrun --show-sdk-path)"
HEADERS="$SDK/System/Library/Frameworks/Virtualization.framework/Headers"
for NAME in VZCustomVirtioDevice VZCustomVirtioDeviceConfiguration VZCustomVirtioDeviceDelegate \
    VZCustomVirtioDeviceDelegateProvider VZCustomVirtioDeviceConfigurationDelegate \
    VZGuestMemoryMapping VZVirtioQueue VZVirtioQueueElement VZVirtioFeatureSet \
    VZNegotiatedVirtioFeatureSet VZVirtioSharedMemoryRegion VZVirtioSharedMemoryRegionConfiguration; do
    cp "$HEADERS/$NAME.h" "$OUT/headers/"
    LOWER="$(printf '%s' "$NAME" | tr '[:upper:]' '[:lower:]')"
    curl -fSL --max-time 25 --max-filesize 5242880 \
        "https://developer.apple.com/tutorials/data/documentation/virtualization/$LOWER.json" \
        -o "$OUT/apple-docs/$NAME.json"
done
curl -fSL --max-time 25 --max-filesize 5242880 \
    https://api.github.com/repos/apple/containerization/commits/main -o "$OUT/containerization/main.json"
SHA="$(jq -r .sha "$OUT/containerization/main.json")"
for SOURCE in Sources/Containerization/VZVirtualMachineInstance.swift Package.swift; do
    curl -fSL --max-time 25 --max-filesize 5242880 \
        "https://raw.githubusercontent.com/apple/containerization/$SHA/$SOURCE" \
        -o "$OUT/containerization/$(basename "$SOURCE")"
done
find "$OUT" -type f ! -name SHA256SUMS -exec shasum -a 256 {} + > "$OUT/SHA256SUMS"
