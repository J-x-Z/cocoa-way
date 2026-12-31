#!/bin/bash
# A script file argument, or stdin with no argument, runs in the persistent guest.
set -euo pipefail
umask 077
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/.build/arch"
test "$#" -le 1
mkdir -p "$OUT/request" "$OUT/requests" "$ROOT/evidence/arch"
mkdir "$OUT/request.lock" || { printf 'Another owned command is active\n' >&2; exit 1; }
trap 'rmdir "$OUT/request.lock"' EXIT
if lsof -t "$OUT/root.ext4"; then
    printf 'Stop the owned Arch VM before changing its fixed request\n' >&2
    exit 1
fi
temporary="$OUT/request/command.tmp"
if [ "$#" = 1 ]; then
    test -f "$1"
    dd if="$1" of="$temporary" bs=1 count=16385 2>/dev/null
else
    dd of="$temporary" bs=1 count=16385 2>/dev/null
fi
bytes=$(stat -f %z "$temporary")
if [ "$bytes" -eq 0 ] || [ "$bytes" -gt 16384 ]; then
    printf 'Guest script must contain 1..16384 bytes\n' >&2
    exit 1
fi
stamp="$(date -u +%Y%m%dT%H%M%SZ)-$$"
cp "$temporary" "$OUT/requests/$stamp.sh"
mv "$temporary" "$OUT/request/command.sh"
log="$ROOT/evidence/arch/command-$stamp.log"
result=0
python3 "$ROOT/scripts/bounded.py" --profile arch --seconds 180 --log "$log" -- \
    bash "$ROOT/scripts/run-arch-phase.sh" distro command || result=$?
printf 'Local serial log: %s\n' "$log"
awk '/ARCH_COMMAND_BEGIN/{show=1} show{print} /ARCH_PHASE_RESULT phase=command/{show=0}' "$log"
if [ "$result" -ne 0 ]; then exit "$result"; fi
grep -q 'ARCH_PHASE_RESULT phase=command exit=0' "$log"
grep -q 'ARCH_COMMAND_PASS' "$log"
grep -q '"event":"arch_guest_stopped"' "$log"
if grep -Eq 'BUG:|Oops:|Kernel panic|"event":"arch_forced_stop"' "$log"; then exit 1; fi
printf 'ARCH_BOUNDED_COMMAND_ACCEPTED\n'
