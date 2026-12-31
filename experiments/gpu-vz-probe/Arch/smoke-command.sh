set -euo pipefail
printf 'ARCH_REUSABLE_COMMAND_SMOKE\n'
uname -r
pacman -Q vulkan-tools vulkan-swrast linux-aarch64 linux-aarch64-headers
test "$(passwd -S root | awk '{print $2}')" = L
test "$(passwd -S alarm | awk '{print $2}')" = L
test "$(systemctl is-enabled sshd.service 2>/dev/null || true)" = masked
test "$(systemctl is-active sshd.service 2>/dev/null || true)" = inactive
test ! -d /dev/dri
sha256sum /root/g0/compute-readback.bin
printf 'ARCH_REUSABLE_COMMAND_SMOKE_PASS locked_passwords=true ssh_inactive=true\n'
