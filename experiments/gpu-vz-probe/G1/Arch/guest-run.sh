#!/bin/bash
set -euo pipefail
export PATH=/usr/local/sbin:/usr/local/bin:/usr/bin
finish() {
    status=$?
    printf 'G1_GUEST_RESULT exit=%s\n' "$status"
    sync
    systemctl poweroff --no-block
}
trap finish EXIT
trap 'exit 143' TERM
trap 'exit 130' INT
grep -q 'g1.phase=drm' /proc/cmdline
mkdir -p /root/g1
printf 'G1_GUEST_KERNEL '; uname -r
test "$(passwd -S root | awk '{print $2}')" = L
test "$(passwd -S alarm | awk '{print $2}')" = L
test "$(systemctl is-enabled sshd.service 2>/dev/null || true)" = masked
test "$(systemctl is-active sshd.service 2>/dev/null || true)" = inactive
printf 'G1_ACCOUNT_POLICY_PASS\n'
zcat /proc/config.gz | grep -E '^CONFIG_DRM(_VIRTIO_GPU|_VIRTIO_GPU_KMS)?='
modinfo virtio_gpu
timeout 30 gcc -std=c17 -O2 -Wall -Wextra -Werror -I/usr/include/libdrm \
    /host/Guest.c -ldrm -o /root/g1/drm-test
for round in 1 2; do
    modprobe virtio_gpu
    udevadm settle --timeout=10
    find /sys/bus/virtio/drivers/virtio_gpu -maxdepth 1 -type l -print
    ls -l /dev/dri
    timeout 35 /root/g1/drm-test
    printf 'G1_DRM_ROUND_PASS round=%s\n' "$round"
    cat /proc/interrupts > "/root/g1/interrupts-round$round.txt"
    cat "/root/g1/interrupts-round$round.txt"
    sleep 0.4
    timeout 10 modprobe -r virtio_gpu
    printf 'G1_DRIVER_UNLOAD_PASS round=%s\n' "$round"
done
dmesg > /root/g1/dmesg.txt
cat /proc/interrupts > /root/g1/interrupts.txt
printf 'G1_STOCK_DRIVER_REINITIALIZE_PASS\n'
