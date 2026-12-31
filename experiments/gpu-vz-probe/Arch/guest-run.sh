#!/bin/bash
set -euo pipefail
export PATH=/usr/local/sbin:/usr/local/bin:/usr/bin
export MAKEFLAGS=-j2
packages=(vulkan-tools vulkan-swrast vulkan-virtio mesa vulkan-headers gcc glslang make linux-aarch64-headers)
firmware_ignore=$(pacman -Qq | grep '^linux-firmware\($\|-\)' | paste -sd, -)
phase=$(sed -n 's/.*g0.phase=\([^ ]*\).*/\1/p' /proc/cmdline)
finish() {
    result=$?
    printf 'ARCH_PHASE_RESULT phase=%s exit=%s\n' "$phase" "$result"
    sync
    systemctl poweroff --no-block
}
trap finish EXIT
trap 'exit 143' TERM
trap 'exit 130' INT
usermod --lock root
usermod --lock alarm
systemctl mask sshd.service
systemctl disable sshd.service || true
printf 'ARCH_GUEST_ACCOUNT_POLICY root=%s alarm=%s ssh=%s\n' \
    "$(passwd -S root | awk '{print $2}')" "$(passwd -S alarm | awk '{print $2}')" \
    "$(systemctl is-enabled sshd.service 2>/dev/null || true)"
mkdir -p /var/lib/gpu-vz-probe /root/g0
count=$(cat /var/lib/gpu-vz-probe/boots 2>/dev/null || printf 0)
printf '%s\n' "$((count + 1))" > /var/lib/gpu-vz-probe/boots
printf 'ARCH_PERSISTENT_BOOT previous=%s current=%s\n' "$count" "$((count + 1))"
cat /etc/os-release
uname -a
printf 'Server = https://mirrors.tuna.tsinghua.edu.cn/archlinuxarm/$arch/$repo\n' > /etc/pacman.d/mirrorlist
case "$phase" in
command)
    request=/host/.build/arch/request/command.sh
    test -f "$request" && test ! -L "$request"
    bytes=$(stat -c %s "$request")
    test "$bytes" -gt 0 && test "$bytes" -le 16384
    cp "$request" /root/g0/request.sh
    chmod 600 /root/g0/request.sh
    sha256sum /root/g0/request.sh
    printf 'ARCH_COMMAND_BEGIN bytes=%s timeout_seconds=100\n' "$bytes"
    timeout 100 bash --noprofile --norc /root/g0/request.sh
    printf 'ARCH_COMMAND_PASS\n'
    ;;
inventory|persistence)
    pacman -Q
    find /usr/lib/modules -type f -name '*uio*'
    ip address
    ip route
    curl -If --max-time 15 https://archlinuxarm.org
    stat -c 'ARCH_ROOT_OWNER uid=%u gid=%g mode=%a' /usr/bin/su /etc/shadow
    if [ "$phase" = persistence ]; then
        pacman -Dk
        pacman -Q linux-aarch64 linux-aarch64-headers vulkan-tools vulkan-swrast vulkan-virtio mesa
        test -s /root/g0/compute-readback.bin
        sha256sum /root/g0/compute-readback.bin
        printf 'ARCH_UPDATED_PERSISTENCE_PASS\n'
    fi
    ;;
keyring)
    pacman-conf SigLevel
    timeout 100 pacman-key --init
    timeout 25 pacman-key --populate archlinuxarm
    ;;
