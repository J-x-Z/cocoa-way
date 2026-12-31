#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/.build/contract"
SOURCE="$ROOT/evidence/environment-20261020/containerization"
SHA="$(jq -r .sha "$SOURCE/main.json")"
test "$SHA" = 836080dd4b8090372035882116a264053a22ff04
mkdir -p "$OUT" "$ROOT/.build/module-cache" "$ROOT/.build/tmp"
export TMPDIR="$ROOT/.build/tmp/"
curl -fSL --max-time 25 --max-filesize 1048576 \
    "https://raw.githubusercontent.com/apple/containerization/$SHA/Sources/ContainerizationExtras/AddressAllocator.swift" \
    -o "$OUT/AddressAllocator.swift"
printf 'import Virtualization\n' > "$OUT/VZInstanceExtension.swift"
awk '/^public protocol VZInstanceExtension: Sendable/{p=1} p{print} p && /^}/{exit}' \
    "$SOURCE/VZVirtualMachineInstance.swift" >> "$OUT/VZInstanceExtension.swift"
# Keep Apple's license in the generated local source snapshot.
head -16 "$SOURCE/VZVirtualMachineInstance.swift" > "$OUT/LICENSE-header.txt"
rg -q 'func configureVZ' "$OUT/VZInstanceExtension.swift"
xcrun swiftc -target arm64-apple-macos27.0 -swift-version 5 -warnings-as-errors \
    -module-cache-path "$ROOT/.build/module-cache" -D G0_SOURCE_CONTRACT_TEST \
    "$ROOT/Sources/Configuration.swift" "$ROOT/Sources/Protocol.swift" "$ROOT/Sources/Device.swift" "$ROOT/Sources/ConsoleIRQ.swift" \
    "$OUT/AddressAllocator.swift" "$OUT/VZInstanceExtension.swift" \
    "$ROOT/Tests/ContractSupport.swift" "$ROOT/Integration/ContainerizationG0Extension.swift" \
    -o "$OUT/contract-test"
"$OUT/contract-test"
