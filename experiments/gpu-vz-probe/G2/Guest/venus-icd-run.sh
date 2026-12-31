#!/bin/bash
set -euo pipefail
finish() {
    status=$?
    printf 'G2_ICD_GUEST_RESULT exit=%s\n' "$status"
    sync
    systemctl poweroff --no-block
}
trap finish EXIT
grep -qw 'g2.phase=venus-icd' /proc/cmdline
test "$(uname -r)" = 7.2.11-1-aarch64-ARCH
test "$(getconf PAGE_SIZE)" = 4096
namespace=$(grep -o 'g2.namespace=metal-vz-[a-z0-9-]*' /proc/cmdline)
namespace=${namespace#g2.namespace=}
(cd /host && sha256sum -c ".build/$namespace/icd-inputs.sha256")
pacman -Q vulkan-virtio vulkan-tools vulkan-icd-loader
sha256sum /usr/share/vulkan/icd.d/virtio_icd.json /usr/lib/libvulkan_virtio.so /usr/bin/vulkaninfo
modprobe virtio_gpu
udevadm settle --timeout=10
mkdir -m 700 /run/g2-icd
export XDG_RUNTIME_DIR=/run/g2-icd
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/virtio_icd.json
export VK_LOADER_DEBUG=error,warn
export VN_DEBUG=init
unset VK_ICD_FILENAMES VK_INSTANCE_LAYERS
printf 'G2_ICD_FORCED driver=%s\n' "$VK_DRIVER_FILES"
if [[ "$namespace" == metal-vz-graphics-* ]]; then
    /bin/bash /host/Guest/venus-graphics-run.sh "$namespace"
    exit
fi
timeout 15 cc -std=c17 -O1 -Wall -Wextra -Werror /host/Guest/venus-icd-smoke.c -lvulkan -o /run/g2-icd/smoke
sha256sum /run/g2-icd/smoke
summary=0
timeout 15 vulkaninfo --summary || summary=$?
printf 'G2_ICD_SUMMARY_RESULT exit=%s\n' "$summary"
program=0
timeout 15 /run/g2-icd/smoke || program=$?
printf 'G2_ICD_PROGRAM_RESULT exit=%s\n' "$program"
test "$summary" -eq 0
test "$program" -eq 0
printf 'G2_ICD_SLICE_PASS guest_go_not_promoted=true\n'