download|plan)
    if [ -e /var/lib/pacman/db.lck ] && ! pgrep -x pacman; then
        rm /var/lib/pacman/db.lck
        printf 'ARCH_REMOVED_STALE_PACMAN_LOCK\n'
    fi
    if [ ! -e /var/lib/gpu-vz-probe/databases-synced ]; then
        timeout 35 pacman -Sy --noconfirm --noprogressbar
        date -u > /var/lib/gpu-vz-probe/databases-synced
        sha256sum /var/lib/pacman/sync/*.db
    fi
    if [ "$phase" = plan ]; then
        pacman-conf SigLevel
        pacman -Qi linux-firmware
        sha256sum /var/lib/pacman/sync/*.db
        printf 'ARCH_FIRMWARE_DATA_IGNORE=%s\n' "$firmware_ignore"
        timeout 35 pacman -Sup --ignore "$firmware_ignore" --needed --noconfirm \
            --print-format 'ARCH_PACKAGE|%n|%v|%s|%h|%l' "${packages[@]}"
    else
        timeout 80 pacman -Suw --ignore "$firmware_ignore" --needed --noconfirm --noprogressbar "${packages[@]}"
    fi
    ;;
install|repair)
    # Only the unneeded physical-hardware firmware data stays at the rootfs version.
    # All ABI-bearing packages participate in a single dependency-checked full upgrade.
    pacman-conf SigLevel
    printf 'ARCH_FIRMWARE_DATA_IGNORE=%s\n' "$firmware_ignore"
    if [ -e /var/lib/pacman/db.lck ] && ! pgrep -x pacman; then rm /var/lib/pacman/db.lck; fi
    pacman -Sup --ignore "$firmware_ignore" --needed --noconfirm \
        --print-format '%n|%v|%s|%h|%l' "${packages[@]}" | sort > /root/g0/install-plan.txt
    if [ "$phase" = install ]; then
        sort /host/.build/arch/package-plan.rows | cmp - /root/g0/install-plan.txt
    else
        # Cached packages print size=0 and file:// URLs; identity is name/version/SHA256.
        comm -13 <(cut -d'|' -f1,2,4 /host/.build/arch/package-plan.rows | sort) \
            <(cut -d'|' -f1,2,4 /root/g0/install-plan.txt | sort) > /root/g0/unexpected-packages.txt
        test ! -s /root/g0/unexpected-packages.txt
        printf 'ARCH_PINNED_REMAINDER_RECOVERY remaining=%s\n' "$(wc -l < /root/g0/install-plan.txt)"
    fi
    printf 'ARCH_PINNED_INSTALL_PLAN_PASS\n'
    cp -u /host/.build/arch/packages/*.pkg.tar.* /var/cache/pacman/pkg/
    timeout 115 pacman -Su --ignore "$firmware_ignore" --needed --noconfirm --noprogressbar \
        --cachedir /var/cache/pacman/pkg "${packages[@]}"
    if ! pacman -Qk linux-aarch64; then
        printf 'ARCH_RESTORE_INTERRUPTED_KERNEL_FILES\n'
        timeout 110 pacman -S --noconfirm --noprogressbar --cachedir /var/cache/pacman/pkg \
            linux-aarch64=7.2.11-1
    fi
    pinned_names=()
    while IFS='|' read -r name version rest; do
        test "$(pacman -Q "$name")" = "$name $version"
        pinned_names+=("$name")
    done < /host/.build/arch/package-plan.rows
    pacman -Dk
    pacman -Qk "${pinned_names[@]}"
    printf 'ARCH_ALL_98_PINNED_FILES_PRESENT_PASS\n'
    printf 'ARCH_ALL_98_PINNED_VERSIONS_PASS\n'
    ;;
kernel)
    printf 'ARCH_KERNEL_ASSETS\n'
    ls -l /boot /usr/lib/modules
    zcat /proc/config.gz | grep -E 'CONFIG_(MODULES|UIO|VFIO|ARM64_.*PAGES|VIRTIO|EXT4)'
    grep -q '^g0host ' /etc/fstab || printf 'g0host /host virtiofs ro 0 0\n' >> /etc/fstab
    version=$(find /usr/lib/modules -mindepth 1 -maxdepth 1 -type d -printf '%f\n' | sort -V | tail -1)
    timeout 30 depmod -a "$version"
    printf 'ARCH_TARGET_MODULE_INDEX version=%s modules=%s\n' "$version" \
        "$(find "/usr/lib/modules/$version/kernel" -type f -name '*.ko*' | wc -l)"
    timeout 110 mkinitcpio -c /host/Arch/mkinitcpio.conf -k "$version" -g /boot/g0-initramfs.img
    sha256sum /boot/Image /boot/g0-initramfs.img
    ;;
g0-uio)
    modprobe uio_pci_generic
    cat /proc/interrupts
    /host/.build/arch/g0-uio
    cat /proc/interrupts
    ;;
g0)
    test -d "/usr/lib/modules/$(uname -r)/build"
    cp /proc/config.gz /root/g0/kernel-config.gz
    cp -a /host/Arch/virtio63 /root/g0/
    timeout 75 make -j2 -C "/usr/lib/modules/$(uname -r)/build" M=/root/g0/virtio63 modules
    modinfo /root/g0/virtio63/g0_virtio63.ko
    cat /proc/interrupts
    for rounds in 1 16 64; do
        insmod /root/g0/virtio63/g0_virtio63.ko rounds="$rounds" payload_len=224
        sleep 0.2
        find /sys/bus/virtio/drivers/g0_virtio63 -maxdepth 1 -type l -print
        rmmod g0_virtio63
    done
    cat /proc/interrupts
    dmesg | grep -E 'G0_LAB63|g0_virtio63|nobody cared|Disabling IRQ'
    test "$(dmesg | grep -c G0_LAB63_KERNEL_ECHO_PASS)" -eq 3
    printf 'ARCH_G0_LAB63_MODULE_CYCLES_PASS cycles=3\n'
    ;;
vulkan)
    printf 'ARCH_VULKAN_PACKAGES\n'
    pacman -Q vulkan-tools vulkan-swrast vulkan-virtio mesa
    ls -l /dev/dri || true
    ls -l /usr/share/vulkan/icd.d
    export XDG_RUNTIME_DIR=/run/g0-vulkan
    mkdir -p "$XDG_RUNTIME_DIR"
    chmod 700 "$XDG_RUNTIME_DIR"
    export LP_NUM_THREADS=2
    timeout 30 vulkaninfo --summary
    timeout 30 vulkaninfo > /root/g0/vulkaninfo-full.txt 2>&1
    cc -O2 -Wall -Wextra -Werror /host/Arch/vulkan-workload.c -lvulkan -o /root/g0/vulkan-workload
    glslangValidator -V --target-env vulkan1.1 -o /root/g0/compute.spv /host/Arch/compute.comp
    timeout 30 /root/g0/vulkan-workload /root/g0/compute.spv /root/g0/compute-readback.bin
    sha256sum /root/g0/compute-readback.bin
    venus=$(find /usr/share/vulkan/icd.d -name '*virtio*' -print -quit)
    if [ -n "$venus" ]; then
        result=0
        timeout 20 env VK_DRIVER_FILES="$venus" vulkaninfo --summary || result=$?
        printf 'VULKAN_FORCED_VENUS_RESULT exit=%s icd=%s\n' "$result" "$venus"
    fi
    ;;
*) exit 64 ;;
esac
