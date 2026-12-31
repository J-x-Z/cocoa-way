#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MODE="${1:-inspect}"
case "$MODE" in inspect|echo|reject|hold|assets|irq) ;; *) exit 64;; esac
SOURCE="$MODE"
FLAGS=()
if [ "$MODE" = reject ]; then SOURCE=echo; FLAGS=(-DG0_REJECT_FEATURES); fi
if [ "$MODE" = hold ]; then SOURCE=inspect; FLAGS=(-DG0_HOLD); fi
mkdir -p "$ROOT/.build/zig-global" "$ROOT/.build/zig-local" "$ROOT/.build/tmp" "$ROOT/.build/guest-$MODE"
export TMPDIR="$ROOT/.build/tmp/"
export ZIG_GLOBAL_CACHE_DIR="$ROOT/.build/zig-global"
export ZIG_LOCAL_CACHE_DIR="$ROOT/.build/zig-local"
zig cc -target aarch64-linux-musl -static -O2 -Wall -Wextra -Werror "${FLAGS[@]}" \
    "$ROOT/Guest/$SOURCE.c" -o "$ROOT/.build/guest-$MODE/init"
chmod 755 "$ROOT/.build/guest-$MODE/init"
cd "$ROOT/.build/guest-$MODE"
printf 'init\n' | cpio -o -H newc | gzip -n > "$ROOT/.build/$MODE.cpio.gz"
