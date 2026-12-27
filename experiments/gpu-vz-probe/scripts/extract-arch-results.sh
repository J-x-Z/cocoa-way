#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
python3 -I -B -S "$ROOT/G2/Paths.py" "$ROOT" >/dev/null
OUT="$ROOT/.build/arch"
test ! -L "$OUT"
DEST="$ROOT/evidence/arch/guest-results"
[[ ! -L "$ROOT/evidence/arch" && ! -L "$DEST" ]]
if lsof -t "$OUT/root.ext4"; then
    printf 'Refusing offline extraction while the Arch disk is open\n' >&2
    exit 1
fi
mkdir -p "$DEST"
DEBUGFS="${HOMEBREW_PREFIX:-$(brew --prefix)}/opt/e2fsprogs/sbin/debugfs"
cd "$DEST"
for name in vulkaninfo-full.txt compute.spv compute-readback.bin vulkan-workload kernel-config.gz; do
    test ! -L "$name"
    "$DEBUGFS" -R "dump /root/g0/$name $name" "$OUT/root.ext4"
    test -s "$DEST/$name"
done
for path in /var/log/pacman.log /root/g0/virtio63/g0_virtio63.ko /var/lib/pacman/sync/{core,extra}.db; do
    test ! -L "${path##*/}"
    "$DEBUGFS" -R "dump $path ${path##*/}" "$OUT/root.ext4"
done
shasum -a 256 "$DEST/"*
