#!/bin/bash
set -euo pipefail
export PATH=/usr/local/sbin:/usr/local/bin:/usr/bin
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
test "$namespace" = g2.namespace=metal-vz-graphics-app-fte-ready-a1
namespace=${namespace#g2.namespace=}
(cd /host && sha256sum --strict -c ".build/$namespace/icd-inputs.sha256")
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
test "$(stat -c %a /run/g2-icd)" = 700
cd /run/g2-icd
/bin/bash /host/Ready/umu.sh "$namespace"
