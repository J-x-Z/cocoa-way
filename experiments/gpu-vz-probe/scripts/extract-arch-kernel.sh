#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
python3 -I -B -S "$ROOT/G2/Paths.py" "$ROOT" >/dev/null
OUT="$ROOT/.build/arch"
test ! -L "$OUT"
[[ ! -L "$OUT/Image" && ! -L "$OUT/g0-initramfs.img" ]]
if lsof -t "$OUT/root.ext4"; then
    printf 'Refusing to read kernel assets from an image still open by a VM\n' >&2
    exit 1
fi
DEBUGFS="${HOMEBREW_PREFIX:-$(brew --prefix)}/opt/e2fsprogs/sbin/debugfs"
cd "$OUT"
"$DEBUGFS" -R "stat /boot/Image" "$OUT/root.ext4"
"$DEBUGFS" -R "dump /boot/Image Image" "$OUT/root.ext4"
"$DEBUGFS" -R "dump /boot/g0-initramfs.img g0-initramfs.img" "$OUT/root.ext4"
test -s "$OUT/Image"
test -s "$OUT/g0-initramfs.img"
file "$OUT/Image" "$OUT/g0-initramfs.img"
shasum -a 256 "$OUT/Image" "$OUT/g0-initramfs.img"
