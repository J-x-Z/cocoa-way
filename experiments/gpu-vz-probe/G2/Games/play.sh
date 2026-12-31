#!/bin/bash
# Offline test of a real game inside a disposable G2 guest. Never look up a
# Steam library, host files, user configuration or guest network credentials.
set -euo pipefail
[[ $1 =~ ^metal-vz-graphics-app-play-(rx-|one-|two-)?[0-9]{3}$ ]]
test "$VK_DRIVER_FILES" = /usr/share/vulkan/icd.d/virtio_icd.json
test "$(ls /sys/class/net)" = lo
test -c /dev/dri/renderD128
assets=/host/.build/play
work=$(mktemp -d /run/g2-game.XXXXXXXX)
install -m 0555 "/host/.build/$1/cocoa-way-bridge" "$work/bridge"
install -m 0555 "$assets/vkquake" "$work/vkquake"
install -m 0555 "$assets/lib/usr/lib/libSDL3.so.0.4.22" "$work/libSDL3.so.0"
install -m 0555 "$assets/lib/usr/lib/libxkbcommon.so.0.13.3" "$work/libxkbcommon.so.0"
mkdir "$work/id1"
install -m 0444 /host/Games/cwprobe.cfg "$work/id1/"
install -m 0444 "$assets/id1/pak0.pak" "$assets/id1/pak1.pak" "$work/id1"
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
test "$lanes" = 4
chown 61191:61191 /dev/dri/renderD128 "$work" "$work/id1"
cd "$work"
exec timeout -k 2 60 setpriv --reuid 61191 --regid 61191 --clear-groups --no-new-privs \
    env -i PATH=/usr/bin:/bin LC_ALL=C HOME="$work" XDG_RUNTIME_DIR="$work" XDG_SESSION_TYPE=wayland \
    LD_LIBRARY_PATH="$work" VK_DRIVER_FILES="$VK_DRIVER_FILES" VN_DEBUG=init \
    SDL_VIDEO_DRIVER=wayland SDL_VIDEO_WAYLAND_ALLOW_LIBDECOR=0 SDL_AUDIO_DRIVER=dummy \
    /bin/bash -eu -o pipefail -c '
        test "$UID" = 61191
        ./bridge check "$PWD/vkquake"
        ulimit -c 0
        printf "G2_GAME_BEGIN uid=%s driver=%s\n" "$UID" "$VK_DRIVER_FILES"
        trap "tail -n 48 $PWD/id1/qconsole.log 2>/dev/null || true" ERR
        TIMEFORMAT="G2_GAME_TIME elapsed=%3R user=%3U system=%3S"
        time ./bridge app --window-state --paired-motion "$PWD/vkquake" \
            -basedir "$PWD" -window -width 640 -height 360 -novideo -noaddons -condebug -noextmusic -nosound -nojoy \
            +exec cwprobe.cfg
        printf "G2_GAME_EXIT clean\n"
    '
