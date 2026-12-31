#!/bin/sh
# Read-only inventory. Do not invoke the sample, ldd, binfmt interpreters or game tools.
set -eu
export LC_ALL=C PATH=/usr/bin:/bin

root=
home=${HOME:-/nonexistent}
case $home in /*) ;; *) home=/nonexistent ;; esac
if [ "${1:-}" = --root ]; then
    # Offline test tree; never search the invoking user's Steam installation.
    case ${2:-} in /*) root=$2 ;; *) exit 2 ;; esac
    home=$root/home/test
    shift 2
    printf 'guest_arch=offline\n'
else
    printf 'guest_arch=%s\n' "$(uname -m)"
fi
if [ "$#" -gt 1 ]; then
    printf 'usage: sh linux-compat-probe.sh [--root /fixture] [ELF]\n' >&2
    exit 2
fi

# Only inspect the fixed ELF header, not program headers or library references.
elf_arch() {
    if [ ! -f "$1" ] || [ ! -r "$1" ]; then
        printf 'unreadable\n'
        return
    fi
    header=$(od -An -v -tx1 -N64 < "$1" | tr -d '[:space:]')
    case "$header" in
        7f454c46020101??????????????????0[23]003e0001000000*)
            [ "${#header}" -eq 128 ] && { printf 'x86_64\n'; return; } ;;
        7f454c46010101??????????????????0[23]00030001000000*)
            [ "${#header}" -ge 104 ] && { printf 'i386\n'; return; } ;;
    esac
    printf 'other-or-invalid\n'
}

if [ "$#" = 1 ]; then
    printf 'elf_header=%s\n' "$(elf_arch "$1")"
else
    printf 'elf_header=not-supplied\n'
fi

binfmt=$root/proc/sys/fs/binfmt_misc
status=not-found
if [ -f "$binfmt/status" ]; then
    case $(head -c 32 < "$binfmt/status") in
        enabled) status=enabled ;;
        disabled) status=disabled ;;
        *) status=unknown ;;
    esac
fi
printf 'binfmt_misc=%s\n' "$status"

# Don't expand arbitrary-sized directory globs or split a filename into paths.
entries() {
    [ -d "$1" ] || return 0
    find "$1/." -mindepth 1 -maxdepth 1 -print0 2>/dev/null |
        head -c 32768 | tr '\n\000' '?\n' | head -n 64
}

# Names are administrator-defined. Look for an x86_64 ELF rule, not just its name.
handler_path() {
    awk '
        $1 == "offset" { offset = $2 }
        $1 == "magic" { magic = tolower($2) }
        $1 == "mask" { mask = tolower($2) }
        /^interpreter \// { path = substr($0, 13) }
        END {
            if (offset == "0" && substr(magic, 1, 12) == "7f454c460201" &&
                substr(magic, 33, 8) ~ /^0[23]003e00$/ &&
                (mask == "" || (substr(mask, 1, 10) == "ffffffffff" &&
                                substr(mask, 37, 4) == "ffff"))) print path
        }'
}

entries "$binfmt" | {
    handler=not-found
    interpreter=not-found
    kind=unknown
    while IFS= read -r entry; do
        case ${entry##*/} in status|register) continue ;; esac
        [ -f "$entry" ] && [ -r "$entry" ] || continue
        rule=$(head -c 4096 < "$entry") || continue
        path=$(printf '%s\n' "$rule" | handler_path)
        [ -n "$path" ] || continue
        case "$rule" in
            enabled*) handler=enabled ;;
            disabled*) handler=disabled ;;
            *) continue ;;
        esac
        case ${path##*/} in
            rosetta) kind=rosetta ;;
            *qemu-x86_64*) kind=qemu-x86_64 ;;
            *) kind=other ;;
        esac
        if [ ! -f "$root$path" ]; then
            interpreter=not-found
        elif [ -x "$root$path" ]; then
            interpreter=executable
        else
            interpreter=not-executable
        fi
        [ "$handler" = enabled ] && break
    done
    printf 'binfmt_x86_64=%s\ninterpreter=%s\ninterpreter_file=%s\n' "$handler" "$kind" "$interpreter"
}

library() {
    key=$1 arch=$2 name=$3
    shift 3
    for dir do
        file=$root/$dir/$name
        if [ -f "$file" ] && [ "$(elf_arch "$file")" = "$arch" ]; then
            printf '%s=present\n' "$key"
            return
        fi
    done
    printf '%s=not-found\n' "$key"
}
library loader_x86_64 x86_64 ld-linux-x86-64.so.2 lib64 usr/lib64 lib/x86_64-linux-gnu usr/lib/x86_64-linux-gnu lib usr/lib
library loader_i386 i386 ld-linux.so.2 lib lib32 usr/lib32 lib/i386-linux-gnu usr/lib/i386-linux-gnu
library libc_i386 i386 libc.so.6 lib32 usr/lib32 lib/i386-linux-gnu usr/lib/i386-linux-gnu lib usr/lib
library vulkan_i386 i386 libvulkan.so.1 lib32 usr/lib32 lib/i386-linux-gnu usr/lib/i386-linux-gnu lib usr/lib

present() {
    key=$1
    shift
    for file do
        if [ -f "$file" ]; then
            printf '%s=present\n' "$key"
            return
        fi
    done
    printf '%s=not-found\n' "$key"
}
present wine "$root"/usr/bin/wine "$root"/usr/bin/wine64 "$root"/usr/local/bin/wine "$root"/opt/wine-stable/bin/wine
present dxvk "$root"/usr/share/dxvk/x64/d3d11.dll "$root"/usr/lib/dxvk/d3d11.dll \
    "$root"/usr/lib64/dxvk/d3d11.dll "$root"/usr/lib/x86_64-linux-gnu/dxvk/d3d11.dll
proton_installed() {
    [ -f "$root/usr/bin/proton" ] && return 0
    while IFS= read -r dir; do
        [ -f "$dir/proton" ] && return 0
    done
    return 1
}
if {
    entries "$root/usr/share/steam/compatibilitytools.d"
    entries "$home/.local/share/Steam/compatibilitytools.d"
    entries "$home/.local/share/Steam/steamapps/common"
    entries "$home/.steam/root/steamapps/common"
} | proton_installed; then
    printf 'proton=present\n'
else
    printf 'proton=not-found\n'
fi
printf 'execution=not-tested\n'
