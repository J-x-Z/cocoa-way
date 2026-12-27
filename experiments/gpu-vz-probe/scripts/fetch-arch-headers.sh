#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/.build/arch"
NAME=linux-aarch64-headers-7.2.11-1-aarch64.pkg.tar.xz
URL="https://mirrors.tuna.tsinghua.edu.cn/archlinuxarm/aarch64/core/$NAME"
curl -fL --max-time 140 --max-filesize 67108864 "$URL" -o "$OUT/$NAME"
curl -fL --max-time 15 --max-filesize 65536 "$URL.sig" -o "$OUT/$NAME.sig"
gpg --homedir "$OUT/gnupg" --batch --no-autostart --status-fd 1 --verify "$OUT/$NAME.sig" "$OUT/$NAME"
shasum -a 256 "$OUT/$NAME"
bsdtar -xOf "$OUT/$NAME" .PKGINFO
