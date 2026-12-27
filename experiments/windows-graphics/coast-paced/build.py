"""Generate, check and reproduce both paced Coast PEs offline. Never run a PE."""
from hashlib import sha256
import importlib.util
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
BASE = HERE.parent / "d3d11-scene"
TARGET = HERE.parents[2] / "target"
PINS = {
    "scene.c": "04cc32d24240ddc10a5ba3d5d8ef106696d20b96be13a0374d2f53af96556f60",
    "scene.hlsl": "ebd2a4d3e51d6d09a03e212f9ae0e77bb7544b71b72ba9b3326f8e96ba15a3b7",
    "build.py": "e4d5667020e824c7e735ce52c3cb766e4a18a8090a3cc5eabcda3c01239743e4",
}


def original(name):
    data = (BASE / name).read_bytes()
    if sha256(data).hexdigest() != PINS[name]:
        raise ValueError(f"review changed baseline before deriving: {name}")
    return data.decode("ascii")


def change(text, anchor, replacement, until=None):
    if text.count(anchor) != 1 or (until and text.count(until) != 1):
        raise ValueError(f"missing or ambiguous anchor: {anchor}")
    begin = text.index(anchor)
    end = text.index(until, begin) if until else begin + len(anchor)
    return text[:begin] + replacement + text[end:]


def source():
    c = original("scene.c")
    c = change(c, "frames = 600, sync_interval = 1, sample_every, offscreen;",
               "frames = 301, sync_interval = 0, sample_every = 60, offscreen;")
    c = change(c, "static enum { AUTO, HARDWARE, WARP } driver;",
               "static const enum { AUTO, HARDWARE, WARP } driver = HARDWARE;")
    c = change(c, '            if (!wcscmp(v, L"hardware"))',
               '            if (wcscmp(v, L"hardware")) return 0;\n', "        } else return 0;\n    }")
    c = change(c, "return !offscreen || (sample_every && !sync_interval);",
               "return frames == 301 && !sync_interval && sample_every == 60 && !offscreen;")
    c = change(c, '        out("usage:', r'''        out("usage: coast-paced --frames 301 --sync 0 --sample-every 60 "
            "--driver hardware --offscreen 0\n");
''', "        return 2;")

    c = change(c, "    window = CreateWindowExW", """    RECT work;
    if (!SystemParametersInfoW(SPI_GETWORKAREA, 0, &work, 0)) return 0;
    int dx = work.right - work.left - (r.right - r.left);
    int dy = work.bottom - work.top - (r.bottom - r.top);
    int x = work.left + (dx > 0 ? dx / 2 : 0);
    int y = work.top + (dy > 0 ? dy / 2 : 0);
    window = CreateWindowExW""")
    c = change(c, "CW_USEDEFAULT, CW_USEDEFAULT,", "x, y,")
    c = change(c, "static int run(void) {", '#include "pace.h"\n\nstatic int run(void) {')
    c = change(c, "if (!QueryPerformanceFrequency(&freq)) return 1;",
               "if (!QueryPerformanceFrequency(&freq) || freq.QuadPart < HZ ||\n"
               "        freq.QuadPart > INT64_MAX / 10000001) return 1;")
    c = change(c, "    LONGLONG start = now(), prev = start;", r'''    Pacer p = open_pacer();
    POINT origin = {0};
    int located = !!ClientToScreen(window, &origin);
    LONGLONG start = now(), prev = start;''')
    c = change(c, "        Row *r = &rows[count];",
               "        if (count) pace(&p, start, freq.QuadPart);\n        Row *r = &rows[count];")
    return change(c, "    if (window) ShowWindow(window, SW_HIDE);", r'''    if (p.timer) CloseHandle(p.timer);
    // Give the last marker one refresh interval outside the measured span.
    if (!result) Sleep(34);
    if (window) ShowWindow(window, SW_HIDE);
    paced_log("paced=1 hz=%d frames=%u timer=%s skipped_targets=%lld "
              "client_known=%d client_xy=%ld,%ld marker=v1:8,8,6,8,4 hold_ms=%d\n",
              HZ, frames, p.mode, (long long)p.skipped, located, origin.x, origin.y, result ? 0 : 34);''')


