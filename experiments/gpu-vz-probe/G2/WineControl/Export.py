"""Compile pinned Coast shaders for an independent DXMT replay, without Direct3D or a window."""
import argparse
from contextlib import chdir
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from Build import OUT, require, sha
from Run import VINTNER, private, wine
from Scene import PATCHED

EXPORT = "e632e09779116223d8bc64753f4f94ee01884fd8f20a5b94e39f41c1866978f7"
SOURCE = "ebd2a4d3e51d6d09a03e212f9ae0e77bb7544b71b72ba9b3326f8e96ba15a3b7"


def bytecode(line, stage):
    require(re.fullmatch(stage + r" [a-f0-9]{64,131072}", line), "invalid exporter output")
    code = bytes.fromhex(line[3:])
    total, parts = struct.unpack_from("<II", code, 24)
    require(code[:4] == b"DXBC" and total == len(code) and 1 <= parts <= 16
            and 32 + parts * 4 <= total, "invalid DXBC container")
    kinds = []
    for offset in struct.unpack_from("<" + "I" * parts, code, 32):
        require(32 + parts * 4 <= offset <= total - 8 and offset % 4 == 0, "invalid chunk offset")
        tag, length = struct.unpack_from("<4sI", code, offset)
        require(length <= total - offset - 8, "truncated chunk")
        if tag in (b"SHDR", b"SHEX"):
            require(length >= 8, "empty instructions")
            kinds.append(struct.unpack_from("<I", code, offset + 8)[0])
    require(kinds == [0x10040 if stage == "vs" else 0x40], "wrong DXBC stage/model")
    return code


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    source = parser.parse_args().exe.resolve(strict=True)
    os.umask(0o077)
    require(OUT.resolve() == OUT and OUT.stat().st_dev != Path("/").stat().st_dev, "external volume required")
    os.chdir(OUT)
    for directory in (OUT, OUT / "home", OUT / "tmp", OUT / "cache"):
        private(directory)
    sha(source, EXPORT)
    sha(source.parents[1] / "scene.hlsl", SOURCE)
    private(VINTNER)
    for path, digest in PATCHED.items():
        require((VINTNER / path).resolve().is_relative_to(VINTNER), "unexpected Vintner link")
        sha(VINTNER / path, digest)
    compiler = VINTNER / "wine/lib/wine/x86_64-windows/d3dcompiler_47.dll"
    require(compiler.resolve().is_relative_to(VINTNER), "unexpected compiler link")
    compiler_digest = sha(compiler)
    name = "dxbc-" + str(time.time_ns())
    with (OUT / ".scene.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        with tempfile.TemporaryDirectory(dir=OUT) as staging, chdir(staging):
            app = Path(staging) / "compiler.exe"
            shutil.copyfile(source, app)
            sha(app, EXPORT)
            raw = wine(app.name, "--export", name, shaders=(), windowed=True, renderer="vintner")
    vs, ps = raw.splitlines()
    result = dict(exporter=EXPORT, hlsl=SOURCE, compiler=compiler_digest, stdout=sha(OUT / (name + ".log")),
                  flags="enable-strictness,optimization-level3", endpoint="D3DCompile only")
    pair = {"vs": bytecode(vs, "vs"), "ps": bytecode(ps, "ps")}
    dest = OUT / name
    dest.mkdir(mode=0o700)
    for stage, data in pair.items():
        with (dest / (stage + ".cso")).open("xb") as output:
            output.write(data)
        result[stage] = dict(bytes=len(data), sha256=hashlib.sha256(data).hexdigest())
    with (dest / "receipt.json").open("x") as output:
        json.dump(result, output, indent=2)
    print(dest)


if __name__ == "__main__":
    main()
