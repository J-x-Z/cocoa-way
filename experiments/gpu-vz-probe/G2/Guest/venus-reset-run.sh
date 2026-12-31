#!/bin/bash
set -euo pipefail
owned=()
finish() {
    status=$?
    for pid in "${owned[@]}"; do
        if kill -0 "$pid" 2>/dev/null; then kill -KILL "$pid"; fi
        wait "$pid" 2>/dev/null || true
    done
    printf 'G2_RESET_GUEST_RESULT exit=%s\n' "$status"
    sync
    systemctl poweroff --no-block
}
trap finish EXIT
fault=false
if grep -qw 'g2.phase=venus-fault' /proc/cmdline; then fault=true
else grep -qw 'g2.phase=venus-reset' /proc/cmdline; fi
test "$(uname -r)" = 7.2.11-1-aarch64-ARCH
namespace=$(grep -o 'g2.namespace=metal-vz-[a-z0-9-]*' /proc/cmdline)
namespace=${namespace#g2.namespace=}
stage=$(cat "/host/.build/$namespace/reset-stage.txt")
[[ "$stage" =~ ^venus-reset-stage[0-9]{1,3}$ ]]
(cd /host && sha256sum -c ".build/$stage/sources.sha256")
(cd "/host/.build/$stage" && sha256sum -c binary.sha256)
mkdir -m 700 /run/g2-venus
install -m 700 "/host/.build/$stage/venus-queue.aarch64" /run/g2-venus/venus-queue
modprobe virtio_gpu
udevadm settle --timeout=10
/run/g2-venus/venus-queue --gated > /run/g2-venus/gated.log 2>&1 &
pid=$!; owned+=("$pid")
for ((i=0; i<500; i++)); do
    test ! -f "/host/.build/$namespace/reset-armed" || break
    kill -0 "$pid"
    sleep 0.01
done
test -f "/host/.build/$namespace/reset-armed"
test -f /run/g2-venus/gate-ready
rounds=16
if "$fault"; then
    kill -KILL "$pid"
    old=0; wait "$pid" || old=$?
    owned=()
    test "$old" -eq 137
    printf 'G2_FAULT_OLD_PRODUCER_REAPED status=%s\n' "$old"
    for ((i=0; i<500; i++)); do
        test ! -f "/host/.build/$namespace/fault-drained" || break
        sleep 0.01
    done
    test -f "/host/.build/$namespace/fault-drained"
    printf 'G2_FAULT_NATIVE_DRAINED\n'
    rounds=1
else
device=
for path in /sys/bus/virtio/drivers/virtio_gpu/virtio*; do
    test -e "$path/device" || continue
    test "$(cat "$path/device")" = 0x0010 || continue
    test -z "$device"
    device=${path##*/}
done
test -n "$device"
printf 'G2_RESET_UNBIND_BEGIN device=%s owned_pid=%s\n' "$device" "$pid"
timeout 8 bash -c 'printf "%s" "$1" > /sys/bus/virtio/drivers/virtio_gpu/unbind' _ "$device"
printf 'G2_RESET_UNBOUND device=%s\n' "$device"
# The deliberately abandoned old-generation ioctl must not receive a success
# reply. Kill only this owned producer after the real driver reset completed.
kill -KILL "$pid" 2>/dev/null || true
old=0; wait "$pid" || old=$?
owned=()
test "$old" -eq 137
cat /run/g2-venus/gated.log
printf 'G2_RESET_OLD_PRODUCER_REAPED status=%s\n' "$old"
timeout 8 bash -c 'printf "%s" "$1" > /sys/bus/virtio/drivers/virtio_gpu/bind' _ "$device"
udevadm settle --timeout=10
printf 'G2_RESET_REBOUND device=%s\n' "$device"
fi
for worker in 1 2; do
    (
        for ((round=1; round<=rounds; round++)); do
            timeout 8 /run/g2-venus/venus-queue > "/run/g2-venus/worker-$worker-$round.log" 2>&1
            grep -q 'G2_VENUS_GUEST_PASS checks=16399 allocations=1 frees=1' "/run/g2-venus/worker-$worker-$round.log"
            cat "/run/g2-venus/worker-$worker-$round.log"
            printf 'G2_RESET_LOAD worker=%s round=%s\n' "$worker" "$round"
            sleep 0.1
        done
    ) &
    owned+=("$!")
done
for pid in "${owned[@]}"; do wait "$pid"; done
owned=()
if "$fault"; then printf 'G2_FAULT_SLICE_PASS workers=2 rounds=1 completed=2\n'
else printf 'G2_RESET_SLICE_PASS workers=2 rounds=16 completed=32 private_id62=false\n'; fi
