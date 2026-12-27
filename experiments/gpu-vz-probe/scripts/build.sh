#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$ROOT/.build/module-cache" "$ROOT/.build/tmp"
export TMPDIR="$ROOT/.build/tmp/"
export CLANG_MODULE_CACHE_PATH="$ROOT/.build/module-cache"
xcrun swiftc -j 2 -target arm64-apple-macos27.0 -module-cache-path "$ROOT/.build/module-cache" \
    -swift-version 5 -warnings-as-errors -g "$ROOT"/Sources/*.swift \
    -o "$ROOT/.build/gpu-vz-probe"
codesign --force --sign - --entitlements "$ROOT/entitlements.plist" "$ROOT/.build/gpu-vz-probe"
