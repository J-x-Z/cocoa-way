#!/bin/bash
set -euo pipefail
finish() {
    status=$?
    printf 'G2_VENUS_GUEST_RESULT exit=%s\n' "$status"
    sync
    systemctl poweroff --no-block
}
trap finish EXIT
grep -q 'g2.phase=venus' /proc/cmdline
test "$(uname -r)" = 7.2.11-1-aarch64-ARCH
test "$(getconf PAGE_SIZE)" = 4096
test -s /host/.build/deps/vulkan-headers-local/include/vulkan/vulkan.h
modprobe virtio_gpu
udevadm settle --timeout=10
mkdir -p /run/g2-venus
stage=/host/.build/venus-guest-stage
if test -f "$stage/binary.sha256"; then
    (cd /host && sha256sum -c "$stage/sources.sha256")
    (cd "$stage" && sha256sum -c binary.sha256)
    install -m 700 "$stage/venus-queue.aarch64" /run/g2-venus/venus-queue
else
    timeout 45 make -f /host/Guest/venus.mk -j2 ROOT=/host OUT=/run/g2-venus
fi
sha256sum /run/g2-venus/venus-queue
timeout 60 /run/g2-venus/venus-queue
printf 'G2_VENUS_SLICE_PASS guest_go_not_promoted=true\n'
