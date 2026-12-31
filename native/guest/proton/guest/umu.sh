#!/bin/bash
set -euo pipefail
umask 077
ulimit -c 0
export PATH=/usr/bin:/bin LC_ALL=C
fail() { printf 'CW_APP_FAIL %s\n' "$*" >&2; exit 1; }
arch=aarch64 app=game.exe
ns=metal-vz-graphics-app-fte-ready-a1
prepare() {
    kit="$PWD/kit"
    unix="$kit/files/lib/wine/$arch-unix"
    win="$kit/files/lib/wine/$arch-windows"
    loader="$unix/wine"
    case $arch in
        aarch64)
            ws="$kit/files/bin-arm64/wineserver"
            pfx="$kit/files/share/default_pfx_arm64"
            ;;
        x86_64)
            ws="$kit/files/bin/wineserver"
            pfx="$kit/files/share/default_pfx"
            ;;
    esac
    mkdir home data cache run config compat client
    mkdir -p "$pfx/dosdevices" "$pfx/drive_c/users/steamuser" "$pfx/drive_c/windows/temp"
    ln -s "$pfx" compat/pfx
    ln -s ../drive_c "$pfx/dosdevices/c:"
    ln -s / "$pfx/dosdevices/z:"
    local dll dir="$pfx/drive_c/windows/system32"
    mkdir -p "$dir/drivers" "$pfx/drive_c/windows/inf"
    for dll in winebus winehid winexinput hidclass hidparse; do
        ln -s "$win/$dll.sys" "$dir/drivers/$dll.sys"
    done
    for dll in winebus winehid winexinput input; do
        cp "addon/drive_c/windows/inf/$dll.inf" "$pfx/drive_c/windows/inf/"
    done
    for dll in "$win"/*; do
        [[ -e $dir/${dll##*/} ]] || ln -s "$dll" "$dir/"
    done
    printf '<fontconfig><dir>%s</dir><cachedir>%s</cachedir></fontconfig>\n' \
        "$kit/files/share/wine/fonts" "$PWD/cache" >fonts.conf
    prefix_cmd=()
    cd "$kit/app"
}

stop_servers() {
    local pid t
    for pid in "${runner:-}" "${wpid:-}" "${fpid:-}"; do
        [[ -n $pid ]] || continue
        if kill -TERM "$pid" 2>/dev/null; then
            for ((t=0;t<25;++t)); do
                kill -0 "$pid" 2>/dev/null || break
                sleep 0.04
            done
            kill -KILL "$pid" 2>/dev/null || :
        fi
        wait "$pid" 2>/dev/null || :
    done
}

diagnose() { fail "$*"; }

start_servers() {
    local i
    if [[ $arch == x86_64 ]]; then
        "${runtime[@]}" "$base/bin/FEXServer" --foreground </dev/null >/dev/null 2>&1 &
        fpid=$!
        for ((i=0;i<200;++i)); do
            [[ ! -S $state/run/fex.sock ]] && kill -0 "$fpid" 2>/dev/null || break
            sleep 0.025
        done
        [[ -S $state/run/fex.sock ]] && kill -0 "$fpid" 2>/dev/null || diagnose FEXServer
    fi
    timeout -k 2 12 "${runtime[@]}" "${prefix_cmd[@]}" "$loader" --version \
        </dev/null >"$state/version.log" 2>&1 || diagnose 'Wine loader'
    grep -E '^wine-11\.' "$state/version.log" || diagnose 'Wine version mismatch'
    "${runtime[@]}" "${prefix_cmd[@]}" "$ws" -f -p60 </dev/null >/dev/null 2>&1 &
    wpid=$!
    for ((i=0;i<200;++i)); do
        if grep -Fq "$ws" "/proc/$wpid/maps" 2>/dev/null; then
            printf 'CW_PROTON_SERVER %s pid=%s\n' "$ws" "$wpid"
            return
        fi
        kill -0 "$wpid" 2>/dev/null || break
        sleep 0.025
    done
    diagnose 'wineserver not observed'
}

