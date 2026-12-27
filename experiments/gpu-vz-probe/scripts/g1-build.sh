#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
python3 -I -B -S "$ROOT/G2/Paths.py" "$ROOT/G1" >/dev/null
OUT="$ROOT/G1/.build"
mkdir -p "$OUT/module-cache" "$OUT/tmp" "$OUT/home"
export TMPDIR="$OUT/tmp/" HOME="$OUT/home"
case "${1:-core}" in
core)
    xcrun swiftc -j 2 -target arm64-apple-macos27.0 -swift-version 5 -warnings-as-errors \
        -module-cache-path "$OUT/module-cache" "$ROOT/G1/PathPolicy.swift" "$ROOT/G1/Core.swift" "$ROOT/G1/CoreTests.swift" \
        -o "$OUT/core-tests"
    "$OUT/core-tests"
    ;;
host)
    xcrun swiftc -j 2 -target arm64-apple-macos27.0 -swift-version 5 -warnings-as-errors \
        -module-cache-path "$OUT/module-cache" "$ROOT/G1/PathPolicy.swift" "$ROOT/G1/Core.swift" "$ROOT/G1/Device.swift" \
        "$ROOT/G1/Host.swift" -o "$OUT/g1-host"
    codesign --force --sign - --entitlements "$ROOT/entitlements.plist" "$OUT/g1-host"
    ;;
*) exit 64 ;;
esac
