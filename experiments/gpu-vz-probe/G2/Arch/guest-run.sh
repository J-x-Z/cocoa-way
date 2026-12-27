#!/bin/bash
set -euo pipefail
export PATH=/usr/local/sbin:/usr/local/bin:/usr/bin
if grep -qw 'g2.phase=venus-reset' /proc/cmdline || grep -qw 'g2.phase=venus-fault' /proc/cmdline; then
    exec /bin/bash /host/Guest/venus-reset-run.sh
fi
if grep -qw 'g2.phase=venus-icd' /proc/cmdline; then
    exec /bin/bash /host/Guest/venus-icd-run.sh
fi
if grep -q 'g2.phase=venus' /proc/cmdline; then
    exec /bin/bash /host/Guest/venus-run.sh
fi
finish() {
    status=$?
    printf 'G2_GUEST_RESULT exit=%s\n' "$status"
    sync
    systemctl poweroff --no-block
}
trap finish EXIT
trap 'exit 143' TERM
trap 'exit 130' INT
grep -q 'g2.phase=coherence' /proc/cmdline
test "$(uname -r)" = 7.2.11-1-aarch64-ARCH
test "$(getconf PAGE_SIZE)" = 4096
test "$(passwd -S root | awk '{print $2}')" = L
test "$(passwd -S alarm | awk '{print $2}')" = L
test "$(systemctl is-enabled sshd.service 2>/dev/null || true)" = masked
test "$(systemctl is-active sshd.service 2>/dev/null || true)" = inactive
printf 'G2_ACCOUNT_KERNEL_POLICY_PASS\n'
mkdir -p /root/g2/module
install -m 600 /host/Guest/g2_shared62.c /root/g2/module/g2_shared62.c
install -m 600 /host/Guest/Makefile /root/g2/module/Makefile
timeout 45 make -C "/usr/lib/modules/$(uname -r)/build" M=/root/g2/module -j2 modules
timeout 30 gcc -std=c17 -O2 -Wall -Wextra -Werror -I/usr/include/libdrm /host/Guest/gpu-contract.c -ldrm -o /root/g2/gpu-contract
for round in 1 2; do
    timeout 25 insmod /root/g2/module/g2_shared62.ko cycles=16 max_seed=1
    dmesg | grep 'G2_'
    cat /proc/interrupts > "/root/g2/interrupts-round$round.txt"
    timeout 10 rmmod g2_shared62
    printf 'G2_LAB_ROUND_PASS round=%s\n' "$round"
done
modprobe virtio_gpu
udevadm settle --timeout=10
find /sys/bus/virtio/drivers/virtio_gpu -maxdepth 1 -type l -print
timeout 15 /root/g2/gpu-contract
timeout 10 modprobe -r virtio_gpu
dmesg > /root/g2/dmesg.txt
printf 'G2_SLICE_PASS gate2_go=false\n'
