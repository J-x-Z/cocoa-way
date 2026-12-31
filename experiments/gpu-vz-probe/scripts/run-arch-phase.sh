#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
python3 -I -B -S "$ROOT/G2/Paths.py" "$ROOT" >/dev/null
OUT="$ROOT/.build/arch"
test ! -L "$OUT"
test ! -L "$OUT/root.ext4"
test "$#" = 2
case "$1" in
cached)
    KERNEL="${G0_KERNEL:?set an absolute path to a cached kernel}"
    [[ "$KERNEL" = /* && -f "$KERNEL" && ! -L "$KERNEL" ]]
    INITRAMFS="$OUT/bootstrap.cpio.gz"
    ;;
distro)
    KERNEL="$OUT/Image"
    INITRAMFS="$OUT/g0-initramfs.img"
    ;;
*) exit 64 ;;
esac
test -s "$KERNEL"
test -s "$INITRAMFS"
if lsof -t "$OUT/root.ext4"; then
    printf 'Refusing concurrent access to the owned Arch disk\n' >&2
    exit 1
fi
printf 'ARCH_HOST_PHASE kernel=%s phase=%s\n' "$1" "$2"
shasum -a 256 "$KERNEL" "$INITRAMFS"
exec "$OUT/arch-host" "$ROOT" "$KERNEL" "$OUT/root.ext4" "$INITRAMFS" "$2"
