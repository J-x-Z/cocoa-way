#!/bin/bash
set -euo pipefail
test "${VK_DRIVER_FILES:-}" = /usr/share/vulkan/icd.d/virtio_icd.json
test "${XDG_RUNTIME_DIR:-}" = /run/g2-icd
test "$(stat -c %a /run/g2-icd)" = 700
cd /run/g2-icd
if [[ "$1" =~ ^metal-vz-graphics-dmabuf-(slot-)?[0-9]{3}$ ]]; then
    probe=caps
    if [[ -n "${BASH_REMATCH[1]}" ]]; then probe=slot; fi
    test "$(ls /sys/class/net)" = lo
    test -c /dev/dri/renderD128
    work=$(mktemp -d /run/g2-dmabuf.XXXXXXXX)
    chown 61191:61191 "$work" /dev/dri/renderD128
    cd "$work"
    exec timeout -k 2 30 setpriv --reuid 61191 --regid 61191 --clear-groups --no-new-privs \
        env -i PATH=/usr/bin:/bin LC_ALL=C HOME="$work" XDG_RUNTIME_DIR="$work" \
        /bin/bash "/host/Guest/dmabuf-$probe.sh"
fi
if [[ "${1:-}" =~ ^metal-vz-graphics-fex-(thunk|mesa|coast|wine|veneer|solid)-[0-9]{3}$ ]]; then
    exec /bin/bash /host/Games/fex/venus.sh "$1"
fi
if [[ "${1:-}" =~ ^metal-vz-graphics-app-play-(rx-|one-|two-)?[0-9]{3}$ ]]; then
    exec /bin/bash /host/Games/play.sh "$1"
fi
if [[ "${1:-}" =~ ^metal-vz-graphics-app-(slot-)?(hd-|keys-hd-|trace-keys-hd-|pace-keys-hd-)?[0-9]{3}$ ]]; then
    exec /bin/bash /host/Guest/app-window.sh "$1"
fi
if [[ "${1:-}" =~ ^metal-vz-graphics-zink-(ra(128|512)-)?[0-9]{3}$ ]]; then
    ra="${BASH_REMATCH[2]:-}"
    unset DISPLAY WAYLAND_DISPLAY LIBGL_ALWAYS_SOFTWARE
    export EGL_PLATFORM=surfaceless MESA_LOADER_DRIVER_OVERRIDE=zink GALLIUM_DRIVER=zink
    export MESA_SHADER_CACHE_DISABLE=true
    pacman -Q mesa libglvnd
    timeout 12 cc -std=c17 -O2 -Wall -Wextra -Werror /host/Guest/zink-caps.c -lvulkan -o zink-caps
    timeout -k 2 10 ./zink-caps
    timeout 12 cc -std=c17 -O2 -Wall -Wextra -Werror /host/Guest/zink.c -lEGL -lGLESv2 -o zink
    sha256sum zink /usr/lib/dri/zink_dri.so /usr/lib/libEGL_mesa.so.0
    # One disposable, offline VM. Never change the Host or the base image.
    knob=/sys/block/vda/queue/read_ahead_kb
    original=$(<"$knob")
    if [[ -n "$ra" ]]; then
        trap 'printf "%s\n" "$original" > "$knob"' EXIT
        printf '%s\n' "$ra" > "$knob"
    fi
    printf 'G2_ZINK_RA before=%s active=%s\n' "$original" "$(<"$knob")"
    timeout -k 2 30 stdbuf -oL ./zink
    if [[ -n "$ra" ]]; then
        printf '%s\n' "$original" > "$knob"
        trap - EXIT
    fi
    test "$(<"$knob")" = "$original"
    printf 'G2_ZINK_RESTORED %s\n' "$original"
    exit 0
