#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
export PYTHONPYCACHEPREFIX="$ROOT/.build/arch/pycache"
bash -n Arch/guest-run.sh scripts/build-arch.sh scripts/run-arch-phase.sh \
    scripts/run-arch-command.sh scripts/extract-arch-results.sh scripts/extract-arch-kernel.sh
python3 -m py_compile scripts/check-arch.py scripts/fetch-arch-plan.py scripts/bounded.py
printf 'ARCH_SOURCE_SYNTAX_PASS\n'
dd if=/dev/zero of=.build/arch/oversized-command bs=16385 count=1 2>/dev/null
if bash scripts/run-arch-command.sh .build/arch/oversized-command; then
    printf 'Oversized command was not rejected\n' >&2
    exit 1
fi
test ! -d .build/arch/request.lock
printf 'ARCH_COMMAND_SIZE_REJECTION_PASS\n'
python3 scripts/check-arch.py
