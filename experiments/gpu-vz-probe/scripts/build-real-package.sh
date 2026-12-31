#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="$ROOT/.build/package-work"
UPSTREAM="$WORK/containerization"
mkdir -p "$ROOT/.build/package-cache" "$ROOT/.build/package-config" "$ROOT/.build/package-security" \
    "$ROOT/.build/package-home" "$ROOT/.build/tmp" "$ROOT/.build/package-bin" "$UPSTREAM/Sources/G0Probe"
export TMPDIR="$ROOT/.build/tmp/"
export HOME="$ROOT/.build/package-home"
export CLANG_MODULE_CACHE_PATH="$ROOT/.build/module-cache"
export G0_NO_GIT_LOG="$ROOT/evidence/advance-blocked-git.log"
cp "$ROOT/scripts/no-git" "$ROOT/.build/package-bin/git"
chmod 755 "$ROOT/.build/package-bin/git"
export PATH="$ROOT/.build/package-bin:$PATH"
for FILE in Configuration.swift Protocol.swift Device.swift ConsoleIRQ.swift; do
    cmp -s "$ROOT/Sources/$FILE" "$UPSTREAM/Sources/G0Probe/$FILE" || \
        cp "$ROOT/Sources/$FILE" "$UPSTREAM/Sources/G0Probe/"
done
cmp -s "$ROOT/Integration/RealPackageMain.swift" "$UPSTREAM/Sources/G0Probe/RealPackageMain.swift" || \
    cp "$ROOT/Integration/RealPackageMain.swift" "$UPSTREAM/Sources/G0Probe/"
python3 "$ROOT/scripts/package-target.py"
make -C "$UPSTREAM" -f Makefile -f "$ROOT/Integration/PackageHarness.mk" g0-real \
    ROOT_DIR="$UPSTREAM" SCRATCH_ROOT="$ROOT/.build/package-scratch" \
    SWIFT="$(xcrun -f swift)" \
    WARNINGS_AS_ERRORS=false \
    SWIFT_CONFIGURATION="-Xswiftc -enable-experimental-feature -Xswiftc CheckImplementationOnly --scratch-path $ROOT/.build/package-scratch/build-containerization --cache-path $ROOT/.build/package-cache --config-path $ROOT/.build/package-config --security-path $ROOT/.build/package-security --jobs 2 -Xswiftc -gnone -Xcc -g0"
BIN="$(find "$ROOT/.build/package-scratch" -type f -name g0-containerization-probe | head -1)"
test -n "$BIN"
codesign --force --sign - --entitlements "$ROOT/entitlements.plist" "$BIN"
ln -sfn "$BIN" "$ROOT/.build/g0-real-package"
