#!/bin/bash
# Private Linux Wine 11 prefix only. No Wine process may run to seed or inspect it.
cold_readback() {
    [[ -f $1 && ! -L $1 && -O $1 && $(wc -c <"$1") -le 4194304 ]] || return 1
    LC_ALL=C awk '
        NR==1 && $0!="WINE REGISTRY Version 2" {bad=1}
        /^#arch=/ {if ($0!="#arch=win64") bad=1; arch++}
        /^\[/ {
            key=tolower($0); sub(/\] .*/, "]", key)
            if (key=="[software\\\\wine\\\\appdefaults\\\\game.exe]") sections++
        }
        tolower($0) ~ /^"version"=/ {
            if (key=="[software\\\\wine]") bad=1
            if (key=="[software\\\\wine\\\\appdefaults\\\\game.exe]") {
                values++
                if ($0!="\"Version\"=\"win10\"") bad=1
            }
        }
        END {exit !(!bad && arch==1 && sections==1 && values==1)}' "$1"
}
