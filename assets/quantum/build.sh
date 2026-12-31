#!/bin/sh
# Regenerate with sh assets/quantum/build.sh (native AetherLang 0.4.1, kit 99e3a83c).
set -eu
cd "$(dirname "$0")"
kit=$(aether04 --bin)
mkdir -p ../../target/tmp
tmp=$(mktemp -d "$PWD/../../target/tmp/light.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
export LC_ALL=C TMPDIR="$tmp" CLANG_MODULE_CACHE_PATH="$tmp/modules"
for backend in llvm c; do
    "$kit/aethc-core" build light.aeth --backend "$backend" -O2 -o "$tmp/$backend"
    "$tmp/$backend" > "$tmp/$backend.csv"
done
cmp "$tmp/llvm.csv" "$tmp/c.csv"
cmp -s "$tmp/llvm.csv" light.csv || mv "$tmp/llvm.csv" light.csv
