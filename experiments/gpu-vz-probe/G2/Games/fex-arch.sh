#!/bin/bash
# Disposable Arch ARM64 build guest. No network or system-wide binfmt.
set -euo pipefail
test "$UID" = 0
test "$(ls /sys/class/net)" = lo
test "$(uname -m)" = aarch64
cd /host
sha256sum --check <<'PIN'
7b8cd2695edc31126a40eaa71c7b9c3fd0b6885c0f78d86364cffec3d85b757d  fex-play.tar.gz
PIN
stage=$(mktemp -d /var/tmp/cw-fex.XXXXXXXX)
chown 61191:61191 "$stage"
cd "$stage"
exec setpriv --reuid 61191 --regid 61191 --clear-groups --no-new-privs \
    env -i PATH=/usr/bin:/bin LC_ALL=C HOME="$stage" /bin/bash -eu -o pipefail <<'GUEST'
trap 'cd / && rm -r -- "$HOME"' EXIT
ulimit -c 0
test "$UID" = 61191
cc -x c -o order - <<'C'
#include <stdio.h>
#include <errno.h>
#include <sys/prctl.h>
// Same fallback ABI as FEXCore/Utils/PrctlUtils.h. The running kernel,
// not the presence of userspace header symbols, decides availability.
#ifndef PR_GET_MEM_MODEL
#define PR_GET_MEM_MODEL 0x6d4d444c
#endif
#ifndef PR_SET_MEM_MODEL
#define PR_SET_MEM_MODEL 0x4d4d444c
#endif
#ifndef PR_SET_MEM_MODEL_TSO
#define PR_SET_MEM_MODEL_TSO 1
#endif
int main(void) {
    int old = prctl(PR_GET_MEM_MODEL, 0L, 0L, 0L, 0L);
    int query_errno = old < 0 ? errno : 0;
    int changed = prctl(PR_SET_MEM_MODEL, PR_SET_MEM_MODEL_TSO, 0L, 0L, 0L);
    int set_errno = changed < 0 ? errno : 0;
    int got = prctl(PR_GET_MEM_MODEL, 0L, 0L, 0L, 0L);
    printf("CW_ORDER query=%d get_errno=%d set=%d set_errno=%d after=%d tso=%d\n",
           old, query_errno, changed, set_errno, got, !changed && got == PR_SET_MEM_MODEL_TSO);
}
C
./order
tar --no-same-owner -xzf /host/fex-play.tar.gz
./fex-play/run.sh | tee result.log
grep -Fx 'CW_FEX_PASS arch=x86_64 glibc=2.43 page=4096 dynamic=1 sqrt=42' result.log >/dev/null
GUEST
