#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
python3 -I -B -S "$ROOT/G2/Paths.py" "$ROOT" >/dev/null
OUT="$ROOT/.build/guest-agent"
LAYER="${G0_VMINIT_LAYER:?set an absolute path to the pinned vminit OCI layer}"
[[ "$LAYER" = /* && -f "$LAYER" && ! -L "$LAYER" && ! -L "$OUT" && ! -L "$OUT/sbin" ]]
[[ "$(shasum -a 256 < "$LAYER")" == "288a5de3805fef8beec785de9bd9f57857c26d04ac96b562a28cbcb352814b19  -" ]]
mkdir -p "$OUT/sbin" "$ROOT/.build/tmp"
export TMPDIR="$ROOT/.build/tmp/"
export ZIG_GLOBAL_CACHE_DIR="$ROOT/.build/zig-global"
export ZIG_LOCAL_CACHE_DIR="$ROOT/.build/zig-local"
if [ ! -f "$OUT/sbin/vminitd" ]; then tar -xf "$LAYER" -C "$OUT" ./sbin/vminitd; fi
file "$OUT/sbin/vminitd"
shasum -a 256 "$OUT/sbin/vminitd" "$LAYER"
zig cc -target aarch64-linux-musl -static -O2 -Wall -Wextra -Werror "$ROOT/Guest/agent.c" -o "$OUT/init"
zig cc -target aarch64-linux-musl -static -O2 -Wall -Wextra -Werror -DG0_AGENT_CHILD "$ROOT/Guest/echo.c" -o "$OUT/g0-echo"
cd "$OUT"
printf 'init\ng0-echo\nsbin\nsbin/vminitd\n' | cpio -o -H newc | gzip -n > "$ROOT/.build/agent.cpio.gz"
