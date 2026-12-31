"""One diskless signed VM, real VirtIO streams and a synthetic workload; no display."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kernel", type=Path, help="boot the known Arch arm64 test kernel")
    opts = parser.parse_args()
    os.umask(0o077)
    if TARGET.resolve() != TARGET or TARGET.stat().st_dev == Path("/").stat().st_dev:
        parser.error("expected external target directory")
    run = Path(tempfile.mkdtemp(prefix="lanes-", dir=TARGET))
    print(run, flush=True)
    binaries = {}
    for side in ("host", "guest"):
        flags = ["rustup","run","nightly","rustc","--edition=2024","-Dwarnings","-O"]
        if side == "guest":
            flags += ["--target=aarch64-unknown-linux-musl","-Clinker=rust-lld","-Ctarget-feature=+crt-static"]
        env = dict(os.environ, TMPDIR=str(run))
        lib = run / f"libcore_{side}.rlib"
        subprocess.run([*flags,"--crate-name=cocoa_way_core","--crate-type=rlib",
                        ROOT/"graphics/core/src/lib.rs","-o",lib],check=True,env=env)
        subprocess.run([*flags,ROOT/"tests/surface/lanes.rs","--extern",f"cocoa_way_core={lib}",
                        "-o",run/side],check=True,env=env)
        binaries[side] = hashlib.sha256((run / side).read_bytes()).hexdigest()
        lib.unlink()
    if not opts.kernel:
        return
    proc = subprocess.run([sys.executable,"-B",ROOT/"tests/surface/vm/run.py","--kernel",
                           opts.kernel,"--host",run/"host","--guest",run/"guest"],
                          cwd=ROOT,env=env,stdout=subprocess.PIPE, text=True)
    (run/"stdout.log").write_text(proc.stdout)
    print(proc.stdout)
    proc.check_returncode()
    rows = {}
    for line in proc.stdout.splitlines():
        if line.startswith("CW_LANE "):
            row = dict(field.split("=",1) for field in line.split()[1:])
            name = row.pop("case")
            if name in rows:
                raise ValueError("duplicate case")
            rows[name] = {k:int(v) for k,v in row.items()}
    if (set(rows) != {"idle","stalled","full","dirty"} or any(r["events"] != 200 for r in rows.values())
            or rows["stalled"]["guest_credit_max_ns"] + rows["stalled"]["guest_write_max_ns"] < 450_000_000
            or rows["stalled"]["during_resource"] < 50):
        raise ValueError("missing workload or input did not progress during graphics backpressure")
    result = dict(schema="cw.virtio.lanes.v1",binaries=binaries, cases=rows,
                  timing="host monotonic input/ack RTT, guest write duration measured independently",
                  workload="200 Hz synthetic input, 1280x720 XRGB, VM console ports; not screen latency",
                  not_measured=["GPU","power","wakeups","presentation","one-way latency"])
    (run/"result.json").write_text(json.dumps(result,indent=2)+"\n")


if __name__ == "__main__":
    main()
