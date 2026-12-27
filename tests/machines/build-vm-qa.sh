#!/bin/bash
set -euo pipefail

# Deliberately fixed test-only output, separate from the bundle's helper.
root="$(cd "$(dirname "$0")/../.." && pwd -P)"
out="$root/target/worker-qa"
src="$root/native/machines"
bin="$out/cocoa-way-vm-qa"
mkdir -p "$out/modules"
export CLANG_MODULE_CACHE_PATH="$out/modules"

xcrun --sdk macosx swiftc -O -D VM_QA -target "$(uname -m)-apple-macosx13.0" \
    -module-cache-path "$out/modules" -module-name CocoaWayVMQA \
    -framework Virtualization -framework AppKit -framework Security \
    "$src"/*.swift "$root/native/guest"/*.swift "$root/tests/machines/VMQADriver.swift" -o "$bin"
chmod 755 "$bin"
/usr/bin/codesign --force --sign - --timestamp=none \
    --entitlements "$src/entitlements.plist" "$bin"
/usr/bin/codesign --verify --strict "$bin"
printf '%s\n' "$bin"
