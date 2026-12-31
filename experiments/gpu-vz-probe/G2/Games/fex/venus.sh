#!/bin/bash
# Only entered after the guest verified icd-inputs.sha256 on its read-only share.
set -euo pipefail
[[ $1 =~ ^metal-vz-graphics-fex-(thunk|mesa|coast|wine|veneer|solid)-[0-9]{3}$ ]]
route=${BASH_REMATCH[1]}
test "$(ls /sys/class/net)" = lo
test -c /dev/dri/renderD128
test "$(getconf PAGESIZE)" = 4096
work=$(mktemp -d /run/g2-x64.XXXXXXXX)
uid=61191
if [[ $route =~ ^(coast|wine|veneer|solid)$ ]]; then
    # Wine resolves its user through NSS. Use a named, unprivileged identity.
    test "$(id -u nobody)" = 65534
    test "$(id -g nobody)" = 65534
    uid=65534
fi
chown "$uid:$uid" /dev/dri/renderD128 "$work"
cd "$work"
printf 'G2_FEX_VK route=%s kernel=%s\n' "$route" "$(uname -r)"
exec timeout -k 2 50 setpriv --reuid "$uid" --regid "$uid" --clear-groups --no-new-privs \
    env -i PATH=/usr/bin:/bin LC_ALL=C HOME="$work" /bin/bash -eu -o pipefail -s "$route" <<'GUEST'
umask 077
ulimit -c 0
assets=/host/.build/play
if [[ $1 =~ ^(coast|wine|veneer|solid)$ ]]; then
    test "$UID" = 65534
    for package in fex-prep/fex-play fex-pe-prep/fex-pe fex-pe-prep/fex-pe-dxvk wineboot-delta/fex-pe-wineboot; do
        tar --no-same-owner -xzf "$assets/$package.tar.gz"
    done
    scene="$assets/fex-pe-prep/coast.exe"
    if [[ $1 == wine ]]; then
        tar --no-same-owner -xzf "$assets/wined3d-prep/fex-pe-wined3d.tar.gz"
    elif [[ $1 == solid ]]; then
        scene="$assets/coast-solid-dxvk/x64/coast-solid.exe"
    fi
    /bin/bash /host/Games/fex/pe/run.sh --scene "$scene" "$1"
    printf 'G2_FEX_DONE route=%s uid=%s\n' "$1" "$UID"
    exit
fi
test "$UID" = 61191
tar --no-same-owner -xzf "$assets/fex-prep/fex-play.tar.gz"
if [[ $1 == mesa ]]; then
    tar --no-same-owner -xzf "$assets/mesa-refresh/fex-vk-mesa-26.2.8.tar.gz"
    ./fex-vk-mesa-26.2.8/run.sh
else
    tar --no-same-owner -xzf "$assets/fex-vk-prep/fex-vk-caps.tar.gz"
    ./fex-vk/run.sh
fi
printf 'G2_FEX_DONE route=%s uid=%s\n' "$1" "$UID"
GUEST
