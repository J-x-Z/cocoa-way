#!/usr/bin/env python3
"""Build an isolated instrumented copy of G2's pinned thread/thread renderer."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(ROOT))
from Paths import brew_prefix, checked, worktree_root

CONTROL = "5d4b71019a12b6f16f9b6d6e008a673cf5fcc10f1c62f45a7b9f0de617fef048"
SETTINGS = ["--wrap-mode=nodownload", "-Dvenus=true", "-Dvrend=false", "-Dplatforms=[]",
            "-Ddrm-renderers=[]", "-Dvideo=false", "-Dtests=false", "-Dvulkan-dload=true",
            "-Dunstable-apis=true", "-Drender-server-mode=thread", "-Drender-server-worker=thread"]
CHANGES = {
    "server/render_state.c": [
        ('#include "vkr_renderer.h"', '#include "vkr_renderer.h"\n#include "Timeline.inc"'),
        ("render_context_update_timeline(ctx, ring_idx, seqno);", "g2_publish(ctx, ctx_id, ring_idx, seqno);"),
    ],
    "src/venus/vkr_queue.c": [
        ('#include "vkr_queue.h"', '#include "vkr_queue.h"\n#include "../../server/Timeline.h"'),
        ("   VkResult result = vk->QueueSubmit(queue->base.handle.queue, 0, NULL, sync->fence);",
         "   const uint64_t queued = g2_tick();\n"
         "   VkResult result = vk->QueueSubmit(queue->base.handle.queue, 0, NULL, sync->fence);\n"
         "   const uint64_t returned = g2_tick();"),
        ("   list_addtail(&sync->head, &queue->sync_thread.syncs);",
         "   g2_queue_stamp(queue->context->ctx_id, fence_id, queued, returned);\n"
         "   list_addtail(&sync->head, &queue->sync_thread.syncs);"),
        ('         TRACE_SCOPE("vk->WaitForFences");',
         '         TRACE_SCOPE("vk->WaitForFences");\n         const uint64_t waiting = g2_tick();'),
        ("                                    ns_per_sec * 3);",
         "                                    ns_per_sec * 3);\n"
         "         g2_wait_stamp(ctx->ctx_id, sync->fence_id, waiting, g2_tick(), result);"),
    ],
}


def sha(path):
    return hashlib.sha256(checked(path).read_bytes()).hexdigest()


def inputs(control, source):
    if sha(control) != CONTROL:
        raise ValueError("wrong renderer control receipt")
    data = json.loads(control.read_text())
    original = Path(data["pins"]["sources"][0]["source"])
    expected = {Path(p).relative_to(original): h for p, h in data["hashes"].items()
                if Path(p).is_relative_to(original)}
    if not expected or set(expected) != {p.relative_to(source) for p in source.rglob("*") if p.is_file()}:
        raise ValueError("unexpected renderer inventory")
    updates = {}
    for path, expected_sha in expected.items():
        base = source / path
        if not base.resolve().is_relative_to(source) or hashlib.sha256(base.read_bytes()).hexdigest() != expected_sha:
            raise ValueError(f"unexpected source: {base}")
        if str(path) in CHANGES:
            code = base.read_text()
            for old, new in CHANGES[str(path)]:
                if code.count(old) != 1:
                    raise ValueError(f"non-unique edit: {path}: {old}")
                code = code.replace(old, new)
            updates[path] = code.encode()
    for name in ("Timeline.h", "Timeline.inc"):
        updates[Path("server") / name] = checked(HERE / name).read_bytes()
    expected.update({p: hashlib.sha256(b).hexdigest() for p, b in updates.items()})
    return expected, updates


def verify(build, control, source):
    if build.parent.parent != ROOT / ".build" or not re.fullmatch(r"timeline-[0-9]{3}", build.parent.name):
        raise ValueError("private timeline worktree only")
    directory = checked(build.parent / "virgl", directory=True)
    job_file = checked(ROOT / "evidence" / (directory.parent.name + "-compile.log.json"))
    job = json.loads(job_file.read_text())
    if (job["command"] != compile_command(build) or job["returncode"] or job["supervisor_failure"]
            or not job["owned_child_reaped"] or job["cleanup_errors"]):
        raise ValueError("expected a successful supervised build")
    expected, updates = inputs(control, source)
    if (set(expected) != {p.relative_to(directory) for p in directory.rglob("*") if p.is_file()}
            or any(not (directory / p).resolve().is_relative_to(directory)
                   or hashlib.sha256((directory / p).read_bytes()).hexdigest() != h for p, h in expected.items())):
        raise ValueError("unreviewed private renderer inputs")
    stamp = checked(build.parent / "stamp.json")
    artifacts = (build / "src/libvirglrenderer.1.dylib", build / "build.ninja", build / "config.h",
                 build / "meson-info/intro-buildoptions.json", job_file, Path(__file__).resolve())
    if json.loads(stamp.read_text()) != {str(p): sha(p) for p in artifacts}:
        raise ValueError("changed renderer build")
    return directory, [*artifacts, stamp, *[directory / p for p in updates],
                       HERE / "Timeline.h", HERE / "Timeline.inc"]


def compile_command(build):
    return ["meson", "compile", "-C", str(build), "-j2", "virglrenderer", "vn_protocol_driver"]


def main():
    worktree_root(str(ROOT))
    if len(sys.argv) != 2 or not re.fullmatch(r"[0-9]{3}", sys.argv[1]):
        sys.exit("usage: Build.py NNN")
    os.umask(0o077)
    work = ROOT / ".build" / ("timeline-" + sys.argv[1])
    original = ROOT / ".build/deps/virglrenderer-50282235"
    control = ROOT / "evidence/renderer-transport4-20261105/receipt.json"
    _, updates = inputs(control, original)
    work.mkdir()
    directory, build = work / "virgl", work / "out"
    subprocess.run(["/bin/cp", "-cR", original, directory], check=True)
    for path, payload in updates.items():
        with (directory / path).open("wb" if str(path) in CHANGES else "xb") as output:
            output.write(payload)
    env = dict(os.environ, HOME=str(work), TMPDIR=str(work), XDG_CACHE_HOME=str(work / "cache"),
               CFLAGS=f'-I"{brew_prefix()}/opt/vulkan-headers/include"', PYTHONDONTWRITEBYTECODE="1")
    for what, cmd in [("setup", ["meson", "setup", str(build), str(directory), *SETTINGS]),
                      ("compile", compile_command(build))]:
        log = work.name + "-" + what + ".log"
        subprocess.run([sys.executable, "-B", str(ROOT / "Bounded.py"), "--root", str(ROOT),
                        "--seconds", "120", "--log", log, "--", *cmd], check=True, env=env, timeout=125)
    job = ROOT / "evidence" / (log + ".json")
    artifacts = (build / "src/libvirglrenderer.1.dylib", build / "build.ninja", build / "config.h",
                 build / "meson-info/intro-buildoptions.json", job, Path(__file__).resolve())
    with (work / "stamp.json").open("x") as out:
        json.dump({str(p): sha(p) for p in artifacts}, out, indent=2)
    verify(build, control, original)
    print(build)


if __name__ == "__main__":
    main()