trial_prepare() {
    for rel in aarch64-unix/winewayland.so aarch64-windows/winewayland.drv aarch64-windows/winealsa.drv aarch64-unix/winealsa.so aarch64-windows/audioses.dll aarch64-unix/winebus.so aarch64-windows/winehid.sys aarch64-windows/winexinput.sys aarch64-windows/xinput1_1.dll aarch64-windows/xinput1_2.dll aarch64-windows/xinput1_3.dll aarch64-windows/xinput1_4.dll aarch64-windows/xinput9_1_0.dll; do
        [[ ! -e kit/files/lib/wine/$rel && ! -L kit/files/lib/wine/$rel ]] || fail 'mixed Wine distribution'
        if [[ $rel == aarch64-unix/winewayland.so ]]; then
            install -m 0444 /host/Ready/winewayland.so "kit/files/lib/wine/$rel"
        else
            cp "addon/$rel" "kit/files/lib/wine/$rel"
        fi
    done
    # The ARM64 driver lives in the add-on. Ready/winewayland.drv is i386-only.
    sha256sum --quiet --strict -c - <<'CW_WSI_PIN' || fail 'Wine Wayland ABI'
b4cff7a4cbf4ef9c175873bc2ea51b3afbf1c9668b4dab9eaaaf0e9e10b9ee84  kit/files/lib/wine/aarch64-unix/winewayland.so
b64368c4b22eee5fe6f22a33d8032794bb7d46cc3604f76811bec12d49d200ad  kit/files/lib/wine/aarch64-windows/winewayland.drv
CW_WSI_PIN
    prepare
    env -i PATH=/usr/bin:/bin LC_ALL=C HOME="$state/home" \
        "LD_LIBRARY_PATH=$unix:$state/addon/usr/lib:$kit/arm-libs:/usr/lib" \
        "$kit/python/bin/python3.12" -I -B -S /host/Ready/payload.py stage
}

attest_app() {
    [[ $PWD == "$kit/app" ]] || fail "app directory"
    modules=(game.exe d3d11.dll dxgi.dll)
    for file in [Ss][Dd][Ll][23].[Dd][Ll][Ll]; do
        if [[ -f $file ]]; then modules+=("$file"); fi
    done
    module_sums=$(sha256sum -- "${modules[@]}") || fail "module inventory"
    [[ -O $pfx/user.reg && ! -L $pfx/user.reg && -z ${wpid:-} ]] || fail 'private prefix'
    local stamp
    stamp=$(date +%s)
    printf '\n%s %s\n#time=%x\n%s\n\n' '[Software\\Wine\\AppDefaults\\game.exe]' "$stamp" \
        "$(((stamp + 11644473600) * 10000000))" '"Version"="win10"' >>"$pfx/user.reg"

    # The private prefix and add-on belong only to this one-shot session.
    # No include of /usr/share/alsa, sound cards, servers or default fallbacks.
    [[ ! -e "$state/cwqa.conf" && ! -L "$state/cwqa.conf" ]] || fail 'audio isolation'
    for node in /dev/snd/pcm*; do
        [[ ! -r $node && ! -w $node ]] || fail 'unexpected PCM access'
    done
    (set -C; printf 'pcm_type.cwqa { lib "%s" }\npcm.default { type cwqa }\n' \
        "$state/addon/usr/lib/libasound_module_pcm_cwqa.so" >"$state/cwqa.conf")
    if grep -Fiq '[Software\\Wine\\Drivers]' "$pfx/user.reg"; then fail 'preexisting audio preference'; fi
    printf '\n%s %s\n#time=%x\n%s\n\n' '[Software\\Wine\\Drivers]' "$stamp" \
        "$(((stamp + 11644473600) * 10000000))" '"Audio"="alsa"' >>"$pfx/user.reg"
    cold_readback "$pfx/user.reg" || fail 'expected only app-specific Win10 seed'
    printf 'CW_APP_PREFIX exe=game.exe version=win10 scope=AppDefaults method=user.reg seed=before-servers readback=1 reg_clients=0\n'
}


