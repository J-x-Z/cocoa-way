#!/bin/bash
set -euo pipefail

if [[ $# != 1 || -z "${1:-}" ]]; then
    printf 'Usage: bash scripts/build-vm-helper.sh OUTPUT_BINARY\n' >&2
    exit 2
fi

root="$(CDPATH= cd -- "$(dirname "$0")/.." && pwd -P)"
src="$root/native/machines"
output="$1"
if [[ "$output" != /* ]]; then
    output="$PWD/$output"
fi
cache="${SWIFT_MODULE_CACHE_PATH:-$root/target/vm-helper-module-cache}"
mkdir -p "$(dirname "$output")" "$cache"
export CLANG_MODULE_CACHE_PATH="$cache"

# Machine.swift rejects a translated VM process, even in a Rosetta shell.
arch=$(uname -m)
if [[ "$arch" == x86_64 && $(/usr/sbin/sysctl -in sysctl.proc_translated 2>/dev/null || true) == 1 ]]; then
    arch=arm64
fi
xcrun --sdk macosx swiftc -O -target "${arch}-apple-macosx13.0" \
    -module-cache-path "$cache" -module-name CocoaWayVM -no-stdlib-rpath \
    -framework Virtualization -framework AppKit -framework Security \
    "$src"/*.swift "$root/native/guest"/*.swift -o "$output"
chmod 755 "$output"
/usr/bin/codesign --force --sign - --timestamp=none \
    --entitlements "$src/entitlements.plist" "$output"
/usr/bin/codesign --verify --strict "$output"
