#!/bin/bash
set -euo pipefail
umask 077
ulimit -c 0
export PATH=/usr/bin:/bin
runtime=${XDG_RUNTIME_DIR:-}
if [[ $EUID == 0 || $UID != "$EUID" || $runtime != /* || ! -d $runtime || -L $runtime ||
      ! -O $runtime || ! -w $runtime || $(stat -c %a -- "$runtime") != 700 ]]; then
    printf 'G2_DMABUF_ERROR stage=environment need=nonroot_private_runtime_0700 uid=%s\n' "$EUID"
    exit 2
fi
work=$(mktemp -d -- "$runtime/dmabuf.XXXXXXXX") || {
    printf 'G2_DMABUF_ERROR stage=private_workdir\n'
    exit 2
}
trap 'rm -rf -- "$work"' EXIT
icd=/usr/share/vulkan/icd.d/virtio_icd.json
printf 'G2_DMABUF_BEGIN scope=guest-local host_transfer=not_tested zero_copy=not_tested uid=%s icd=%s\n' "$EUID" "$icd"
clean=(env -i PATH="$PATH" LC_ALL=C HOME="$work" TMPDIR="$work" XDG_RUNTIME_DIR="$work"
       VK_DRIVER_FILES="$icd" MESA_SHADER_CACHE_DISABLE=true)

# Independent budgets, including compilation and three one-second kill margins.
rc=0
timeout -k 1 10 "${clean[@]}" cc -std=c17 -O1 -Wall -Wextra -Werror -I/usr/include/libdrm \
    /host/Guest/dmabuf-caps.c -lvulkan -o "$work/probe" || rc=$?
if (( rc )); then
    printf 'G2_DMABUF_ERROR stage=build exit=%s\n' "$rc"
    exit "$rc"
fi
for phase in drm venus; do
    budget=4
    if [[ $phase == venus ]]; then budget=10; fi
    status=0
    timeout -k 1 "$budget" "${clean[@]}" "$work/probe" "$phase" || status=$?
    printf 'G2_DMABUF_PHASE name=%s exit=%s\n' "$phase" "$status"
    if (( status )); then rc=$status; fi
done
printf 'G2_DMABUF_DONE scope=guest-local host_transfer=not_tested zero_copy=not_tested exit=%s\n' "$rc"
exit "$rc"
