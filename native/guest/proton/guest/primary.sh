#!/bin/bash
# Private display child, no generic program/environment dispatch.
set -euo pipefail
umask 077
fail() { printf 'CW_APP_FAIL %s\n' "$*" >&2; exit 1; }
[[ $# == 3 && $1 == --prepared && $2 == umu11 && $3 =~ ^[1-9][0-9]+$ &&
   $EUID == 65534 && $HOME =~ ^/tmp/g2-proton\.[A-Za-z0-9]{8}$ &&
   $PWD == "$HOME/kit/app" && -O $HOME && ! -L $HOME &&
   $XDG_RUNTIME_DIR =~ ^/run/g2-efte\.[A-Za-z0-9]{8}$ &&
   $WAYLAND_DISPLAY == "$XDG_RUNTIME_DIR/wayland-coast" &&
   -S $WAYLAND_DISPLAY && -O $WAYLAND_DISPLAY && ! -L $WAYLAND_DISPLAY &&
   $CW_PRIMARY_FD =~ ^([3-9]|[1-9][0-9]{1,6})$ && -S /dev/fd/$CW_PRIMARY_FD &&
   ! -v DISPLAY && ! -v WAYLAND_SOCKET ]] || fail 'private window'
state=$HOME
wpid=$3
reg=$CW_PRIMARY_FD
unset CW_PRIMARY_FD
source /host/Ready/env.sh

pcm_node=
for pcm_name in /sys/class/virtio-ports/vport*/name; do
    [[ -f $pcm_name && $(<"$pcm_name") == "org.cocoaway.pcm.v4" ]] || continue
    pcm_id=${pcm_name%/name}
    pcm_id=${pcm_id##*/}
    [[ -z $pcm_node && $pcm_id =~ ^vport(0|[1-9][0-9]{0,3})p(0|[1-9][0-9]{0,3})$ ]] || fail 'duplicate or invalid PCM lane'
    pcm_node=/dev/$pcm_id
done
[[ -n $pcm_node && -c $pcm_node && ! -L $pcm_node && $(realpath -e -- "$pcm_node") == "$pcm_node" ]] || fail 'PCM lane'

[[ ! -r $pcm_node && -w $pcm_node && $(stat -c '%u:%g:%a' -- "$pcm_node") == 0:65534:20 ]] || fail 'PCM mode'
[[ /proc/$wpid/exe -ef $ws && ! /proc/$wpid/fd/$reg -ef /dev/fd/$reg ]] || fail 'server or inherited fd'
log="$state/window.log"
sdl2= sdl3=
for file in [Ss][Dd][Ll][23].[Dd][Ll][Ll]; do
    [[ -f $file ]] || continue
    case ${file,,} in
        sdl2.dll) sdl2=$PWD/$file ;;
        sdl3.dll) sdl3=$PWD/$file ;;
    esac
done
runner= reader=
finish() {
    if [[ -n $runner ]]; then
        kill -TERM "$runner" 2>/dev/null || :
        wait "$runner" 2>/dev/null || :
    fi
    if [[ -n $reader ]]; then
        kill -TERM "$reader" 2>/dev/null || :
        wait "$reader" 2>/dev/null || :
    fi
}
trap finish EXIT
trap 'exit 143' TERM HUP
trap 'exit 130' INT
coproc TRACE {
    exec {reg}>&-
    exec env -i PATH=/usr/bin:/bin LC_ALL=C HOME="$state/home" \
        "LD_LIBRARY_PATH=$unix:$state/addon/usr/lib:$kit/arm-libs:/usr/lib" \
        "$kit/python/bin/python3.12" -I -B -S - "$log" 6<&0 <<'CW_APP_CAPTURE'
import os, select, sys

events = select.poll()
events.register(6, select.POLLIN)
events.register(1, 0)  # POLLERR when the supervisor closes the read end
closing = False
left = 4194304
with open(sys.argv[1], "xb") as log:
    while True:
        if not closing and any(fd == 1 for fd, _ in events.poll()):
            closing = True
            os.set_blocking(6, False)
        if closing and not left:
            break
        try:
            chunk = os.read(6, 65536)
        except BlockingIOError:
            break
        if not chunk:
            break
        if left:
            left -= log.write(chunk[:left])
CW_APP_CAPTURE
}
reader=$TRACE_PID
exec {trace}>&"${TRACE[1]}" {stop}<&"${TRACE[0]}"
writer=${TRACE[1]}
control=${TRACE[0]}
exec {writer}>&- {control}<&-
launch_deadline=$((SECONDS + 78))
(
    exec {reg}>&- {trace}>&- {stop}<&-
    # Only the owned game, with bounded guest-local output.
    ulimit -f 8192
    exec timeout -k 2 0 "${runtime[@]}" "WAYLAND_DISPLAY=$WAYLAND_DISPLAY" "CW_FTE_PCM_PORT=$pcm_node" \
        "$kit/python/bin/python3.12" -I -B -S /host/Ready/payload.py dispatch
) </dev/null >/dev/null 2>&"$trace" &
runner=$!
read_child() {
    local child= rest=
    read -r child rest 2>/dev/null <"/proc/$1/task/$1/children" || :
    [[ $child =~ ^[1-9][0-9]+$ && -z $rest ]] || return 1
    candidate=$child
}
lineage() {
    read_child "$runner" && [[ /proc/$candidate/exe -ef $kit/python/bin/python3.12 ]] || return 1
    py=$candidate
    read_child "$py" || return 1
    [[ /proc/$candidate/exe -ef $loader || /proc/$candidate/exe -ef $kit/files/bin-arm64/wine ||
       /proc/$candidate/exe -ef $unix/wine-preloader ]] || return 1
    pid=$candidate
}
# The only registration writer is this supervisor; neither Python nor the PE inherits it.
registered=
for ((i=0;i<300;i++)); do
    kill -0 "$runner" 2>/dev/null || break
    if lineage; then
        [[ ! /proc/$pid/fd/$reg -ef /dev/fd/$reg ]] || fail 'fd leak'
        printf '%d\n' "$pid" >&"$reg"
        registered=$pid
        break
    fi
    sleep 0.009 {reg}>&-
