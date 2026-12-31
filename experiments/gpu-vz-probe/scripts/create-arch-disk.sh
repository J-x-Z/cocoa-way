#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
python3 -I -B -S "$ROOT/G2/Paths.py" "$ROOT" >/dev/null
OUT="$ROOT/.build/arch"
test ! -L "$OUT"
test ! -L "$OUT/root.ext4"
test ! -e "$OUT/root.ext4"
test -s "$OUT/rootfs.tar.gz"
"${HOMEBREW_PREFIX:-$(brew --prefix)}/opt/e2fsprogs/sbin/mke2fs" -t ext4 -b 4096 -L G0_ARCH -m 0 \
    -E lazy_itable_init=1,lazy_journal_init=1 "$OUT/root.ext4" 2097152
shasum -a 256 "$OUT/rootfs.tar.gz"