def shader(marker):
    hlsl = change(original("scene.hlsl"), "float4 ps_main(", marker + "\nfloat4 ps_main(")
    return change(hlsl, "    float2 uv = pos.xy * invSize;", """    float mark = coast_marker(pos.x, pos.y, phase);
    if (mark >= 0.0) return float4(mark, mark, mark, 1.0);
    float2 uv = pos.xy * invSize;""")


def build(coast, check):
    with tempfile.TemporaryDirectory(prefix="coast-paced-build-", dir=TARGET) as tmp:
        work = Path(tmp)
        coast.ROOT, coast.OUT = work, work / "stage"
        for name in ("marker.hlsl", "pace.h", "check.c"):
            (work / name).write_bytes((HERE / name).read_bytes())
        (work / "scene.c").write_text(source(), encoding="ascii")
        hlsl = shader((work / "marker.hlsl").read_text(encoding="ascii")).encode("ascii")
        (work / "scene.hlsl").write_bytes(hlsl)
        if check:
            env = dict(HOME=tmp, TMPDIR=tmp, PATH="/usr/bin:/bin", LC_ALL="C",
                       CLANG_MODULE_CACHE_PATH=tmp, XDG_CACHE_HOME=tmp)
            clang = coast.lab_paths.installed(coast.lab_paths.brew(), "opt/llvm/bin/clang", executable=True)
            sdk = coast.lab_paths.xcode()[1]
            subprocess.run([clang, "--no-default-config", "-std=c17", "-O2", "-fno-modules",
                            "-Wall", "-Wextra", "-Werror", "-isysroot",
                            sdk, "check.c", "-o", "check"],
                           env=env, cwd=work, check=True)
            subprocess.run([work / "check"], env=env, cwd=work, check=True)
            print("PASS 301 markers, corruption rejection and QPC deadline/skip arithmetic")

        coast.build(work)
        artifacts = {}
        for arch in coast.TARGETS:
            pe = (coast.OUT / f"d3d11-scene-{arch}.exe").read_bytes()
            for tag in (b"CreateWaitableTimerExW\0", b"SetWaitableTimer\0", b"WaitForSingleObject\0",
                        b"Sleep\0", b"software_adapter_rejected", b"paced=1 hz=", b"frame,frame_us,draw_us,"):
                if tag not in pe:
                    raise ValueError(f"{arch} missing {tag!r}")
            if b"CreateDXGIFactory1\0" in pe:
                raise ValueError("unexpected explicit adapter selection")
            artifacts[f"coast-paced-{arch}.exe"] = pe
        artifacts["scene.hlsl"] = hlsl
        return artifacts


def main():
    if not TARGET.is_dir():
        raise SystemExit("create the target directory on the external volume first")
    os.umask(0o077)
    resource.setrlimit(resource.RLIMIT_FSIZE, (8 << 20, 8 << 20))
    original("build.py")
    spec = importlib.util.spec_from_file_location("coast_build", BASE / "build.py")
    coast = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(coast)
    coast.lab_paths.external_volume()
    coast.lab_paths.installed(coast.lab_paths.brew(), "opt/shaderc/bin/glslc", executable=True)
    artifacts = build(coast, True)
    if artifacts != build(coast, False):
        raise ValueError("isolated builds differ")
    dest = Path(tempfile.mkdtemp(prefix="coast-paced-", dir=TARGET))
    sums = ""
    for name, data in artifacts.items():
        (dest / name).write_bytes(data)
        sums += f"{sha256(data).hexdigest()}  {name}\n"
    (dest / "SHA256SUMS").write_text(sums, encoding="ascii")
    print(f"PASS byte-identical rebuild\n{dest}\n{sums}", end="")


if __name__ == "__main__":
    main()
