#!/bin/sh
# Run explicitly with sh on the read-only COCOA_WAY disk. Never start the bridge.
set -eu
PATH=/usr/bin:/bin
umask 077

fail() {
    printf 'Cocoa-Way: %s\n' "$1" >&2
    exit 1
}

[ "$#" -eq 0 ] || fail 'Usage: sh ./install.sh'
[ "$(uname -s)" = Linux ] || fail 'Run this in Linux, not on the host.'
[ "$(id -u)" -gt 0 ] || fail 'Run as a regular Linux user, never root.'
case $0 in
    /*) script=$0 ;;
    *) script=$(pwd -P)/$0 ;;
esac
[ -f "$script" ] && [ ! -L "$script" ] || fail 'Run sh ./install.sh from the tools disk.'
bridge=cocoa-way-bridge
source_file=${script%/*}/$bridge
[ ! -L "$source_file" ] && [ -f "$source_file" ] && [ -s "$source_file" ] ||
    fail 'Missing or invalid cocoa-way-bridge next to install.sh.'

case ${HOME-} in
    /[!/]*) home=${HOME%/} ;;
    *) fail 'Expected an absolute user home directory.' ;;
esac
cd -P "$home" || fail 'Cannot open the home directory.'
[ "$(pwd -P)" = "$home" ] || fail 'Expected a real home directory without links.'
directory=$home
for part in .local bin; do
    directory=$directory/$part
    [ ! -L "$part" ] || fail 'Refusing a link in ~/.local/bin.'
    [ -d "$part" ] || mkdir "$part" 2>/dev/null || [ -d "$part" ] ||
        fail 'Cannot create ~/.local/bin.'
    cd -P "./$part" || fail 'Cannot open ~/.local/bin.'
    [ "$(pwd -P)" = "$directory" ] || fail 'The installation directory changed.'
done

matching_bridge() {
    [ ! -L "$bridge" ] && [ -f "$bridge" ] && [ -x "$bridge" ] &&
        cmp -s "$source_file" "$bridge"
}

if [ -L "$bridge" ] || [ -e "$bridge" ]; then
    matching_bridge || fail 'Refusing to replace ~/.local/bin/cocoa-way-bridge. Review it first.'
else
    tmp=$(mktemp .cocoa-way-bridge.XXXXXXXX) || fail 'Cannot stage the bridge in ~/.local/bin.'
    trap 'rm -f "$tmp"' 0
    trap 'exit 1' HUP INT TERM
    cat "$source_file" > "$tmp"
    cmp -s "$source_file" "$tmp" || fail 'Bridge copy did not match the tools disk.'
    chmod 700 "$tmp"
    [ -x "$tmp" ] || fail '~/.local/bin must allow execution.'
    # link creates exactly this name or fails, even if a directory appeared.
    link "$tmp" "$bridge" 2>/dev/null || matching_bridge ||
        fail 'Cannot install without replacing a file. Check ~/.local/bin and hard link support.'
fi

printf '%s\n' 'Ready: ~/.local/bin/cocoa-way-bridge' \
    'Replace /absolute/program with an installed Wayland app. Check access first:' \
    '  "$HOME/.local/bin/cocoa-way-bridge" check /absolute/program' \
    'To request a window, run:' \
    '  "$HOME/.local/bin/cocoa-way-bridge" app /absolute/program' \
    'On the Mac, choose Allow Once only for your own request.'
