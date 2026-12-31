#!/bin/sh
# Run explicitly with sh on the read-only COCOA_WAY disk. Never start the bridge.
set -eu
export PATH=/usr/bin:/bin
umask 077

fail() {
    printf 'Cocoa-Way: %s\n' "$1" >&2
    exit 1
}

usage='Usage: sh ./install.sh [--menu APP ...]'
if [ "$#" -eq 1 ] && [ "$1" = --help ]; then
    printf '%s\n' "$usage" \
        'Optional --menu: offer 1-8 installed ELF apps from the Linux menu without arguments or clipboard access.' \
        'Each APP can be a simple name in /usr/bin (no symlinks) or an absolute path.' \
        'Example if both are installed: sh ./install.sh --menu foot mousepad'
    exit 0
fi
if [ "$#" -gt 0 ]; then
    [ "$1" = --menu ] && [ "$#" -ge 2 ] && [ "$#" -le 9 ] || fail "$usage"
    shift
fi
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
# The desktop launcher calls offer directly, never a shell. It saves paths,
# not an approval, desktop Exec strings, arguments, or clipboard permissions.
if [ "$#" -gt 0 ]; then
    export LC_ALL=C
    [ "${XDG_DATA_HOME:-$home/.local/share}" = "$home/.local/share" ] ||
        fail 'The menu shortcut needs the default XDG data directory.'
    case $home in
        *[!A-Za-z0-9_./+\ -]*) fail 'Use the manual bridge for this home directory.' ;;
    esac
    apps=
    names=' '
    for path do
        name=${path##*/}
        case $name in
            ''|[!A-Za-z0-9]*|*[!A-Za-z0-9_.+-]*) fail 'Use simple executable names.' ;;
        esac
        [ "${#name}" -le 48 ] || fail 'Use executable names of at most 48 characters.'
        case $path in
            /*) ;;
            */*) fail 'Use a name in /usr/bin or an absolute path.' ;;
            *)
                # Short names select direct entries only, never a PATH lookup.
                path=/usr/bin/$name
                [ ! -L "$path" ] || fail 'For a symbolic link, specify an absolute path.'
                ;;
        esac
        case $path in
            *[!A-Za-z0-9_./+\ -]*) fail 'Unsupported shortcut path.' ;;
        esac
        [ -f "$path" ] && [ -x "$path" ] &&
            [ "$(od -An -tx1 -N4 "$path" | tr -d '[:space:]')" = 7f454c46 ] ||
            fail 'Choose installed Linux ELF executables, not scripts or .desktop files.'
        lower=$(printf '%s' "$name" | tr A-Z a-z)
        case $names in *" $lower "*) fail 'Use distinct executable names.' ;; esac
        names="$names$lower "
        apps="$apps \"$path\""
    done
fi

enter_home_path() {
    cd -P "$home" || fail 'Cannot open the home directory.'
    [ "$(pwd -P)" = "$home" ] || fail 'Expected a real home directory without links.'
    directory=$home
    for part do
        directory=$directory/$part
        [ ! -L "$part" ] || fail 'Refusing a link in the installation directory.'
        [ -d "$part" ] || mkdir "$part" 2>/dev/null || [ -d "$part" ] ||
            fail 'Cannot create the installation directory.'
        cd -P "./$part" || fail 'Cannot open the installation directory.'
        [ "$(pwd -P)" = "$directory" ] || fail 'The installation directory changed.'
    done
}

enter_home_path .local bin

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

if [ "$#" -gt 0 ]; then
    (
        enter_home_path .local share applications
        item=org.cocoaway.AppWindows.desktop
        temp=$(mktemp .cw-menu.XXXXXXXX) || fail 'Cannot stage the menu shortcut.'
        trap 'rm -f "$temp"' 0
        trap 'exit 1' HUP INT TERM
        printf '%s\n' '[Desktop Entry]' 'Type=Application' \
            'Name=Cocoa-Way App Windows' 'Name[zh_CN]=Cocoa-Way 应用窗口' \
            'Comment=Offer your selected Linux applications to the Mac once' \
            'Icon=preferences-desktop-display' 'Categories=Utility;' 'Terminal=false' \
            "Exec=\"$home/.local/bin/$bridge\" offer$apps" > "$temp"
        link "$temp" "$item" 2>/dev/null ||
            { [ ! -L "$item" ] && [ -f "$item" ] && cmp -s "$temp" "$item"; } ||
            fail 'Review ~/.local/share/applications/org.cocoaway.AppWindows.desktop before replacing it.'
    )
    printf '%s\n' 'Open Cocoa-Way App Windows in the Linux application menu, then pick one on your Mac.' \
        'No clipboard access. Remove ~/.local/share/applications/org.cocoaway.AppWindows.desktop to forget this list.'
    exit 0
fi

printf '%s\n' 'Ready: ~/.local/bin/cocoa-way-bridge' \
    'Replace /absolute/program with an installed Wayland app. Check access first:' \
    '  "$HOME/.local/bin/cocoa-way-bridge" check /absolute/program' \
    'To request a window, run:' \
    '  "$HOME/.local/bin/cocoa-way-bridge" app /absolute/program' \
    'On the Mac, choose Allow Once only for your own request.'