done
exec {reg}>&-
[[ -n $registered ]] || fail 'no direct Wine child for registration'
printf 'CW_APP_REGISTER python=%d pid=%d\n' "$py" "$registered"
loader_vk=$(realpath /usr/lib/libvulkan.so.1)
venus=$(realpath /usr/lib/libvulkan_virtio.so)
wl=$(realpath /usr/lib/libwayland-client.so.0)
required=("$kit/app/"{game.exe,d3d11.dll,dxgi.dll}
          "$unix/"{ntdll,win32u,winevulkan,winewayland,libarm64ecfex}.so
          "$win/"{winewayland.drv,libarm64ecfex.dll}
          "$state/addon/usr/lib/"{libxkbcommon.so.0,libxkbregistry.so.0}
          "$loader_vk" "$venus" "$wl")
live=0
why=process
while kill -0 "$runner" 2>/dev/null; do
    if ((SECONDS >= launch_deadline)); then
        kill -TERM "$runner" 2>/dev/null || :
        break
    fi
    if lineage && [[ $pid == "$registered" ]]; then
        paths=$(awk -v s2="$sdl2" -v s3="$sdl3" -v win="$win" '
            $6 ~ /^\// {
                path = tolower($6)
                if (path ~ /sdl[23]\.dll/ && (NF != 6 || ($6 != s2 && $6 != s3))) {
                    print "unexpected-sdl.dll"; exit
                }
                if (path ~ /(wined3d|d3dcompiler_47)\.dll/ &&
                    (NF != 6 || ($6 != win "/wined3d.dll" && $6 != win "/d3dcompiler_47.dll"))) {
                    print "unexpected-wine-module"; exit
                }
                if (!seen[$6]++) print $6
            }' "/proc/$registered/maps" 2>/dev/null) || paths=
        case "${paths,,}" in
            *d3d12.dll*|*d3d12core.dll*) fail 'unexpected Direct3D runtime' ;;
            *unexpected-wine-module*) fail 'unexpected Wine module' ;;
            *cw12x.dll*|*winex11*|*libvulkan_lvp*|*/bin/fex*|*d3d10warp*|*unexpected-sdl.dll*|*wayland-client-host*|*libvulkan-host*) fail 'mixed route' ;;
        esac
        why=
        for item in "${required[@]}"; do
            if [[ $'\n'$paths$'\n' != *$'\n'"$item"$'\n'* ]]; then why=${item##*/}; break; fi
        done
        if [[ -z $why && $paths == *"$win/wined3d.dll"* ]]; then
            if [[ $'\n'$paths$'\n' != *$'\n'"$win/d3dcompiler_47.dll"$'\n'* ]]; then why=compiler; fi
        fi
        if [[ -z $why ]]; then
            why=renderD128
            for fd in /proc/"$pid"/fd/*; do
                if [[ $fd -ef /dev/dri/renderD128 ]]; then
                    live=1
                    printf 'CW_APP_LIVE pid=%d required=%d renderD128=1\n' "$pid" "${#required[@]}"
                    break 2
                fi
            done
        fi
    fi
    sleep 0.06
done
raw=0
wait "$runner" || raw=$?
runner=
printf 'CW_LINK_WAIT path=proton-timeout code=%d pid=%d live=%d\n' "$raw" "$registered" "$live"
source /host/Ready/observe.sh
printf 'CW_APP_EXIT code=%d live=%d\n' "$raw" "$live"
if ((!live)); then printf 'CW_APP_MISSING %s\n' "$why"; fi
[[ $raw == 0 && $live == 1 && -s $state/compat/proton-fex-config.json ]] || fail 'UMU result'
exec {stop}<&- {trace}>&-
wait "$reader" || fail 'log drain'
reader=
link_context "$kit/app" && link_file "$log" 4194304 || fail 'window files'
