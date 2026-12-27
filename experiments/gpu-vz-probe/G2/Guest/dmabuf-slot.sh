#!/bin/bash
set -euo pipefail
umask 077
ulimit -c 0
export PATH=/usr/bin:/bin
runtime=${XDG_RUNTIME_DIR:-}
if [[ $UID != 61191 || $EUID != 61191 || $runtime != /* || ! -d $runtime || -L $runtime ||
      ! -O $runtime || ! -w $runtime || $(stat -c %a -- "$runtime") != 700 ]]; then
    printf 'G2_DMABUF_SLOT_ERROR stage=runtime need=uid61191_private_0700 uid=%s\n' "$EUID"
    exit 2
fi
work=$(mktemp -d -- "$runtime/dmabuf-slot.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
clean=(env -i PATH="$PATH" LC_ALL=C HOME="$work" TMPDIR="$work" XDG_RUNTIME_DIR="$work")
stage=build
rc=0
timeout -k 1 10 "${clean[@]}" cc -std=c17 -O2 -Wall -Wextra -Werror -I/usr/include/libdrm \
    /host/Guest/dmabuf-slot.c -o "$work/probe" || rc=$?
if (( !rc )); then
    stage=run
    timeout -k 1 16 "${clean[@]}" "$work/probe" || rc=$?
fi
if (( rc )); then printf 'G2_DMABUF_SLOT_ERROR stage=%s exit=%u\n' "$stage" "$rc"; fi
exit "$rc"
