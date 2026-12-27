#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
python3 -I -B -S "$ROOT/G2/Paths.py" "$ROOT/G2" >/dev/null
OUT="$ROOT/G2/.build"
mkdir -p "$OUT/tmp" "$OUT/home" "$OUT/module-cache"
export TMPDIR="$OUT/tmp/"
case "${1:-core}" in
core)
    xcrun swiftc -j 2 -target arm64-apple-macos27.0 -swift-version 5 -warnings-as-errors \
        -module-cache-path "$OUT/module-cache" "$ROOT/G2/Lifetime.swift" "$ROOT/G2/LifetimeTests.swift" -o "$OUT/lifetime-tests"
    "$OUT/lifetime-tests"
    xcrun swiftc -j 2 -target arm64-apple-macos27.0 -swift-version 5 -warnings-as-errors \
        -module-cache-path "$OUT/module-cache" "$ROOT/G2/Lifetime.swift" "$ROOT/G2/LabProtocol.swift" \
        "$ROOT/G2/LabProtocolTests.swift" -o "$OUT/lab-protocol-tests"
    "$OUT/lab-protocol-tests"
    ;;
host)
    xcrun swiftc -j 2 -target arm64-apple-macos27.0 -swift-version 5 -warnings-as-errors \
        -module-cache-path "$OUT/module-cache" "$ROOT/G1/Core.swift" "$ROOT/G2/Lifetime.swift" "$ROOT/G2/LabProtocol.swift" \
        "$ROOT/G2/MetalBacking.swift" "$ROOT/G2/BlobProvider.swift" "$ROOT/G2/BlobDevice.swift" \
        "$ROOT/G2/Device.swift" "$ROOT/G2/Host.swift" -o "$OUT/g2-host"
    codesign --force --sign - --timestamp=none --entitlements "$ROOT/entitlements.plist" "$OUT/g2-host"
    codesign --verify --strict "$OUT/g2-host"
    ;;
*) exit 64 ;;
esac