fi
if [[ "${1:-}" == metal-vz-graphics-wayland-* || "${1:-}" == metal-vz-graphics-present-wl-* ]]; then
    unset DISPLAY WAYLAND_DISPLAY MESA_VK_WSI_DEBUG MESA_VK_WSI_HEADLESS_SWAPCHAIN
    xml="/host/.build/$1/xdg-shell.xml"
    size=small
    mode=guest
    if [[ "$1" == metal-vz-graphics-present-wl-* ]]; then
        mode=bridge
        case "$1" in
            *-wl-i-*) mode=input ;;
            *-wl-t-*) mode=clock ;;
            *-wl-s-*) mode=split-clock ;;
            *-wl-a-*) mode=trace ;;
            *-wl-p-*) mode=pace ;;
        esac
        modprobe vmw_vsock_virtio_transport
    fi
    if [[ "$1" == *-720 ]]; then size=720; fi
    if [[ "$1" == *-hd ]]; then size=1080; fi
    sustained=0
    if [[ "$1" == metal-vz-graphics-present-wl-[ap]-0[0-9][0-9]-hd ]]; then sustained=1; fi
    timeout 5 wayland-scanner server-header "$xml" xdg-shell.h
    timeout 5 wayland-scanner private-code "$xml" xdg-shell.c
    timeout 12 cc -std=c17 -O1 -Wall -Wextra -Werror -Wno-unused-parameter -I. -I/usr/include/libdrm \
        -DG2_SUSTAINED="$sustained" /host/Guest/venus-wayland.c xdg-shell.c -lwayland-server -o wayland-test
    if [[ "$mode" == trace || "$mode" == pace ]]; then
        timeout 12 cc -std=c17 -O2 -Wall -Wextra -Werror -fvisibility=hidden -fPIC -shared \
            -DG2_SUSTAINED="$sustained" /host/Guest/venus-pacing.c -lwayland-client -Wl,-z,defs -o g2-pacing.so
        printf '%s\n' '{"file_format_version":"1.2.0","layer":{"name":"VK_LAYER_G2_pacing","type":"GLOBAL","library_path":"./g2-pacing.so","api_version":"1.4.0","implementation_version":"1","description":"Single-surface G2 FIFO timing experiment"}}' > g2-pacing.json
        sha256sum g2-pacing.so
    fi
    sha256sum wayland-test /usr/bin/vkcube
    exec timeout -k 2 30 stdbuf -oL ./wayland-test "$size" "$mode"
fi
if [[ "${1:-}" == metal-vz-graphics-present-bench-* || "${1:-}" == metal-vz-graphics-offscreen-bench-* ]]; then
    hd=0
    if [[ "$1" == *-hd ]]; then hd=1; fi
    shaders="/host/.build/$1"
    source=/host/Guest/venus-graphics.c
    extra=()
    if [[ "$1" == metal-vz-graphics-offscreen-bench-orbit-[0-9][0-9][0-9]-720 ]]; then
        source="$shaders/orbit.c"
        extra=(-DG2_ORBIT=1 -I/host/Guest)
    fi
    timeout 12 cc -std=c17 -DG2_BENCH=1 -DG2_FULL_HD="$hd" -O2 -Wall -Wextra -Werror "${extra[@]}" "$source" -lvulkan -o graphics
    sha256sum graphics "$shaders/vert.spv" "$shaders/frag.spv"
    mode=--present
    if [[ "$1" == metal-vz-graphics-present-bench-latency-* ]]; then mode=--latency; fi
    if [[ "$1" == metal-vz-graphics-offscreen-bench-* ]]; then
        mode=--offscreen
    else
        modprobe vmw_vsock_virtio_transport
    fi
    exec timeout 75 ./graphics "$shaders/vert.spv" "$shaders/frag.spv" "$mode"
fi
if [[ "${1:-}" == metal-vz-graphics-wsi-* ]]; then
    unset DISPLAY WAYLAND_DISPLAY
    timeout 12 cc -std=c17 -O1 -Wall -Wextra -Werror /host/Guest/venus-wsi-smoke.c -lvulkan -o wsi-smoke
    sha256sum wsi-smoke
    exec timeout 45 stdbuf -oL ./wsi-smoke
fi
for stage in vert frag; do
    timeout 10 glslangValidator --target-env vulkan1.1 -V "/host/Guest/venus-graphics.$stage" -o "$stage.spv"
done
timeout 12 cc -std=c17 -O1 -Wall -Wextra -Werror /host/Guest/venus-graphics.c -lvulkan -o graphics
sha256sum graphics vert.spv frag.spv
if [[ "${1:-}" == metal-vz-graphics-present-* ]]; then
    modprobe vmw_vsock_virtio_transport
    timeout 95 ./graphics vert.spv frag.spv --present
    exit
fi
timeout 20 ./graphics vert.spv frag.spv pixels.rgba
printf 'G2_GRAPHICS_SHA256 %s\n' "$(sha256sum pixels.rgba | cut -d ' ' -f 1)"
# Serial is the only export channel. Small, delimited lines allow independent Host readback.
base64 -w 72 pixels.rgba | sed 's/^/G2_GRAPHICS_DATA /'
printf 'G2_GRAPHICS_GUEST_PASS readback=32768 guest_go=false\n'
