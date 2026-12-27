#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/.build/arch"
mkdir -p "$OUT/gnupg"
chmod 700 "$OUT/gnupg"
GPG=(gpg --homedir "$OUT/gnupg" --batch --no-autostart)
"${GPG[@]}" --with-colons --import-options show-only --import "$OUT/build-system.asc" | \
    grep '^fpr:::::::::68B3537F39A313B3E574D06777193F152BDBE6A6:'
"${GPG[@]}" --import "$OUT/build-system.asc"
"${GPG[@]}" --status-fd 1 --verify "$OUT/rootfs.tar.gz.sig" "$OUT/rootfs.tar.gz"
printf '%s  %s\n' 42a4eeaa038994ffd31fa173256ef2f0ef511358eeb41b9ea1f8626391b9b319 \
    "$OUT/rootfs.tar.gz" | shasum -a 256 -c -
