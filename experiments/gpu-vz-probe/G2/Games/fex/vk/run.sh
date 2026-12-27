#!/bin/bash
set -euo pipefail
umask 077
ulimit -c 0
export LC_ALL=C PATH=/usr/bin:/bin
here=$(cd -P -- "$(dirname -- "$0")" && pwd -P)
base=$(cd -P -- "${1:-$here/../fex-play}" && pwd -P)
icd=/usr/share/vulkan/icd.d/virtio_icd.json
node=/dev/dri/renderD128
die() { printf 'CW_FEX_VK_FAIL %s\n' "$*" >&2; exit 1; }
[[ $(uname -sm) == "Linux aarch64" && $EUID != 0 ]] || die 'expected ordinary user on aarch64 Linux'
[[ $(getconf PAGESIZE) == 4096 ]] || die 'expected 4 KiB pages'
(cd "$here" && sha256sum -c --quiet SHA256SUMS) || die 'probe hashes'
(cd "$base" && sha256sum -c --quiet SHA256SUMS) || die 'FEX base hashes'
[[ -x "$here/probe-x86_64" && -x "$base/bin/FEX" ]] || die 'use an executable filesystem'
[[ -c $node && -r $node && -w $node ]] || die "no read/write access: $node"
[[ -r $icd && -r /usr/lib/libvulkan.so.1 && -r /usr/lib/libvulkan_virtio.so ]] || die "Arch loader/ICD"
printf 'CW_VK_ICD %s\n' "$icd"
sha256sum "$icd" /usr/lib/libvulkan.so.1 /usr/lib/libvulkan_virtio.so
state=$(mktemp -d /tmp/cwvk.XXXXXXXXXX)
server= child=
cleanup() {
    for id in "$child" "$server"; do
        if [[ -n $id ]]; then
            kill -TERM "$id" 2>/dev/null || :
            wait "$id" 2>/dev/null || :
        fi
    done
    rm -r -- "$state"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP
mkdir "$state"/{home,data,config,cache,run}
# Prefer Arch's own C++ runtime for the native ICD. x86 ELF uses DT_RPATH.
runtime=(env -i "PATH=$base/bin:/usr/bin:/bin" LC_ALL=C "HOME=$state/home"
    "XDG_RUNTIME_DIR=$state/run" "TMPDIR=$state/run"
    "XDG_CACHE_HOME=$state/cache" "XDG_DATA_HOME=$state/data" "XDG_CONFIG_HOME=$state/config"
    "FEX_APP_DATA_LOCATION=$state/data/" "FEX_APP_CACHE_LOCATION=$state/cache/"
    "FEX_APP_CONFIG_LOCATION=$state/config/" "FEX_SERVERSOCKETPATH=$state/run/fex.sock"
    "FEX_ROOTFS=$base/rootfs" "FEX_THUNKGUESTLIBS=$base/thunks" "FEX_THUNKHOSTLIBS=$here/host"
    "LD_LIBRARY_PATH=/usr/lib:$base/arm64" FEX_DISABLETELEMETRY=1 FEX_SILENTLOG=0
    "VK_DRIVER_FILES=$icd" 'VK_LOADER_LAYERS_DISABLE=~implicit~' MESA_SHADER_CACHE_DISABLE=true)
"${runtime[@]}" "$base/bin/FEXServer" --foreground >"$state/server.log" 2>&1 &
server=$!
for ((i=0; i<250; ++i)); do
    [[ ! -S $state/run/fex.sock ]] && kill -0 "$server" 2>/dev/null || break
    sleep 0.02
done
if [[ ! -S $state/run/fex.sock ]] || ! kill -0 "$server" 2>/dev/null; then
    tail -n 20 "$state/server.log" >&2
    die 'private FEXServer not ready'
fi
mkfifo "$state/ack"
exec 3<>"$state/ack"
"${runtime[@]}" "$base/bin/FEX" "$here/probe-x86_64" <&3 3>&- >"$state/probe.log" 2>&1 &
child=$!
for ((i=0; i<900; ++i)); do
    grep -q '^CW_VK_READBACK ' "$state/probe.log" && break
    kill -0 "$child" 2>/dev/null || break
    sleep 0.05
done
if ! grep -Fxq 'CW_VK_READBACK submit=1 fence=1 words=4096 guard=32 fnv=9187d5c5' "$state/probe.log"; then
    tail -n 20 "$state/server.log" >&2
    tail -n 32 "$state/probe.log" >&2
    die 'missing verified readback or timeout'
fi
grep '^CW_VK_' "$state/probe.log"
# Snapshot while the instance, device and mapped allocation are still alive.
cp -- "/proc/$child/maps" "$state/maps"
awk '/libvulkan|libvulkan_virtio|probe-x86_64|\/bin\/FEX$/ && !seen[$NF]++ {print "CW_VK_MAP " substr($0,index($0,"/"))}' "$state/maps"
mapped() {
    local file
    file=$(readlink -e -- "$1") || die "cannot resolve $1"
    grep -Fq -- " $file" "$state/maps" || die "missing live mapping: $file"
}
mapped "$base/bin/FEX"
mapped "$here/probe-x86_64"
mapped "$here/x64/libvulkan.so.1"
mapped "$here/host/libvulkan-host.so"
mapped /usr/lib/libvulkan.so.1
mapped /usr/lib/libvulkan_virtio.so
found=0
for file in /proc/"$child"/fd/*; do
    if [[ "$file" -ef "$node" ]]; then
        printf 'CW_VK_FD %s -> %s\n' "$file" "$node"
        found=1
        break
    fi
done
(( found )) || die 'renderD128 fd not held'
printf 'Y\n' >&3
exec 3>&-
status=0
wait "$child" || status=$?
child=
if (( status != 0 )) || ! grep -Fxq CW_VK_DESTROYED "$state/probe.log"; then
    tail -n 16 "$state/probe.log" >&2
    die "teardown status=$status"
fi
printf 'CW_FEX_VK_PASS mode=thunk driver=22 queue_submit=1 fence=1 bytes=16384 fnv=9187d5c5\n'
