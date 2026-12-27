#!/bin/bash
# Inside a disposable offline ARM64 build copy. Only the executable is exported.
set -euo pipefail
test "$(uname -m)" = aarch64
test "$(ls /sys/class/net)" = lo
test "$UID" = 0
cd /host
sha256sum --check <<'SUM'
22d55b166189e258b68971101d090cc613d64d5daa20cc7bd56737e57527c64f  vq.tar.gz
81857afcdca51546a37bb7ba30ac864e94014a74cf1d5a08cc11825eab6229fd  sdl3-3.4.22-1-aarch64.pkg.tar.xz
SUM
dest=/var/tmp/cw-vkquake
install -d -m 700 -o 61191 -g 61191 "$dest"
cd "$dest"
exec setpriv --reuid 61191 --regid 61191 --clear-groups --no-new-privs \
    env -i HOME="$dest" PATH=/usr/bin:/bin LC_ALL=C /bin/bash -eu -o pipefail <<'BUILD'
if ! test -f Quake/Makefile; then
    tar --no-same-owner -xf /host/vq.tar.gz --strip-components=1
    tar --no-same-owner -xf /host/sdl3-3.4.22-1-aarch64.pkg.tar.xz usr/include usr/lib
fi
export LD_LIBRARY_PATH="$PWD/usr/lib"
readelf -d usr/lib/libSDL3.so.0 | grep NEEDED
ldd usr/lib/libSDL3.so.0
make -s -C Quake -j2 USE_CODEC_VORBIS=0 USE_CODEC_MP3=0 USE_SDL3=1 \
    CPUFLAGS=-Wno-error SDL_CFLAGS="-I$PWD/usr/include" SDL_LIBS="-L$PWD/usr/lib -lSDL3" \
    COMMON_LIBS="-lm -lpthread -lcurl -lvulkan" all
ldd Quake/vkquake
sha256sum Quake/vkquake
BUILD
