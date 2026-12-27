#!/bin/bash
# Owner only. Stage once; explicitly request each isolated boot separately.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
root="$PWD/G2"
source_lab=${G2_SOURCE_LAB:-"$PWD"}
kernel="$source_lab/.build/arch/Image"
initrd="$source_lab/.build/arch/g0-initramfs.img"
revision=${G2_STRESS_STAGE:-064}
[[ $revision =~ ^[0-9]{3}$ ]] || exit 64
stage=venus-graphics-stage$revision
build=renderer-stress$revision
ready="$root/evidence/$stage-readiness.json"
if ! { [[ $# == 1 && $1 == stage ]] || [[ $# == 2 && $1 == --allow-boot && $2 == [ap]0[0-9][0-9] ]] ||
        [[ $# == 3 && $1 == --allow-boot && $2 == p0[0-9][0-9] && $3 == --aether-present ]]; }; then
    echo "Usage: bash G2/Stress/Owner.sh stage | --allow-boot [ap]0NN [--aether-present]" >&2
    exit 64
fi
git apply --reverse --check --directory=experiments/gpu-vz-probe G2/Stress/Continuous.patch
if [[ $1 == stage ]]; then
    python3 -B G2/Renderer/Run.py --guest-wire --name "$build" \
        ${G2_AETHER_WORK:+--aether-work "$G2_AETHER_WORK"} \
        --build "${G2_RENDERER_BUILD:-$root/.build/renderer-native-20261105/out-thread}"
    exec python3 -B G2/Bounded.py --root "$root" --seconds 45 --log "stress$revision-stage.log" -- \
        python3 -B G2/VenusGraphicsStage.py --name "$stage" \
        --compile-receipt "$root/evidence/$build/receipt.json" --kernel "$kernel" --initrd "$initrd" \
        --presentation --full-hd --wayland "${G2_XDG_SHELL:-$root/.build/venus-graphics-stage60/xdg-shell.xml}"
fi

token=$2
shift 2
number=${token:1}
ns="metal-vz-graphics-present-wl-${token:0:1}-$number-hd"
target="$root/.build/$ns"
[[ -f "$ready" && ! -e "$target" && ! -L "$target" && ! -e "$root/evidence/$ns" ]]
[[ ! -e "$root/evidence/run$number.log" && ! -e "$root/evidence/run$number.log.json" ]]
python3 -B G2/Bounded.py --root "$root" --seconds 45 --log "stress-$token-prepare.log" -- \
    python3 -B scripts/g2-prepare.py --root "$root" --metal-lab --namespace "$ns" \
    --source-image "$source_lab/G2/.build/root.ext4" --source-closeout "$source_lab/G2/evidence/closeout.json" \
    --runtime-readiness "$ready"
cp -R "$root/.build/$stage/CocoaWayGPULab.app" "$target/"
python3 -B scripts/g2-run.py --root "$root" --allow-boot --venus-graphics-lab --namespace "$ns" \
    --name "run$number" --venus-readiness "$ready" --kernel "$kernel" --initrd "$initrd" "$@"
exec python3 -B G2/Stress/Check.py "$token"
