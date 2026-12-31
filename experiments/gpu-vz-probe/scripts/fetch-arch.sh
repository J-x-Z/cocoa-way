#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/.build/arch"
mkdir -p "$OUT" "$ROOT/evidence/arch"
URL=https://mirrors.tuna.tsinghua.edu.cn/archlinuxarm/os/ArchLinuxARM-aarch64-latest.tar.gz
if [ ! -f "$OUT/rootfs.tar.gz" ] || [ "$(stat -f %z "$OUT/rootfs.tar.gz")" != 829367415 ]; then
    curl -fL --max-time 150 --max-filesize 996147200 --speed-time 30 --speed-limit 102400 \
        -C - "$URL" -D "$ROOT/evidence/arch/rootfs-headers.log" -o "$OUT/rootfs.tar.gz"
fi
curl -fL --max-time 15 --max-filesize 65536 "$URL.sig" -o "$OUT/rootfs.tar.gz.sig"
curl -fL --max-time 15 --max-filesize 1048576 \
    'https://keyserver.ubuntu.com/pks/lookup?op=get&search=0x68B3537F39A313B3E574D06777193F152BDBE6A6' \
    -o "$OUT/build-system.asc"
shasum -a 256 "$OUT/rootfs.tar.gz" "$OUT/rootfs.tar.gz.sig"
