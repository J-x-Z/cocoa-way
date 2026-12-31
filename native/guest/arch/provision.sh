#!/usr/bin/bash
# Inside a fresh, offline staging guest only. The seed itself is immutable.
set -euo pipefail
export PATH=/usr/bin:/usr/sbin LC_ALL=C
[[ $(id -u) == 0 && $(uname -m) == aarch64 && $(getconf PAGE_SIZE) == 4096 ]]
grep -qw 'cw.provision=1' /proc/cmdline
test "$(findmnt -no SOURCE /)" = /dev/vda
test "$(uname -r)" = 7.2.11-1-aarch64-ARCH
test ! -e /sys/class/net/eth0
cd /var/lib/cw-bootstrap
trap 'rc=$?; if ((rc)); then tail -48 /run/cw-install.log 2>/dev/null || :; echo "CW_ARCH_FAILED status=$rc"; fi; sync' EXIT
sha256sum --quiet --strict -c SHA256SUMS
test "$(wc -l < package-plan.rows)" = 98
test "$(systemctl is-enabled sshd.service || :)" = masked
for account in root alarm; do test "$(passwd -S "$account" | cut -d" " -f2)" = L; done

# Start a new line after the virtual terminal's initial capability query.
printf '\nCW_ARCH_INSTALL\n'
# No mirror, sync database, host keyring or signing key in the final base.
install -d -m700 /run/cw-keyring
{
  pacman-key --gpgdir /run/cw-keyring --init
  pacman-key --gpgdir /run/cw-keyring --populate archlinuxarm
  printf '%s\n' '[options]' 'SigLevel = Required TrustedOnly' 'LocalFileSigLevel = Required TrustedOnly' > /run/cw.conf
  pacman --config /run/cw.conf --gpgdir /run/cw-keyring -U --needed --noconfirm --noprogressbar packages/*.pkg.tar.xz
  pacman -Dk
  names=()
  while IFS='|' read -r name version _; do
    test "$(pacman -Q "$name")" = "$name $version"
    names+=("$name")
  done < package-plan.rows
  pacman -Qk "${names[@]}"
} >/run/cw-install.log 2>&1
echo CW_ARCH_PACKAGES=98

k=$(uname -r)
depmod -a "$k"
modinfo -k "$k" virtio_gpu >/dev/null
modinfo -k "$k" virtiofs >/dev/null
mkinitcpio -c mkinitcpio.conf -k "$k" -g /boot/g0-initramfs.img >>/run/cw-install.log 2>&1
test -s /boot/g0-initramfs.img
test -s /boot/Image
install -d -m755 /host
! grep -qw /host /etc/fstab || exit 3
printf '%s\n' 'g0host /host virtiofs ro,nodev,nosuid 0 0' >> /etc/fstab
install -m644 g0-run.service /etc/systemd/system/g0-run.service
ln -s ../g0-run.service /etc/systemd/system/multi-user.target.wants/g0-run.service
test "$(systemctl is-enabled sshd.service || :)" = masked
test "$(systemctl is-enabled sshd.socket || :)" = masked
sha256sum /boot/Image /boot/g0-initramfs.img
cd /
rm -f /etc/systemd/system/cw-bootstrap.service
rm -rf /var/lib/cw-bootstrap
sync
echo CW_ARCH_READY