display_ports() {
    local file label node
    local -A seen=()
    lanes=()
    for file in /sys/class/virtio-ports/vport*/name; do
        [[ -f $file ]] || continue
        label=$(<"$file")
        [[ $label =~ ^org\.cocoaway\.surface\.(control|input|graphics|cursor)\.v1$ ]] || continue
        [[ ! -v seen[$label] ]] || fail "duplicate port: $label"
        seen[$label]=1
        node=${file%/name}
        node=${node##*/}
        [[ $node =~ ^vport[0-9]+p[0-9]+$ && -c /dev/$node && ! -L /dev/$node ]] || fail "invalid port: $label"
        lanes+=("/dev/$node")
    done
    (( ${#lanes[@]} == 4 )) || fail 'expected control/input/graphics/cursor'
}

outer() {
    [[ $# == 1 && $1 == "$ns" && $EUID == 0 && $(uname -sm) == 'Linux aarch64' &&
       $(getconf PAGESIZE) == 4096 && $(ls /sys/class/net) == lo &&
       $(id -u nobody) == 65534 && $(id -g nobody) == 65534 &&
       ${VK_DRIVER_FILES:-} == /usr/share/vulkan/icd.d/virtio_icd.json && -c /dev/dri/renderD128 &&
       ,$(findmnt -rn -o OPTIONS -T /host), == *,ro,* && " $(</proc/cmdline) " == *" arm64.nosme "* &&
       " $(</proc/cmdline) " == *" g2.namespace=$ns "* ]] || fail 'guest contract'
    [[ $(</sys/devices/system/cpu/online) == 0-3 && $(df -Pk /tmp | awk 'END {print $4}') -ge 655360 &&
       ,$(findmnt -rn -o OPTIONS -T /tmp), != *,noexec,* ]] || fail 'guest capacity'
    awk 'NR==1 {exit !($1=="MemTotal:" && $2>3670016 && $2<=4194304 && $3=="kB")}' /proc/meminfo || fail 'RAM'
    cd /host
    [[ $(systemctl show --value -p TimeoutStartUSec g0-run.service) == infinity ]] ||
        fail 'expected window-owned service'
    printf 'CW_WINDOW_LIFETIME mode=application\n'
    local -a lanes=()
    display_ports

pcm_node=
for pcm_name in /sys/class/virtio-ports/vport*/name; do
    [[ -f $pcm_name && $(<"$pcm_name") == "org.cocoaway.pcm.v4" ]] || continue
    pcm_id=${pcm_name%/name}
    pcm_id=${pcm_id##*/}
    [[ -z $pcm_node && $pcm_id =~ ^vport(0|[1-9][0-9]{0,3})p(0|[1-9][0-9]{0,3})$ ]] || fail 'duplicate or invalid PCM lane'
    pcm_node=/dev/$pcm_id
done
[[ -n $pcm_node && -c $pcm_node && ! -L $pcm_node && $(realpath -e -- "$pcm_node") == "$pcm_node" ]] || fail 'PCM lane'

for display_node in "${lanes[@]}"; do
    [[ ! $pcm_node -ef $display_node ]] || fail 'display lane alias'
done
chown 0:65534 "$pcm_node"
chmod 0020 "$pcm_node"
    node_id=$(stat -c '%u:%g:%a:%t:%T:%i' /dev/dri/renderD128)
    scratch=$(mktemp -d /tmp/g2-proton.XXXXXXXX)
    socketdir=$(mktemp -d /run/g2-efte.XXXXXXXX)
    trap 'if [[ -n ${pad_pid:-} ]]; then
        if jobs -pr | grep -qx "$pad_pid"; then kill "$pad_pid" 2>/dev/null || :; fi
        wait "$pad_pid" 2>/dev/null || :
    fi
    if [[ -n ${pad_dir:-} ]]; then rm -f -- "$pad_dir/cw-pad"; rmdir -- "$pad_dir"; fi
    rm -rf --one-file-system -- "$scratch" "$socketdir"' EXIT
    install -m 0555 ".build/$ns/cocoa-way-bridge" "$scratch/bridge"
    [[ -f /host/Payload/files.cwa && ! -L /host/Payload/files.cwa ]] || fail 'application source'
    pad_pid=
    pad_dir=
    for f in /sys/class/virtio-ports/vport*/name; do
        [[ -f $f && $(<"$f") == org.cocoaway.pad.v1 ]] || continue
        port=${f%/name}
        port=${port##*/}
        [[ -z $pad_pid && $port =~ ^vport[0-9]+p[0-9]+$ &&
           -c /dev/$port && ! -L /dev/$port && $(stat -c %u /dev/$port) == 0 ]] || fail 'gamepad port'
        if modprobe uinput && [[ -c /dev/uinput && ! -L /dev/uinput ]]; then
            chmod 0600 "/dev/$port" /dev/uinput
            pad_dir=$(mktemp -d /tmp/g2-input.XXXXXXXX)
            install -m 0500 /host/Ready/cw-pad "$pad_dir/cw-pad"
            "$pad_dir/cw-pad" <"/dev/$port" &
            pad_pid=$!
        fi
    done
    chmod 0600 "${lanes[@]}"
    chown 65534:65534 "${lanes[@]}" "$scratch" "$socketdir"
    if [[ " $(</proc/cmdline) " == *" cw.saves=v1 "* ]]; then
        [[ -b /dev/vdb && ! -L /dev/vdb && $(</sys/class/block/vdb/serial) == cw-saves-v1 &&
           $(</sys/class/block/vdb/size) == 16384 && $(</sys/class/block/vdb/ro) == 0 ]] ||
            fail 'local save transfer'
        exec 6<>/dev/vdb
    fi
    timeout -k 3 0 setpriv --reuid 65534 --regid 65534 --clear-groups --no-new-privs \
        env -i PATH=/usr/bin:/bin LC_ALL=C HOME="$scratch" TMPDIR="$scratch" \
        XDG_RUNTIME_DIR="$socketdir" XDG_SESSION_TYPE=wayland \
        /bin/bash /host/Ready/umu.sh --private \
        3<Ready/cw-proton-aarch64.tar.zst 4<Ready/wayland-umu.tar.zst 5<Ready/wayland-umu.sha256
    [[ $(stat -c '%u:%g:%a:%t:%T:%i' /dev/dri/renderD128) == "$node_id" ]] || fail 'render ownership'
}

# CW352: prepare only the transient UMU Temp, preserve all existing checks.
cw_profile() {
    env -i PATH=/usr/bin:/bin LC_ALL=C HOME="$state/home" \
        "LD_LIBRARY_PATH=$unix:$state/addon/usr/lib:$kit/arm-libs:/usr/lib" \
        "$kit/python/bin/python3.12" -I -B -S - "$state" "$1" <<'CW352_PROFILE_READER'
"""Guest-side: only the private UMU profile. No environment or registry writes."""
import os
import re
import stat
import sys


def require(ok,why):
    if not ok:
        raise ValueError(why)


def owned(p,directory=True):
    st=os.lstat(p)
    require(os.path.realpath(p)==p and st.st_uid==65534 and
            (stat.S_ISDIR(st.st_mode) if directory else stat.S_ISREG(st.st_mode) and st.st_nlink==1),
            "expected private path")


def read(p):
    owned(p,False)
    with open(p,"rb") as f:
        data=f.read(16*1024*1024+1)
    require(len(data)<=16*1024*1024,"private registry size limit")
    return data


def defaults(raw):
    lines=raw.lower().splitlines()
    for name in [b"tmp",b"temp"]:
        require(lines.count(b'"'+name+br'"="c:\\users\\steamuser\\appdata\\local\\temp"')==1,
                "wrong Win32 Temp or TMP")


def monitor(raw):
    # Device Parameters seen by the monitor class, not an arbitrary matching value.
    raw=re.sub(rb"\\\r?\n[ \t]*",b"",raw.lower())
    path=b""
    seen=[]
    for line in raw.splitlines():
        if line.startswith(b"["):
            path=line[1:].partition(b"]")[0].replace(b"\\\\",b"/")
        if line.startswith(b'"edid"='):
            require(re.fullmatch(rb'system/(?:currentcontrolset|controlset001)/enum/display/cwv0160/'
                                 rb'0000&0000/device parameters',path),"unexpected display device")
            m=re.fullmatch(rb'"edid"=hex:((?:[a-f0-9]{2},){127}[a-f0-9]{2})',line.replace(b" ",b""))
            require(m,"wrong EDID type or size")
            seen.append(bytes.fromhex(m[1].replace(b",",b"").decode()))
        if line.startswith(b'"bad_edid"') and b"/display/cwv0160/" in path:
            raise ValueError("BAD_EDID on virtual monitor")
    require(len(seen)==1 and not sum(seen[0])%256,"no unique saved monitor")
    return seen[0]


def main(root,operation):
    require(os.getuid()==os.geteuid()==65534 and not os.getgroups()
            and re.fullmatch(r"/tmp/g2-proton\.[A-Za-z0-9]{8}(?:/window)?",root)
            and os.environ["HOME"]==root+"/home","private prefix only")
    pfx=root+"/kit/files/share/default_pfx_arm64"
    user=pfx+"/drive_c/users/steamuser"
    for p in (root,pfx,user):
        owned(p)
    require(os.path.realpath(root+"/compat/pfx")==pfx,"incorrect active prefix")
    if operation=="install":
        defaults(read(pfx+"/user.reg"))
        path=user
        made=0
        for part in ("AppData","Local","Temp"):
            path+="/"+part
            if not os.path.lexists(path):
                os.mkdir(path,0o700)
                made+=1
            owned(path)
        require(os.access(path,os.R_OK|os.W_OK|os.X_OK) and not os.listdir(path),"nonempty profile Temp")
        print(f"CW352_PROFILE made={made} uid=65534 empty=1 defaults=2 inode={os.stat(path).st_ino}")
    else:
        require(operation=="readback","unexpected action")
        path=user+"/AppData/Local/Temp"
        owned(path)
        require(not any(re.fullmatch(r"MEM[0-9a-f]{1,8}\.tmp",n,re.I) for n in os.listdir(path)),
                "leaked MEM stream")
        out=monitor(read(pfx+"/system.reg"))
        print(f"CW352_REG id=CWV0160 matches=1 inode={os.stat(path).st_ino} edid={out.hex()}")


if __name__=="__main__":
    main(*sys.argv[1:])
CW352_PROFILE_READER
}

# After the private server is reaped. No user directories or inherited paths.
witness_log() {
    local file="$state/window.log" bytes sum identity sum2
    [[ -z $wpid && $kit == "$state/kit" ]] && link_context "$kit/app" || return 1
    link_file "$file" 4194304 && [[ -s $file ]] || return 1
    identity=$(stat -c '%d:%i:%s:%y:%z' -- "$file") || return 1
    local proof original
    original=$(sha256sum <"$file") || return 1
    proof=$(env -i PATH=/usr/bin:/bin LC_ALL=C HOME="$state/home" \
        "LD_LIBRARY_PATH=$unix:$state/addon/usr/lib:$kit/arm-libs:/usr/lib" \
        "$kit/python/bin/python3.12" -I -B -S - "$file" <<'CW_APP_PROOF'
import io, os, re, sys

fd = os.open(sys.argv[1], os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
with os.fdopen(fd, "rb") as f:
    raw = f.read(4194305)
if not 0 < len(raw) <= 4194304:
    sys.exit(1)
wine = rb"[0-9a-fA-F]{4,8}:[0-9a-fA-F]{4,8}:trace:"
module = re.compile(wine + rb'loaddll:build_module Loaded L"[Zz]:\\\\tmp\\\\g2-proton\.[A-Za-z0-9]{8}'
                    rb'\\\\kit\\\\app\\\\(?:game\.exe|dxgi\.dll|d3d11\.dll|d3d12\.dll)" at [0-9a-f]{1,16}: native', re.I)
protocol = re.compile(wine + rb'waylanddrv:registry_handle_global interface='
                      rb'zwp_(?:pointer_constraints|relative_pointer_manager)_v1 version=1 id=[0-9]{1,10}')
driver = re.compile(rb'info: +(?:DXVK: 2\.6\.0|Virtio-GPU Venus \(Apple [A-Za-z0-9 -]{1,62}\):'
                    rb'|Driver : venus [0-9.]{1,32}|Presenter: Actual swapchain properties:) *')
swap = re.compile(rb' *(?:[0-9]+\.[0-9]+:)?(?:[0-9a-f]{4,8}:[0-9a-f]{4,8}:)?'
                  rb'info:vkd3d-proton:dxgi_vk_swap_chain_recreate_swapchain_in_present_task: '
                  rb'Got [1-9][0-9]* swapchain images\.')
seen = {}
for row in io.BytesIO(raw):
    if len(row) > 512 or not row.endswith(b"\n"):
        continue
    line = row[:-1].removesuffix(b"\r")
    if module.fullmatch(line) or protocol.fullmatch(line) or driver.fullmatch(line):
        seen.setdefault(line, line)
    elif swap.fullmatch(line):
        seen.setdefault(b"swap", line)
    elif re.fullmatch(rb"err: +DxgiFactory::CreateSwapChainForComposition: Not implemented", line):
        seen.setdefault(b"composition", b"CW_DXGI_COMPOSITION unsupported")
    elif re.fullmatch(rb"warn: +DxgiFactory::CreateSwapChainForComposition: Creating dummy swap chain", line):
        seen.setdefault(b"composition", b"CW_DXGI_COMPOSITION dummy")
    if len(seen) > 64:
        sys.exit(1)
if not seen:
    sys.exit(1)
sys.stdout.buffer.write(b"\n".join(seen.values()))
CW_APP_PROOF
    ) || return 1
    link_file "$file" 4194304 && [[ $(sha256sum <"$file") == "$original" ]] || return 1
    [[ $(stat -c '%d:%i:%s:%y:%z' -- "$file") == "$identity" ]] || return 1
    bytes=$((${#proof} + 1))
    sum=$(printf '%s\n' "$proof" | sha256sum) || return 1
    printf 'CW_WLOG_BEGIN %s %s gzip\n' "$bytes" "${sum%% *}"
    printf '%s\n' "$proof" | gzip -1 -n -c | base64 -w 384 |
        LC_ALL=C awk '{printf "CW_WLOG_DATA %d %s\n", NR, $0}' || return 1
    link_file "$file" 4194304 || return 1
    sum2=$(sha256sum <"$file") || return 1
    [[ $original == "$sum2" && $identity == "$(stat -c '%d:%i:%s:%y:%z' -- "$file")" ]] || return 1
    printf 'CW_WLOG_END %s\n' "${sum%% *}"
}

local_saves() {
    env -i PATH=/usr/bin:/bin LC_ALL=C HOME="$state/home" \
        "LD_LIBRARY_PATH=$unix:$state/addon/usr/lib:$kit/arm-libs:/usr/lib" \
        "$kit/python/bin/python3.12" -I -B -S /host/Ready/payload.py "$1" ||
        fail 'local save transfer'
}

inner() {
    [[ $EUID == 65534 && $HOME =~ ^/tmp/g2-proton\.[A-Za-z0-9]{8}$ && $TMPDIR == "$HOME" &&
       $XDG_RUNTIME_DIR =~ ^/run/g2-efte\.[A-Za-z0-9]{8}$ && -O $HOME && ! -L $HOME &&
       -O $XDG_RUNTIME_DIR && ! -L $XDG_RUNTIME_DIR && $(stat -c %a "$XDG_RUNTIME_DIR") == 700 &&
       ! -v DISPLAY && ! -v WAYLAND_DISPLAY && ! -v WAYLAND_SOCKET && ! -v CW_PRIMARY_FD &&
       -r /dev/dri/renderD128 && -w /dev/dri/renderD128 ]] || fail 'private context'
    for n in /dev/dri/card*; do [[ ! -r $n && ! -w $n ]] || fail 'primary access'; done
    state=$HOME
    cd "$state"
    if [[ $1 == --stage ]]; then
        stage_inputs
        return
    fi
    timeout -k 3 108 /bin/bash /host/Ready/umu.sh --stage 6>&-
    exec 3<&- 4<&- 5<&-
    source /host/Ready/cold.sh
    source /host/Ready/env.sh
    prefix_cmd=()
    cd "$kit/app"
    if [[ " $(</proc/cmdline) " == *" cw.saves=v1 "* ]]; then
        [[ ! -r /dev/vdb && ! -w /dev/vdb ]] || fail 'local save transfer'
        local_saves restore
        # The bridge, game and Wine servers inherit no save descriptor.
        # A nonzero exit stops the shell before capture.
        (run_app) 6>&-
        local_saves capture
    else
        run_app
    fi
}

stage_inputs() {
    [[ ! -e kit && ! -L kit ]] || fail 'preexisting kit'
    mkdir addon
    local args=(--zstd --no-same-owner --no-same-permissions --keep-old-files)
    tar "${args[@]}" -xf - <&3
    tar "${args[@]}" -C addon -xf - <&4
    (cd addon && sha256sum --strict --quiet -c - <&5)
    exec 3<&- 4<&- 5<&-
    (cd kit && sha256sum --strict --quiet -c SHA256SUMS)
    [[ -d kit && ! -L kit && -O kit && -d kit/app && ! -L kit/app && -O kit/app &&
       $(stat -c %a -- kit/app) == 700 ]] || fail 'app directory'
    (shopt -s dotglob nullglob; set -- kit/app/*; (( $# == 0 ))) || fail 'nonempty app directory'
    source /host/Ready/cold.sh
    trial_prepare
}

run_app() {
    # The existing receipt binds prefix, begin and end to this same PID.
    attest_app
    [[ "$pfx/drive_c/windows/system32/winewayland.drv" -ef "$win/winewayland.drv" ]] || fail 'driver link'
    "$state/bridge" check /bin/bash >/dev/null
    trap stop_servers EXIT
    trap 'exit 143' TERM HUP
    trap 'exit 130' INT
    cw_profile install || fail 'private Temp'
    start_servers
    printf 'CW_APP_BEGIN route=umu11 profile=interactive uid=65534 net=lo ports=4 app=game.exe\n'
    br=0
    "$state/bridge" app --private-display --window-state --paired-motion /bin/bash \
        /host/Ready/primary.sh --prepared umu11 "$wpid" || br=$?
    if ((br != 0)); then
        printf 'CW_LINK_BRIDGE code=%d\n' "$br"
    fi
    stop_servers
    wpid=
    source /host/Ready/observe.sh
    if ! witness_log; then
        printf 'CW_WLOG_FAILED\n'
        if ((br == 0)); then br=87; fi
    fi
    if ! cw_profile readback; then
        printf 'CW352_REG failure=1\n'
        if ((br == 0)); then br=86; fi
    fi
    cold_readback "$pfx/user.reg" || fail 'version drift'
    for item in "${modules[@]}"; do
        link_file "$kit/app/$item" 536870912 || fail 'changed module'
    done
    (cd "$kit/app" && sha256sum --strict --quiet -c - <<<"$module_sums") || fail 'module drift'
    printf 'CW_APP_END status=%d\n' "$br"
    exit "$br"
}

if [[ $# == 1 && ( $1 == --private || $1 == --stage ) ]]; then inner "$1"; else outer "$@"; fi
