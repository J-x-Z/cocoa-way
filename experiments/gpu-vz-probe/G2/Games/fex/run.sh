#!/bin/bash
set -euo pipefail
umask 077
export LC_ALL=C PATH=/usr/bin:/bin
base=$(cd -P -- "$(dirname -- "$0")" && pwd -P)
die() { printf 'CW_FEX_ERROR %s\n' "$*" >&2; exit 1; }
[[ $(uname -sm) == 'Linux aarch64' ]] || die 'expected Linux aarch64'
(( EUID != 0 )) || die 'run as an ordinary user'
[[ $(getconf PAGESIZE) == 4096 ]] || die 'expected a 4096-byte page'
(cd "$base" && sha256sum -c --quiet SHA256SUMS) || die 'payload hash mismatch'
ld=/lib/ld-linux-aarch64.so.1
[[ -x "$ld" ]] || die "missing $ld"
for exe in FEX FEXServer; do
    [[ -x "$base/bin/$exe" ]] || die "cannot execute $exe (mode or noexec mount)"
    env -i LC_ALL=C "$ld" --library-path "$base/arm64" --list "$base/bin/$exe" >/dev/null ||
        die "AArch64 dependencies: $exe"
done
printf 'CW_FEX_HOST kernel=%s libc=%s page=4096\n' "$(uname -r)" "$(getconf GNU_LIBC_VERSION)"

if (( $# == 0 )); then
    set -- "$base/smoke-x86_64" cw-guest-42
else
    [[ $1 == -- && $# -ge 2 ]] || die 'usage: run.sh [-- ./your-x86_64-elf [args...]]'
    shift
    exe=$(realpath -e -- "$1")
    shift
    [[ -f "$exe" && -x "$exe" ]] || die 'expected an executable x86_64 ELF'
    set -- "$exe" "$@"
fi

state=$(mktemp -d /tmp/cwfex.XXXXXXXXXX)
server=
cleanup() {
    if [[ -n "$server" ]]; then
        kill -TERM "$server" 2>/dev/null || :
        wait "$server" 2>/dev/null || :
    fi
    rm -r -- "$state"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP
mkdir "$state"/{home,cache,config,data,run}
runtime=(env -i "PATH=$base/bin:/usr/bin:/bin" LC_ALL=C "HOME=$state/home"
    "XDG_RUNTIME_DIR=$state/run" "TMPDIR=$state/run"
    "XDG_CACHE_HOME=$state/cache" "XDG_DATA_HOME=$state/data" "XDG_CONFIG_HOME=$state/config"
    "FEX_APP_DATA_LOCATION=$state/data/" "FEX_APP_CACHE_LOCATION=$state/cache/"
    "FEX_APP_CONFIG_LOCATION=$state/config/" "FEX_SERVERSOCKETPATH=$state/run/fex.sock"
    "FEX_ROOTFS=$base/rootfs" "FEX_THUNKGUESTLIBS=$base/thunks"
    "LD_LIBRARY_PATH=$base/arm64" FEX_DISABLETELEMETRY=1 FEX_SILENTLOG=0)
"${runtime[@]}" "$base/bin/FEXServer" --foreground >"$state/server.log" 2>&1 &
server=$!
for ((i=0; i<250; ++i)); do
    if [[ -S "$state/run/fex.sock" ]] || ! kill -0 "$server" 2>/dev/null; then break; fi
    sleep 0.02
done
if [[ ! -S "$state/run/fex.sock" ]] || ! kill -0 "$server" 2>/dev/null; then
    tail -n 20 "$state/server.log" >&2
    die 'private FEXServer not ready'
fi
status=0
"${runtime[@]}" "$base/bin/FEX" "$@" || status=$?
if (( status )); then
    tail -n 20 "$state/server.log" >&2
    printf 'CW_FEX_EXIT status=%d\n' "$status" >&2
fi
exit "$status"
