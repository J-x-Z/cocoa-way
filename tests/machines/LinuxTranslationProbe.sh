#!/bin/sh
# Run from the repo root. Optionally pass the LinuxTranslationExit42 ELF as $1.
set -eu
probe=scripts/linux-compat-probe.sh
mkdir -p target/linux-compat-qa
tree=$(mktemp -d "$PWD/target/linux-compat-qa/probe.XXXXXXXX")
trap 'rm -rf "$tree"' EXIT

check() {
    if ! printf '%s\n' "$report" | grep -Fxq "$1"; then
        printf 'Expected %s in:\n%s\n' "$1" "$report" >&2
        exit 1
    fi
}

report=$(sh "$probe" --root "$tree")
check elf_header=not-supplied
check binfmt_misc=not-found
check loader_x86_64=not-found
check wine=not-found
check dxvk=not-found
check proton=not-found
check execution=not-tested

binfmt=$tree/proc/sys/fs/binfmt_misc
steam="$tree/home/test/.local/share/Steam/steamapps/common/Proton Test"
mkdir -p "$binfmt" "$tree/mnt" "$tree/lib64" "$tree/lib32" "$tree/usr/bin" \
    "$tree/usr/share/dxvk/x64" "$steam"
printf 'enabled\n' > "$binfmt/status"
rule() {
    printf '%s\n' "$1" 'interpreter /mnt/rosetta' 'flags: F' 'offset 0' \
        "magic 7f454c460201010000000000000000000200$2" \
        "mask ffffffffffffff00fffffffffffffffffeff${3:-ffff}" > "$binfmt/custom-name"
}
rule enabled 3e00

# Non-runnable header samples, not dependencies on a cross toolchain.
header() {
    printf '\177ELF%s\001\001' "$1"
    printf '\000%.0s' 1 2 3 4 5 6 7 8 9
    printf '\003\000%s\000\001\000\000\000' "$2"
    dd if=/dev/zero bs=40 count=1 2>/dev/null
}
header "$(printf '\002')" '>' > "$tree/lib64/ld-linux-x86-64.so.2"
header "$(printf '\001')" "$(printf '\003')" > "$tree/lib32/libc.so.6"
cp "$tree/lib32/libc.so.6" "$tree/lib32/ld-linux.so.2"
cp "$tree/lib64/ld-linux-x86-64.so.2" "$tree/lib32/libvulkan.so.1"

decoy="$tree/not a game; false"
printf '#!/bin/sh\n: > "%s/ran"\n' "$tree" > "$decoy"
chmod +x "$decoy"
cp "$decoy" "$tree/mnt/rosetta"
cp "$decoy" "$tree/usr/bin/wine"
cp "$decoy" "$steam/proton"
cp "$decoy" "$tree/usr/share/dxvk/x64/d3d11.dll"

report=$(sh "$probe" --root "$tree" "${1:-$tree/lib64/ld-linux-x86-64.so.2}")
check elf_header=x86_64
check binfmt_misc=enabled
check binfmt_x86_64=enabled
check interpreter=rosetta
check interpreter_file=executable
check loader_x86_64=present
check loader_i386=present
check libc_i386=present
check vulkan_i386=not-found
check wine=present
check dxvk=present
check proton=present
check execution=not-tested

rule disabled 3e00
chmod -x "$tree/mnt/rosetta"
report=$(sh "$probe" --root "$tree" "$decoy")
check elf_header=other-or-invalid
check binfmt_x86_64=disabled
check interpreter_file=not-executable
check execution=not-tested
[ ! -e "$tree/ran" ]

rule enabled b700
printf 'disabled\n' > "$binfmt/status"
report=$(sh "$probe" --root "$tree" "$tree/lib32/libc.so.6")
check elf_header=i386
check binfmt_misc=disabled
check binfmt_x86_64=not-found

rule enabled 3e00 0000
report=$(sh "$probe" --root "$tree")
check binfmt_x86_64=not-found
printf 'enabled\ninterpreter /mnt/rosetta\n%4096s\noffset 0\nmagic 7f454c4602010100000000000000000002003e00\n' \
    '' > "$binfmt/custom-name"
report=$(sh "$probe" --root "$tree")
check binfmt_x86_64=not-found

mkfifo "$tree/pipe"
report=$(sh "$probe" --root "$tree" "$tree/pipe")
check elf_header=unreadable
printf 'Linux compatibility probe: OK\n'
