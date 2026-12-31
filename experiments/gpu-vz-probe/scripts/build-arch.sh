#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/.build/arch"
mkdir -p "$OUT/initramfs" "$ROOT/.build/module-cache" "$ROOT/.build/tmp"
export TMPDIR="$ROOT/.build/tmp/"
export ZIG_GLOBAL_CACHE_DIR="$ROOT/.build/zig-global"
export ZIG_LOCAL_CACHE_DIR="$ROOT/.build/zig-local"
zig cc -target aarch64-linux-musl -static -O2 -Wall -Wextra -Werror "$ROOT/Arch/init.c" -o "$OUT/initramfs/init"
zig cc -target aarch64-linux-musl -static -O2 -Wall -Wextra -Werror -DG0_AGENT_CHILD -DG0_UIO_IRQ \
    "$ROOT/Guest/echo.c" -o "$OUT/g0-uio"
(cd "$OUT/initramfs" && printf 'init\n' | cpio -o -H newc | gzip -n > "$OUT/bootstrap.cpio.gz")
xcrun swiftc -j 2 -target arm64-apple-macos27.0 -swift-version 5 -warnings-as-errors \
    -module-cache-path "$ROOT/.build/module-cache" \
    "$ROOT/Arch/Host.swift" "$ROOT/Sources/Configuration.swift" "$ROOT/Sources/Protocol.swift" \
    "$ROOT/Sources/Device.swift" "$ROOT/Sources/ConsoleIRQ.swift" -o "$OUT/arch-host"
codesign --force --sign - --entitlements "$ROOT/entitlements.plist" "$OUT/arch-host"
