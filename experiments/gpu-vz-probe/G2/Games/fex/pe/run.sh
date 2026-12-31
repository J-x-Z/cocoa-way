#!/bin/bash
set -euo pipefail
umask 077
ulimit -c 0
export LC_ALL=C PATH=/usr/bin:/bin
fail() { printf 'CW_PE_FAIL %s\n' "$*" >&2; exit 1; }
here=$PWD/fex-pe
scene=
if [[ ${1:-} == --scene ]]; then
    (( $# == 3 )) && [[ $3 =~ ^(coast|wine|veneer|solid)$ ]] || fail 'usage: run.sh --scene <pe> coast|wine|veneer|solid'
    scene=$(realpath -e -- "$2")
    route=$3
    shift 3
fi
base=$(cd -P -- "${1:-$here/../fex-play}" && pwd -P)
[[ $(uname -sm) == "Linux aarch64" && $EUID != 0 ]] || fail 'ordinary user on Linux aarch64 required'
[[ $(getconf PAGESIZE) == 4096 ]] || fail '4K pages required'
checkdir() { (cd "$1" && sha256sum -c --quiet SHA256SUMS) || fail "hashes: $1"; }
checkdir "$here"
checkdir "$base"
[[ -x "$base/bin/FEX" && -x "$here/wine/bin/wineserver" ]] || fail 'permissions/noexec'
state=$(mktemp -d /tmp/cwpe.XXXXXXXXXX)
fpid= wpid=
cleanup() {
    for p in "$wpid" "$fpid"; do
        [[ -n $p ]] || continue
        if kill -TERM "$p" 2>/dev/null; then
            for ((t=0;t<40;++t)); do
                kill -0 "$p" 2>/dev/null || break
                sleep 0.05
            done
            kill -KILL "$p" 2>/dev/null || :
        fi
        wait "$p" 2>/dev/null || :
    done
    rm -r -- "$state"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP
mkdir "$state"/{home,data,config,cache,run,prefix,app}
mkdir -p "$state/root/lib64" "$state/root/lib/x86_64-linux-gnu"
xlib="$state/root/lib/x86_64-linux-gnu"
cp "$base/rootfs/lib64/ld-linux-x86-64.so.2" "$state/root/lib64/"
cp "$base/rootfs/lib/x86_64-linux-gnu/"{libm.so.6,libc.so.6} "$here/x64/"* "$xlib/"
cd "$state/app"
nonce="cw-$$-$RANDOM-$RANDOM"
wine="$here/wine"
overrides='mscoree,mshtml,winemenubuilder.exe,winedbg.exe,winex11.drv,winewayland.drv='
extra=()
if [[ -n $scene ]]; then
    addon="$here/../fex-pe-dxvk"
    checkdir "$addon"
    source /host/Games/fex/pe/scene.sh
    scene_setup
fi
loader="$wine/lib/wine/x86_64-unix/wine"
ws="$wine/bin/wineserver"
[[ -x "$loader" ]] || fail "wine loader mode"
runtime=(env -i "PATH=$wine/bin:$base/bin:/usr/bin:/bin" LC_ALL=C "HOME=$state/home"
    "USER=$(id -un)" "LOGNAME=$(id -un)" TZ=UTC
    "XDG_RUNTIME_DIR=$state/run" "TMPDIR=$state/run" "XDG_DATA_HOME=$state/data"
    "XDG_CACHE_HOME=$state/cache" "XDG_CONFIG_HOME=$state/config"
    "FEX_APP_DATA_LOCATION=$state/data/" "FEX_APP_CACHE_LOCATION=$state/cache/"
    "FEX_APP_CONFIG_LOCATION=$state/config/" "FEX_SERVERSOCKETPATH=$state/run/fex.sock"
    "FEX_ROOTFS=$state/root" "FEX_THUNKGUESTLIBS=$base/thunks"
    "LD_LIBRARY_PATH=/lib/x86_64-linux-gnu:$wine/lib/wine/x86_64-unix:/usr/lib:$base/arm64"
    FEX_DISABLETELEMETRY=1 FEX_SILENTLOG=0 WINEARCH=win64
    "WINEPREFIX=$state/prefix" "WINESERVER=$ws" "WINELOADER=$loader" "WINEDLLPATH=$wine/lib/wine"
    "WINEDLLOVERRIDES=$overrides" "CW_PE_NONCE=$nonce" "FONTCONFIG_FILE=$state/fonts.conf"
    "WINEDEBUG=-all,err+all,warn+vulkan" "${extra[@]}")
printf '<fontconfig><dir>%s</dir><cachedir>%s</cachedir></fontconfig>\n' "$wine/share/wine/fonts" "$state/cache" >"$state/fonts.conf"
diagnose() {
    for file in "$state"/{server,ws,version,pe}.log; do
        if [[ -s $file ]]; then
            printf '%s:\n' "${file##*/}" >&2
            tail -n 20 "$file" >&2
        fi
    done
    fail "$*"
}
"${runtime[@]}" "$base/bin/FEXServer" --foreground </dev/null >"$state/server.log" 2>&1 &
fpid=$!
for ((i=0; i<250; ++i)); do
    [[ ! -S $state/run/fex.sock ]] && kill -0 "$fpid" 2>/dev/null || break
    sleep 0.02
done
[[ -S $state/run/fex.sock ]] && kill -0 "$fpid" 2>/dev/null || diagnose 'FEXServer socket'
printf 'CW_PE_HOST %s %s %s\n' "$(uname -m)" "$(uname -r)" "$(getconf GNU_LIBC_VERSION)"
timeout -k 3 20 "${runtime[@]}" "$base/bin/FEX" "$loader" --version </dev/null >"$state/version.log" 2>&1 ||
    diagnose "loader status=$?"
grep -E '^wine-11\.0([[:space:]]|$)' "$state/version.log" || diagnose 'not Wine 11.0'
"${runtime[@]}" "$base/bin/FEX" "$ws" -f -p60 </dev/null >"$state/ws.log" 2>&1 &
wpid=$!
for ((i=0;i<200;++i)); do
    if grep -Fq "$ws" "/proc/$wpid/maps" 2>/dev/null; then break; fi
    kill -0 "$wpid" 2>/dev/null || diagnose 'wineserver startup'
    sleep 0.025
done
kill -0 "$wpid" 2>/dev/null || diagnose 'wineserver exited'
awk '/\/wineserver$|\/bin\/FEX$/ && !seen[$NF]++ {print "CW_PE_MAP", $NF}' "/proc/$wpid/maps" || :
printf 'CW_PE_LAUNCH loader=%s\n' "$loader"
if [[ -n $scene ]]; then
    scene_run
    exit
fi
timeout -k 2 15 "${runtime[@]}" WINELOADERNOEXEC=1 "$base/bin/FEX" "$loader" "$here/cw-pe.exe" \
    </dev/null >"$state/pe.log" 2>&1 || diagnose "console status=$?"
grep -E "^CW_PE_INFO nonce=$nonce wine=11\.0 windows=[0-9]+\.[0-9]+\.[0-9]+ nt=2 arch=9 native=9 wow64=0 page=4096 cpus=[1-9][0-9]* granularity=[0-9]+ pid=[1-9][0-9]* windir=" "$state/pe.log" ||
    diagnose 'missing fresh Windows PE result'
printf 'CW_PE_PASS wine=11.0 machine=AMD64 nonce=%s\n' "$nonce"
