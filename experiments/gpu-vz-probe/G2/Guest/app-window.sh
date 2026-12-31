#!/bin/bash
# Invoked by the offline Arch boot harness after verifying the signed kit inputs.
set -euo pipefail
[[ $1 =~ ^metal-vz-graphics-app-(slot-)?(hd-|keys-hd-|trace-keys-hd-|pace-keys-hd-)?[0-9]{3}$ ]]
test "$VK_DRIVER_FILES" = /usr/share/vulkan/icd.d/virtio_icd.json
test -c /dev/dri/renderD128
width=640 height=360 count=96
if [[ $1 == *-hd-* ]]; then width=1920 height=1080; fi
if [[ $1 == *-keys-* ]]; then count=640; fi
work=$(mktemp -d /run/g2-app.XXXXXXXX)
layer=()
if [[ $1 =~ -(trace|pace)-keys- ]]; then
    policy=${BASH_REMATCH[1]}
    TMPDIR="$work" timeout 12 cc -std=c17 -O2 -Wall -Wextra -Werror -fvisibility=hidden -fPIC -shared \
        -DG2_SUSTAINED=1 /host/Guest/venus-pacing.c -lwayland-client -Wl,-z,defs -o "$work/g2-pacing.so"
    printf '%s\n' '{"file_format_version":"1.2.0","layer":{"name":"VK_LAYER_G2_pacing","type":"GLOBAL","library_path":"./g2-pacing.so","api_version":"1.4.0","implementation_version":"1","description":"Single-surface G2 FIFO timing experiment"}}' > "$work/g2-pacing.json"
    chmod 0444 "$work/g2-pacing.so" "$work/g2-pacing.json"
    layer=(CW_APP_TRACE=1 VK_LAYER_PATH="$work" VK_INSTANCE_LAYERS=VK_LAYER_G2_pacing G2_PACING="$policy")
fi
install -m 0555 "/host/.build/$1/cocoa-way-bridge" "$work/bridge"
if [[ $1 == *-slot-* ]]; then
    TMPDIR="$work" timeout 12 cc -std=c17 -O2 -Wall -Wextra -Werror -I/usr/include/libdrm \
        /host/Guest/app-slot.c -o "$work/app-slot"
    chmod 0555 "$work/app-slot"
fi
chown 61191:61191 "$work"
lanes=0
for file in /sys/class/virtio-ports/vport*/name; do
    test -f "$file" || continue
    [[ $(<"$file") =~ ^org\.cocoaway\.surface\.(control|input|graphics|cursor)\.v1$ ]] || continue
    node=$(basename "$(dirname "$file")")
    [[ $node =~ ^vport[0-9]+p[0-9]+$ ]]
    test -c "/dev/$node"
    chown 61191:61191 "/dev/$node"
    lanes=$((lanes + 1))
done
printf 'G2_APP_PORTS %d\n' "$lanes"
test "$lanes" = 4
chown 61191:61191 /dev/dri/renderD128
cd "$work"
if [[ -r g2-pacing.so ]]; then sha256sum g2-pacing.so; fi
sha256sum bridge /usr/bin/vkcube
exec timeout -k 2 30 setpriv --reuid 61191 --regid 61191 --clear-groups --no-new-privs \
    env -i PATH=/usr/bin:/bin LC_ALL=C HOME="$work" XDG_RUNTIME_DIR="$work" MESA_SHADER_CACHE_DISABLE=true \
    CW_SLOT_PROFILE=1 VK_DRIVER_FILES="$VK_DRIVER_FILES" "${layer[@]}" /bin/bash -ec '
        test "$UID" = 61191
        printf "G2_APP_UID %s\n" "$UID"
        ./bridge check /usr/bin/vkcube
        if [[ -x ./app-slot ]]; then exec ./app-slot "$1" "$3"; fi
        exec ./bridge app --paced /usr/bin/vkcube --wsi wayland --suppress_popups --width "$1" --height "$2" --c "$3"
    ' g2 "$width" "$height" "$count"
